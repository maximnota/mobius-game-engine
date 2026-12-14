//! Occlusion culling with hardware occlusion queries, the way Unreal does it on desktop by
//! default: objects are grouped into cells of space, and after the solid things are drawn each
//! cell's box is drawn against the depth buffer (invisibly) with a query asking "did any of it
//! show?". The answer comes back a frame or two later, without waiting for it; until then, and
//! whenever the camera jumps, every cell counts as visible. Cells whose box was wholly behind
//! other things are left out next frame. Something coming out from behind a wall can show a
//! frame late, which is the usual price of this kind of culling.
use std::collections::HashMap;

use glam::*;
use ogl33::*;

use crate::geometry::{Mesh, Primitive};
use crate::gl::ShaderProgram;

/// Edge of a cell, in world units.
const CELL: f32 = 48.0;
/// A cell with fewer objects than this isn't worth a query: it's always drawn.
const MIN_OBJECTS: usize = 6;
/// Objects bigger than this (radius) are always drawn: walls and floors hide things, they
/// aren't worth hiding themselves.
const MAX_RADIUS: f32 = CELL * 0.5;
/// How old (in frames) an answer may be and still be used.
const FRESH: u64 = 3;

const VERT: &str = "#version 330 core
layout (location = 0) in vec3 pos;
uniform mat4 box;
void main() { gl_Position = box * vec4(pos, 1.0); }
";
const FRAG: &str = "#version 330 core
out vec4 colour;
void main() { colour = vec4(1.0); }
";

struct Cell {
    query: GLuint,
    /// A query is out and its answer not read yet.
    waiting: bool,
    /// The last answer: nothing of the box showed.
    hidden: bool,
    /// The frame that answer was asked in.
    asked: u64,
}

/// The cells this frame: where each one's objects reach, and how many there are.
#[derive(Clone, Copy)]
struct Bounds {
    min: Vec3,
    max: Vec3,
    count: usize,
}

pub(crate) struct Occlusion {
    program: ShaderProgram,
    cube: Mesh,
    cells: HashMap<IVec3, Cell>,
    bounds: HashMap<IVec3, Bounds>,
    frame: u64,
    /// The camera last frame (position and the way it looked), to notice it jumping.
    last_camera: Option<(Vec3, Vec3)>,
    /// Answers can't be trusted this frame (the camera jumped).
    distrust: bool,
    /// The frame it last did: answers to what was asked before then are about somewhere else.
    jumped: u64,
    /// How many objects were left out last frame (for profiling).
    pub culled: usize,
}

impl Occlusion {
    pub fn new() -> Result<Self, String> {
        let program = ShaderProgram::from_vert_frag(VERT, FRAG).map_err(|e| format!("Occlusion shader: {e}"))?;
        let (vertices, indices) = Primitive::Cube.geometry();
        let cube = Mesh::new(&vertices, &indices)?;
        Ok(Self { program, cube, cells: HashMap::new(), bounds: HashMap::new(), frame: 0, last_camera: None, distrust: true, jumped: 0, culled: 0 })
    }

    fn cell_of(centre: Vec3) -> IVec3 {
        (centre / CELL).floor().as_ivec3()
    }

