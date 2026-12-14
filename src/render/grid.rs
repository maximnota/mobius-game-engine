//! An endless grid drawn under the scene, for editors and debugging.
use glam::{Mat4, Vec3, Vec4};
use ogl33::*;

use super::shaders::{program, FULLSCREEN_VERT, GRID_FRAG};
use crate::gl::{FullscreenTriangle, ShaderProgram};

/// Which plane the grid lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridPlane {
    /// The ground, for 3D.
    XZ,
    /// Facing the camera along Z, for 2D.
    XY,
}

/// Settings for `Engine::grid`. Off by default.
#[derive(Clone, Debug)]
pub struct Grid {
    pub visible: bool,
    pub plane: GridPlane,
    /// The smallest spacing between lines. Every 10th and 100th line is stronger, and lines too
    /// close together to see fade away, so it reads well at any zoom.
    pub cell: f32,
    pub color: Vec4,
    /// Colour of the X axis line.
    pub x_axis: Vec4,
    /// Colour of the Z axis line (XZ plane) or the Y axis line (XY plane).
    pub other_axis: Vec4,
    /// Distance from the camera where the grid has faded out completely; 0 for no fade.
    pub fade_distance: f32,
    /// Draw behind everything instead of where the plane really is: for 2D, where sprites sit on it.
    pub behind: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            visible: false,
            plane: GridPlane::XZ,
            cell: 1.0,
            color: Vec4::new(0.5, 0.5, 0.5, 0.6),
            x_axis: Vec4::new(0.9, 0.3, 0.3, 0.9),
            other_axis: Vec4::new(0.3, 0.5, 1.0, 0.9),
            fade_distance: 150.0,
            behind: false,
        }
    }
}

pub(crate) struct GridRenderer {
    program: ShaderProgram,
    triangle: FullscreenTriangle,
}

impl GridRenderer {
    pub fn new() -> Result<Self, String> {
        Ok(Self { program: program(FULLSCREEN_VERT, GRID_FRAG, "Grid")?, triangle: FullscreenTriangle::new() })
    }

    /// Blends the grid into the bound target, tested against its depth.
    pub fn draw(&self, grid: &Grid, view: Mat4, projection: Mat4, camera_position: Vec3) {
        let view_projection = projection * view;
        let p = &self.program;
        p.use_program();
        p.set(c"view_projection", view_projection);
        p.set(c"inverse_view_projection", view_projection.inverse());
        p.set(c"camera_position", camera_position);
        p.set(c"plane", if grid.plane == GridPlane::XZ { 0 } else { 1 });
        p.set(c"cell", grid.cell.max(1e-4));
        p.set(c"color", grid.color);
        p.set(c"axis_a", grid.x_axis);
        p.set(c"axis_b", grid.other_axis);
        p.set(c"fade_distance", grid.fade_distance);
        p.set(c"behind", grid.behind);
        unsafe {
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glDepthMask(GL_FALSE);
        }
        self.triangle.draw();
        unsafe {
            glDepthMask(GL_TRUE);
            glDisable(GL_BLEND);
        }
    }
}
