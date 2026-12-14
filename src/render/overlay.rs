//! A 2D layer drawn over everything else each frame: rectangles, lines, images and text, in
//! window points with (0, 0) at the top left. Call `engine.ui_*` each frame you want them;
//! they're drawn in the order they were added (later on top) and then forgotten.
//! Good for HUDs, menus and tools like an editor.
use glam::*;
use ogl33::*;

use crate::gl::*;
use crate::scene::{Font, FontId, TextureId};
use super::shaders::{program, OVERLAY_FRAG, OVERLAY_VERT};

/// A rectangle in window points: (x, y) is its top-left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn min(&self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }

    pub fn max(&self) -> Vec2 {
        Vec2::new(self.x + self.w, self.y + self.h)
    }

    pub fn center(&self) -> Vec2 {
        Vec2::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn contains(&self, point: Vec2) -> bool {
        point.x >= self.x && point.y >= self.y && point.x < self.x + self.w && point.y < self.y + self.h
    }

    /// The part both rectangles cover (zero-sized if they don't touch).
    pub fn intersect(&self, other: Rect) -> Rect {
        let min = self.min().max(other.min());
        let max = self.max().min(other.max()).max(min);
        Rect::new(min.x, min.y, max.x - min.x, max.y - min.y)
    }

    /// Smaller on every side by `amount`.
    pub fn shrink(&self, amount: f32) -> Rect {
        Rect::new(self.x + amount, self.y + amount, (self.w - amount * 2.0).max(0.0), (self.h - amount * 2.0).max(0.0))
    }

    /// Splits off the top `height` points: (top, rest).
    pub fn cut_top(&self, height: f32) -> (Rect, Rect) {
        let height = height.min(self.h);
        (Rect::new(self.x, self.y, self.w, height), Rect::new(self.x, self.y + height, self.w, self.h - height))
    }

    /// Splits off the left `width` points: (left, rest).
    pub fn cut_left(&self, width: f32) -> (Rect, Rect) {
        let width = width.min(self.w);
        (Rect::new(self.x, self.y, width, self.h), Rect::new(self.x + width, self.y, self.w - width, self.h))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum OverlayTexture {
    White,
    Font(FontId),
    Image(TextureId),
}

/// Depth for overlay drawing that stands in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum OverlayDepth {
    /// For a plane drawn through `transform`: its clip-space z is this row times (u, v, 1).
    Plane(Vec3),
    /// One window depth (0 near to 1 far) for all of it, e.g. a billboard.
    Fixed(f32),
}

/// One corner of what's drawn. Each carries its own clip rectangle and says whether it reads the
/// texture, so a change of clip or a flat colour doesn't need a draw call of its own: only a
/// change from one texture to another does (macOS's OpenGL costs several microseconds a call).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UiVertex {
    position: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
    /// Window points: x, y, width, height.
    clip: [f32; 4],
    /// 1: times the texture; 0: the colour alone.
    textured: f32,
}

const NO_CLIP: [f32; 4] = [-1.0e9, -1.0e9, 2.0e9, 2.0e9];

/// What's drawn with one call: `texture` is None while it's all flat colour.
struct Batch {
    texture: Option<OverlayTexture>,
    first: usize,
    count: usize,
}

pub(crate) struct Overlay {
    vertices: Vec<UiVertex>,
    indices: Vec<u32>,
    batches: Vec<Batch>,
    pub(crate) clip: Option<Rect>,
    /// Maps every point before it's drawn: (x, y, 1) times this, divided by the result's z.
    /// A plane seen in perspective, e.g. a sign's text on a wall. Shapes partly behind the
    /// camera (z <= 0) are left out.
    pub(crate) transform: Option<glam::Mat3>,
    /// How solid what's drawn now is (1: as its own colour says).
    pub(crate) opacity: f32,
    /// How deep in the scene what's drawn now is, so the scene's own depth can hide it pixel by
    /// pixel (things in front of a sign cover its text). None: drawn over everything.
    pub(crate) depth: Option<OverlayDepth>,
    vao: VertexArray,
    vbo: Buffer,
    _ebo: Buffer,
    ebo_id: GLuint,
    shader: ShaderProgram,
}

