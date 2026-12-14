//! Drawing the 2D overlay, and going between the 3D world and the window.
use glam::*;

use crate::render::overlay::{OverlayTexture, Rect};
use crate::scene::{FontId, TextureId};
use super::Engine;

impl Engine {
    /// The window's size in points (what `mouse_position` and the `ui_*` functions use).
    pub fn window_size(&self) -> Vec2 {
        let (w, h) = self.win.as_ref().map_or(self.drawable_size, |win| win.get_window_size());
        Vec2::new(w.max(1) as f32, h.max(1) as f32)
    }

    /// Waits for the screen's refresh before showing each frame (on by default). Turn it off to
    /// draw as fast as possible, e.g. when the window may be hidden and nothing should wait on it.
    pub fn set_vsync(&self, on: bool) {
        use beryllium::video::GlSwapInterval;
        if cfg!(target_os = "macos") {
            //paced by the engine (see Engine::pace): OpenGL's own vsync is stuck at 60Hz there
            self.paced.set(on);
            return;
        }
        if let Some(win) = &self.win {
            let _ = win.set_swap_interval(if on { GlSwapInterval::Vsync } else { GlSwapInterval::Immediate });
        }
    }

    /// How many times a second the screen shows a new frame.
    pub fn refresh_rate(&self) -> f32 {
        self.refresh_hz as f32
    }

    /// Fills the screen, or goes back to a window.
    pub fn set_fullscreen(&self, on: bool) {
        use fermium::video::{SDL_GL_GetCurrentWindow, SDL_SetWindowFullscreen, SDL_WINDOW_FULLSCREEN_DESKTOP};
        if self.win.is_some() {
            unsafe { SDL_SetWindowFullscreen(SDL_GL_GetCurrentWindow(), if on { SDL_WINDOW_FULLSCREEN_DESKTOP.0 as _ } else { 0 }) };
        }
    }

    pub fn set_window_title(&self, title: &str) {
        if let Some(win) = &self.win {
            win.set_title(title);
        }
    }

    /// A flat rectangle over the scene this frame.
    pub fn ui_rect(&mut self, rect: Rect, color: Vec4) {
        self.overlay.rect(OverlayTexture::White, rect, color);
    }

    /// A rectangle with rounded corners of `radius` points.
    pub fn ui_rounded_rect(&mut self, rect: Rect, radius: f32, color: Vec4) {
        let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
        if r < 0.5 {
            return self.ui_rect(rect, color);
        }
        let points: Vec<(Vec2, Vec4)> = rounded_outline(rect, r).into_iter().map(|p| (p, color)).collect();
        let mut all = vec![(rect.center(), color)];
        all.extend(points);
        let n = all.len() as u32 - 1;
        let indices: Vec<u32> = (0..n).flat_map(|i| [0, 1 + i, 1 + (i + 1) % n]).collect();
        self.overlay.triangles(&all, &indices);
    }

    /// The outline of a rounded rectangle, `thickness` points wide, just inside `rect`.
    pub fn ui_rounded_rect_outline(&mut self, rect: Rect, radius: f32, thickness: f32, color: Vec4) {
        let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
        let outer = rounded_outline(rect, r);
        let inner = rounded_outline(rect.shrink(thickness), (r - thickness).max(0.0));
        if outer.len() != inner.len() {
            return self.ui_rect_outline(rect, thickness, color);
        }
        let n = outer.len() as u32;
        let points: Vec<(Vec2, Vec4)> = outer.into_iter().chain(inner).map(|p| (p, color)).collect();
        let indices: Vec<u32> = (0..n).flat_map(|i| {
            let j = (i + 1) % n;
            [i, j, n + j, i, n + j, n + i]
        }).collect();
        self.overlay.triangles(&points, &indices);
    }

    /// A rectangle shaded between four corner colours (top left, top right, bottom right,
    /// bottom left), e.g. for colour pickers.
    pub fn ui_gradient_rect(&mut self, rect: Rect, corners: [Vec4; 4]) {
        let (min, max) = (rect.min(), rect.max());
        let points = [min, Vec2::new(max.x, min.y), max, Vec2::new(min.x, max.y)];
        let points: Vec<(Vec2, Vec4)> = points.into_iter().zip(corners).collect();
        self.overlay.triangles(&points, &[0, 1, 2, 0, 2, 3]);
    }

    /// A texture stretched over `rect`, multiplied by `color`.
    pub fn ui_image(&mut self, texture: TextureId, rect: Rect, color: Vec4) {
        self.overlay.rect(OverlayTexture::Image(texture), rect, color);
    }