    /// Before drawing: collects the cells of what's on screen, reads back any answers that
    /// are ready, and takes the hidden cells' objects out of `on_screen`.
    pub fn cull(&mut self, spheres: impl Iterator<Item = (usize, Vec3, f32)>, on_screen: &mut [bool], camera: Vec3, front: Vec3, view_projection: Mat4) {
        self.frame += 1;
        //a jump or a quick turn: last frame's answers are about a different view
        self.distrust = match self.last_camera {
            Some((p, f)) => p.distance(camera) > CELL * 0.25 || f.dot(front) < 0.94,
            None => true,
        };
        self.last_camera = Some((camera, front));
        if self.distrust {
            self.jumped = self.frame;
        }

        for cell in self.cells.values_mut() {
            if cell.waiting {
                let mut ready = 0;
                unsafe { glGetQueryObjectuiv(cell.query, GL_QUERY_RESULT_AVAILABLE, &mut ready) };
                if ready != 0 {
                    let mut passed = 0;
                    unsafe { glGetQueryObjectuiv(cell.query, GL_QUERY_RESULT, &mut passed) };
                    cell.hidden = passed == 0;
                    cell.waiting = false;
                }
            }
        }

        self.bounds.clear();
        let mut members: Vec<(usize, IVec3)> = Vec::new();
        for (i, centre, radius) in spheres {
            if radius > MAX_RADIUS {
                continue;
            }
            let key = Self::cell_of(centre);
            let b = self.bounds.entry(key).or_insert(Bounds { min: Vec3::splat(f32::MAX), max: Vec3::splat(f32::MIN), count: 0 });
            b.min = b.min.min(centre - radius);
            b.max = b.max.max(centre + radius);
            b.count += 1;
            members.push((i, key));
        }

        self.culled = 0;
        if self.distrust {
            return;
        }
        let (frame, jumped) = (self.frame, self.jumped);
        let hidden = |key: &IVec3, cells: &HashMap<IVec3, Cell>, bounds: &HashMap<IVec3, Bounds>| {
            let Some(b) = bounds.get(key) else { return false };
            if b.count < MIN_OBJECTS || inside(camera, b, 1.0) || at_the_edge(b, view_projection) {
                return false;
            }
            cells.get(key).is_some_and(|c| c.hidden && frame - c.asked <= FRESH && c.asked >= jumped)
        };
        for (i, key) in members {
            if hidden(&key, &self.cells, &self.bounds) {
                on_screen[i] = false;
                self.culled += 1;
            }
        }
    }

    /// After the solid things are drawn (the depth buffer holds them): asks about every cell
    /// that has no question out already.
    pub fn ask(&mut self, view_projection: Mat4, camera: Vec3) {
        self.program.use_program();
        unsafe {
            glColorMask(GL_FALSE, GL_FALSE, GL_FALSE, GL_FALSE);
            glDepthMask(GL_FALSE);
            glDepthFunc(GL_LEQUAL);
        }
        for (key, b) in &self.bounds {
            if b.count < MIN_OBJECTS || inside(camera, b, 1.0) {
                continue;
            }
            let cell = self.cells.entry(*key).or_insert_with(|| {
                let mut query = 0;
                unsafe { glGenQueries(1, &mut query) };
                Cell { query, waiting: false, hidden: false, asked: 0 }
            });
            if cell.waiting {
                continue;
            }
            //a little bigger than what's in it, so nothing at its edge is cut off
            let size = (b.max - b.min) * 1.05 + Vec3::splat(0.5);
            let model = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, (b.min + b.max) * 0.5);
            self.program.set(c"box", view_projection * model);
            unsafe { glBeginQuery(GL_ANY_SAMPLES_PASSED, cell.query) };
            self.cube.draw();
            unsafe { glEndQuery(GL_ANY_SAMPLES_PASSED) };
            cell.waiting = true;
            cell.asked = self.frame;
        }
        unsafe {
            glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
            glDepthMask(GL_TRUE);
            glDepthFunc(GL_LESS);
        }
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }
}

fn inside(p: Vec3, b: &Bounds, margin: f32) -> bool {
    p.cmpge(b.min - margin).all() && p.cmple(b.max + margin).all()
}

/// Whether part of a box is off the screen, or nearly. What was there wasn't drawn, so nothing
/// showing doesn't mean it's hidden: as the camera turns it would come into view a frame late.
fn at_the_edge(b: &Bounds, view_projection: Mat4) -> bool {
    (0..8).any(|i| {
        let corner = Vec3::new(if i & 1 == 0 { b.min.x } else { b.max.x }, if i & 2 == 0 { b.min.y } else { b.max.y }, if i & 4 == 0 { b.min.z } else { b.max.z });
        let p = view_projection * corner.extend(1.0);
        p.w <= 0.0 || p.x.abs() > p.w * 0.95 || p.y.abs() > p.w * 0.95
    })
}

impl Drop for Occlusion {
    fn drop(&mut self) {
        for cell in self.cells.values() {
            unsafe { glDeleteQueries(1, &cell.query) };
        }
    }
}