impl Overlay {
    pub(crate) fn new() -> Result<Self, String> {
        let shader = program(OVERLAY_VERT, OVERLAY_FRAG, "Overlay")?;
        let vao = VertexArray::new().ok_or("Couldn't make the overlay VAO")?;
        let vbo = Buffer::new().ok_or("Couldn't make the overlay vertex buffer")?;
        let ebo = Buffer::new().ok_or("Couldn't make the overlay element buffer")?;
        vao.bind();
        vbo.bind(BufferType::Array);
        ebo.bind(BufferType::ElementArray);
        let stride = size_of::<UiVertex>();
        vertex_attrib(0, 3, stride, std::mem::offset_of!(UiVertex, position));
        vertex_attrib(2, 2, stride, std::mem::offset_of!(UiVertex, uv));
        vertex_attrib(3, 4, stride, std::mem::offset_of!(UiVertex, color));
        vertex_attrib(4, 4, stride, std::mem::offset_of!(UiVertex, clip));
        vertex_attrib(5, 1, stride, std::mem::offset_of!(UiVertex, textured));
        VertexArray::clear_binding();
        let ebo_id = ebo.0;
        Ok(Self { vertices: Vec::new(), indices: Vec::new(), batches: Vec::new(), clip: None, transform: None, opacity: 1.0, depth: None, vao, vbo, _ebo: ebo, ebo_id, shader })
    }

    /// Adds a four-cornered shape (corners clockwise from the top left on screen).
    pub(crate) fn quad(&mut self, texture: OverlayTexture, corners: [Vec2; 4], uvs: [Vec2; 4], color: Vec4) {
        let Some((corners, depths)) = self.map(corners) else { return };
        let textured = self.batch_for(texture);
        let clip = self.clip_array();
        let base = self.vertices.len() as u32;
        for ((corner, uv), depth) in corners.into_iter().zip(uvs).zip(depths) {
            self.vertices.push(UiVertex { position: [corner.x, corner.y, depth], uv: uv.to_array(), color: self.faded(color), clip, textured });
        }
        self.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        self.batches.last_mut().unwrap().count += 6;
    }

    fn faded(&self, color: Vec4) -> [f32; 4] {
        [color.x, color.y, color.z, color.w * self.opacity]
    }

    fn clip_array(&self) -> [f32; 4] {
        self.clip.map_or(NO_CLIP, |c| [c.x, c.y, c.w, c.h])
    }

    /// Makes sure the last batch can take shapes with this texture; gives the vertices' `textured`.
    fn batch_for(&mut self, texture: OverlayTexture) -> f32 {
        let wanted = (texture != OverlayTexture::White).then_some(texture);
        match (self.batches.last_mut(), wanted) {
            (Some(_), None) => {}
            (Some(b), Some(t)) if b.texture == Some(t) => {}
            (Some(b), Some(t)) if b.texture.is_none() => b.texture = Some(t),
            _ => self.batches.push(Batch { texture: wanted, first: self.indices.len(), count: 0 }),
        }
        if wanted.is_some() { 1.0 } else { 0.0 }
    }

    /// Adds a filled shape as triangles: `points` with their colours, and index triples into them.
    pub(crate) fn triangles(&mut self, points: &[(Vec2, Vec4)], indices: &[u32]) {
        let mut mapped: Vec<(Vec2, Vec4, f32)> = Vec::with_capacity(points.len());
        for &(p, c) in points {
            let Some(([p], [depth])) = self.map([p]) else { return };
            mapped.push((p, c, depth));
        }
        let textured = self.batch_for(OverlayTexture::White);
        let clip = self.clip_array();
        let base = self.vertices.len() as u32;
        for (p, color, depth) in mapped {
            self.vertices.push(UiVertex { position: [p.x, p.y, depth], uv: [0.0, 0.0], color: self.faded(color), clip, textured });
        }
        self.indices.extend(indices.iter().map(|i| base + i));
        self.batches.last_mut().unwrap().count += indices.len();
    }

    /// The points through `transform` (None if one is behind the camera), and each one's window
    /// depth for the depth test (-1: none).
    fn map<const N: usize>(&self, points: [Vec2; N]) -> Option<([Vec2; N], [f32; N])> {
        let fixed = match self.depth {
            Some(OverlayDepth::Fixed(d)) => d,
            _ => -1.0,
        };
        let Some(m) = self.transform else { return Some((points, [fixed; N])) };
        let mut out = points;
        let mut depths = [fixed; N];
        for ((o, d), p) in out.iter_mut().zip(depths.iter_mut()).zip(points) {
            let h = m * p.extend(1.0);
            if h.z <= 1e-4 {
                return None;
            }
            *o = h.truncate() / h.z;
            if let Some(OverlayDepth::Plane(row)) = self.depth {
                *d = (row.dot(p.extend(1.0)) / h.z) * 0.5 + 0.5;
            }
        }
        Some((out, depths))
    }