    /// Part of a texture over `rect`: `uv_min`..`uv_max` measured from the image's top left in
    /// 0..1 (outside that range it repeats, if the texture does), multiplied by `color`.
    pub fn ui_image_part(&mut self, texture: TextureId, rect: Rect, uv_min: Vec2, uv_max: Vec2, color: Vec4) {
        let (min, max) = (rect.min(), rect.max());
        let corners = [min, Vec2::new(max.x, min.y), max, Vec2::new(min.x, max.y)];
        //images are stored bottom row first
        let (u0, u1, v0, v1) = (uv_min.x, uv_max.x, 1.0 - uv_min.y, 1.0 - uv_max.y);
        let uvs = [Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1), Vec2::new(u0, v1)];
        self.overlay.quad(OverlayTexture::Image(texture), corners, uvs, color);
    }

    /// A rounded rectangle shaded between four corner colours (top left, top right, bottom
    /// right, bottom left).
    pub fn ui_rounded_gradient_rect(&mut self, rect: Rect, radius: f32, corners: [Vec4; 4]) {
        let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
        if r < 0.5 {
            return self.ui_gradient_rect(rect, corners);
        }
        let shade = |p: Vec2| {
            let t = ((p - rect.min()) / Vec2::new(rect.w, rect.h).max(Vec2::splat(1e-3))).clamp(Vec2::ZERO, Vec2::ONE);
            let top = corners[0].lerp(corners[1], t.x);
            let bottom = corners[3].lerp(corners[2], t.x);
            top.lerp(bottom, t.y)
        };
        let mut all = vec![(rect.center(), shade(rect.center()))];
        all.extend(rounded_outline(rect, r).into_iter().map(|p| (p, shade(p))));
        let n = all.len() as u32 - 1;
        let indices: Vec<u32> = (0..n).flat_map(|i| [0, 1 + i, 1 + (i + 1) % n]).collect();
        self.overlay.triangles(&all, &indices);
    }

    /// Maps the following `ui_*` drawing through a perspective transform (see
    /// `world_plane_transform`), e.g. to draw onto a surface in the world. None turns it off.
    pub fn ui_transform(&mut self, transform: Option<glam::Mat3>) {
        self.overlay.transform = transform;
        self.overlay.depth = None;
    }

    /// Makes the following `ui_*` drawing see-through, e.g. while it fades in. 1 turns it off.
    pub fn ui_opacity(&mut self, opacity: f32) {
        self.overlay.opacity = opacity;
    }

    /// Like `ui_transform(Some(world_plane_transform(..)))`, but what's drawn is also hidden
    /// pixel by pixel wherever the scene is in front of the plane.
    pub fn ui_world_plane(&mut self, origin: Vec3, right: Vec3, down: Vec3) {
        let clip = self.projection() * self.camera.view_matrix();
        let (cu, cv, co) = (clip * right.extend(0.0), clip * down.extend(0.0), clip * origin.extend(1.0));
        self.overlay.transform = Some(self.world_plane_transform(origin, right, down));
        self.overlay.depth = Some(crate::render::overlay::OverlayDepth::Plane(Vec3::new(cu.z, cv.z, co.z)));
    }

    /// Flat drawing from now on (until `ui_transform`) is hidden wherever the scene is nearer than
    /// `point` (a billboard over a part); None: drawn over everything.
    pub fn ui_depth_at(&mut self, point: Option<Vec3>) {
        let clip = self.projection() * self.camera.view_matrix();
        self.overlay.depth = point.and_then(|p| {
            let c = clip * p.extend(1.0);
            (c.w > 1e-4).then(|| crate::render::overlay::OverlayDepth::Fixed((c.z / c.w) * 0.5 + 0.5))
        });
    }

    /// The transform for `ui_transform` that puts the point (u, v) at `origin + right * u + down * v`
    /// in the world, where the camera sees it. Draw with the camera of this frame.
    pub fn world_plane_transform(&self, origin: Vec3, right: Vec3, down: Vec3) -> glam::Mat3 {
        let clip = self.projection() * self.camera.view_matrix();
        let to_clip = |v: Vec3, w: f32| clip * v.extend(w);
        let (cu, cv, co) = (to_clip(right, 0.0), to_clip(down, 0.0), to_clip(origin, 1.0));
        //clip space -> window points: x' = (x / w + 1) / 2 * width, y' = (1 - y / w) / 2 * height
        let size = self.window_size();
        let screen = |c: glam::Vec4| Vec3::new((c.x + c.w) * 0.5 * size.x, (c.w - c.y) * 0.5 * size.y, c.w);
        glam::Mat3::from_cols(screen(cu), screen(cv), screen(co))
    }

    /// A line `thickness` points wide.
    pub fn ui_line(&mut self, from: Vec2, to: Vec2, thickness: f32, color: Vec4) {
        let along = (to - from).normalize_or_zero();
        let side = along.perp() * thickness / 2.0;
        let corners = [from + side, to + side, to - side, from - side];
        self.overlay.quad(OverlayTexture::White, corners, [Vec2::ZERO; 4], color);
    }

    /// An outline just inside `rect`.
    pub fn ui_rect_outline(&mut self, rect: Rect, thickness: f32, color: Vec4) {
        let t = thickness.min(rect.w / 2.0).min(rect.h / 2.0);
        self.ui_rect(Rect::new(rect.x, rect.y, rect.w, t), color);
        self.ui_rect(Rect::new(rect.x, rect.y + rect.h - t, rect.w, t), color);
        self.ui_rect(Rect::new(rect.x, rect.y + t, t, rect.h - 2.0 * t), color);
        self.ui_rect(Rect::new(rect.x + rect.w - t, rect.y + t, t, rect.h - 2.0 * t), color);
    }

    /// One line of text with its top-left at `position`, `size` points tall. Returns its width.
    /// Only the printable ASCII characters are drawn.
    pub fn ui_text(&mut self, font: FontId, position: Vec2, size: f32, color: Vec4, text: &str) -> f32 {
        self.overlay.text(font, &self.fonts[font.0], position, size, color, text)
    }

    /// How wide `ui_text` would draw this line.
    pub fn ui_text_width(&self, font: FontId, size: f32, text: &str) -> f32 {
        self.fonts[font.0].line_width(text) * size
    }

    /// A font's ascent (top to baseline) and line height, per point of text size.
    pub fn ui_font_metrics(&self, font: FontId) -> (f32, f32) {
        let f = &self.fonts[font.0];
        (f.ascent, f.line_height())
    }

    /// Only draws the following `ui_*` calls inside `rect` (None draws everywhere again).
    pub fn ui_clip(&mut self, rect: Option<Rect>) {
        self.overlay.clip = rect;
    }

    /// Draw the world into just this part of the window (in points), keeping its proportions,
    /// e.g. the view between an editor's panels. None uses the whole window.
    pub fn set_view_rect(&mut self, rect: Option<Rect>) {
        self.view_rect = rect.filter(|r| r.w >= 1.0 && r.h >= 1.0);
    }

    pub fn view_rect(&self) -> Option<Rect> {
        self.view_rect
    }

    /// The camera's projection, squeezed into `view_rect` when there is one.
    pub(crate) fn projection(&self) -> Mat4 {
        let Some(rect) = self.view_rect else { return self.camera.projection_matrix(self.aspect) };
        let size = self.window_size();
        let inner = self.camera.projection_matrix(rect.w / rect.h);
        let (x0, x1) = (rect.x / size.x * 2.0 - 1.0, (rect.x + rect.w) / size.x * 2.0 - 1.0);
        let (y0, y1) = (1.0 - (rect.y + rect.h) / size.y * 2.0, 1.0 - rect.y / size.y * 2.0);
        let squeeze = Mat4::from_translation(Vec3::new((x0 + x1) / 2.0, (y0 + y1) / 2.0, 0.0))
            * Mat4::from_scale(Vec3::new((x1 - x0) / 2.0, (y1 - y0) / 2.0, 1.0));
        squeeze * inner
    }

    /// Where a point in the world lands in the window, in points; None if it's behind the camera.
    pub fn world_to_screen(&self, point: Vec3) -> Option<Vec2> {
        let clip = self.projection() * self.camera.view_matrix() * point.extend(1.0);
        if clip.w <= 1e-5 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let size = self.window_size();
        Some(Vec2::new((ndc.x + 1.0) / 2.0 * size.x, (1.0 - ndc.y) / 2.0 * size.y))
    }

    /// The ray from the camera through a point in the window: (origin, direction).
    /// Use it to find what's under the mouse.
    pub fn screen_ray(&self, point: Vec2) -> (Vec3, Vec3) {
        let size = self.window_size();
        let ndc = Vec2::new(point.x / size.x * 2.0 - 1.0, 1.0 - point.y / size.y * 2.0);
        let inverse = (self.projection() * self.camera.view_matrix()).inverse();
        let near = inverse.project_point3(ndc.extend(-1.0));
        let far = inverse.project_point3(ndc.extend(1.0));
        (near, (far - near).normalize_or_zero())
    }
}

/// Points around a rounded rectangle, clockwise from the top-left corner's top end.
fn rounded_outline(rect: Rect, r: f32) -> Vec<Vec2> {
    const STEPS: usize = 6;
    let corners = [
        (Vec2::new(rect.x + r, rect.y + r), 180.0f32),
        (Vec2::new(rect.x + rect.w - r, rect.y + r), 270.0),
        (Vec2::new(rect.x + rect.w - r, rect.y + rect.h - r), 0.0),
        (Vec2::new(rect.x + r, rect.y + rect.h - r), 90.0),
    ];
    let mut points = Vec::with_capacity(4 * (STEPS + 1));
    for (center, start) in corners {
        for i in 0..=STEPS {
            let a = (start + 90.0 * i as f32 / STEPS as f32).to_radians();
            points.push(center + Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    points
}