    pub(crate) fn rect(&mut self, texture: OverlayTexture, rect: Rect, color: Vec4) {
        let (min, max) = (rect.min(), rect.max());
        let corners = [min, Vec2::new(max.x, min.y), max, Vec2::new(min.x, max.y)];
        //images are stored bottom row first, so v = 1 is the top
        let uvs = [Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::new(1.0, 0.0), Vec2::ZERO];
        self.quad(texture, corners, uvs, color);
    }

    /// Lays out one line of text with its top-left corner at `position`, `size` points tall.
    /// Returns its width.
    pub(crate) fn text(&mut self, font_id: FontId, font: &Font, position: Vec2, size: f32, color: Vec4, text: &str) -> f32 {
        let baseline = position.y + font.ascent * size;
        let mut pen = position.x;
        font.for_each_glyph(text, |offset, glyph| {
            let x = position.x + offset * size;
            pen = x + glyph.advance * size;
            if glyph.max.x <= glyph.min.x {
                return;
            }
            let (left, right) = (x + glyph.min.x * size, x + glyph.max.x * size);
            let (top, bottom) = (baseline - glyph.max.y * size, baseline - glyph.min.y * size);
            let corners = [Vec2::new(left, top), Vec2::new(right, top), Vec2::new(right, bottom), Vec2::new(left, bottom)];
            let (a, b) = (glyph.uv_min, glyph.uv_max);
            let uvs = [Vec2::new(a.x, b.y), b, Vec2::new(b.x, a.y), a];
            self.quad(OverlayTexture::Font(font_id), corners, uvs, color);
        });
        pen - position.x
    }

    /// Draws and forgets everything added since the last frame.
    /// `scene_depth`: the scene's depth, where it is in the window (pixels, from the bottom left)
    /// and the camera's near and far, for overlay drawing that stands in the world.
    pub(crate) fn draw(&mut self, window_size: Vec2, drawable: (i32, i32), fonts: &[Font], textures: &[Texture], white: &Texture, scene_depth: Option<(&Texture, (i32, i32, i32, i32), f32, f32)>) {
        if self.batches.is_empty() {
            return;
        }
        self.vao.bind();
        self.vbo.bind(BufferType::Array);
        buffer_data(BufferType::Array, bytemuck::cast_slice(&self.vertices), GL_STREAM_DRAW);
        unsafe { glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, self.ebo_id) };
        buffer_data(BufferType::ElementArray, bytemuck::cast_slice(&self.indices), GL_STREAM_DRAW);

        self.shader.use_program();
        let projection = glam::camera::rh::proj::opengl::orthographic(0.0, window_size.x, window_size.y, 0.0, -1.0, 1.0);
        self.shader.set(c"projection", projection);
        self.shader.set(c"the_texture", 0);
        self.shader.set(c"scene_depth", 1);
        match scene_depth {
            Some((texture, region, near, far)) => {
                texture.bind_to(1);
                self.shader.set(c"depth_test", true);
                self.shader.set(c"region", Vec4::new(region.0 as f32, region.1 as f32, region.2 as f32, region.3 as f32));
                self.shader.set(c"near_plane", near);
                self.shader.set(c"far_plane", far);
            }
            None => {
                white.bind_to(1);
                self.shader.set(c"depth_test", false);
            }
        }
        //window points per pixel, and the window's height in pixels, for clipping in the shader
        let scale = Vec2::new(drawable.0 as f32, drawable.1 as f32) / window_size.max(Vec2::ONE);
        self.shader.set(c"pixel_scale", scale);
        self.shader.set(c"drawable_height", drawable.1 as f32);
        unsafe {
            glDisable(GL_DEPTH_TEST);
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        }
        for batch in &self.batches {
            match batch.texture {
                None | Some(OverlayTexture::White) => white.bind_to(0),
                Some(OverlayTexture::Font(id)) => fonts[id.0].texture.bind_to(0),
                Some(OverlayTexture::Image(id)) => textures[id.0].bind_to(0),
            }
            unsafe { glDrawElements(GL_TRIANGLES, batch.count as i32, GL_UNSIGNED_INT, (batch.first * 4) as *const _) };
        }
        unsafe {
            glDisable(GL_BLEND);
            glEnable(GL_DEPTH_TEST);
        }
        VertexArray::clear_binding();
        self.vertices.clear();
        self.indices.clear();
        self.batches.clear();
        self.clip = None;
        unsafe { glActiveTexture(GL_TEXTURE0) };
    }
}
