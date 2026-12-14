//! The engine logo, shown while the game loads and for a moment after.
use std::time::Instant;

use glam::*;
use ogl33::*;

use crate::gl::{ShaderProgram, Texture};
use crate::geometry::Primitive;
use crate::render::shaders::{program, MESH_VERT, SPLASH_FRAG};
use crate::scene::*;
use super::Engine;

const FADE_IN: f32 = 0.5;
const HOLD: f32 = 1.5;
const FADE_OUT: f32 = 0.8;
/// Loading only redraws the splash this often, so it doesn't slow loading down.
const FRAME_TIME: f32 = 1.0 / 60.0;

pub(super) struct Splash {
    logo: Object,
    text: Object,
    bar: Object,
    shader: ShaderProgram,
    white: Texture,
    text_texture: Texture,
    start: Instant,
    last_frame: Instant,
}

impl Splash {
    fn new(default_shader: ShaderId) -> Result<Self, String> {
        let quad = || Object::new(Primitive::Quad.into(), default_shader, TextureId(0), None, None);
        let mut logo = Object::new(Primitive::Mobius.into(), default_shader, TextureId(0), None, None)?;
        logo.transform.scale = Vec3::splat(2.5);

        let mut text = quad()?;
        text.transform.position = Vec3::new(0.0, -1.0, 0.4);
        text.transform.rotation = Quat::from_rotation_x(-0.53);
        text.transform.scale = Vec3::new(2.2, 2.2 * 121.0 / 1146.0, 1.0);

        let mut bar = quad()?;
        bar.transform.rotation = text.transform.rotation;

        Ok(Self {
            logo,
            text,
            bar,
            shader: program(MESH_VERT, SPLASH_FRAG, "Splash")?,
            white: Texture::white(),
            text_texture: Texture::from_png_bytes(include_bytes!("../../textures/engine/logo_text.png"), "logo_text.png", false)?,
            start: Instant::now(),
            last_frame: Instant::now(),
        })
    }
}

impl Engine {
    /// Makes the splash if it should show and doesn't exist yet. False if it shouldn't show.
    fn start_splash(&mut self) -> bool {
        if !self.show_splash || self.splash_done {
            return false;
        }
        if self.splash.is_none() {
            match Splash::new(self.default_shader) {
                Ok(splash) => self.splash = Some(splash),
                Err(e) => {
                    println!("Couldn't show the splash screen: {e}");
                    self.splash_done = true;
                    return false;
                }
            }
        }
        true
    }

    /// Called while loading things: keeps the splash animating (and the window responsive).
    pub(super) fn loading_frame(&mut self) {
        if !self.running || !self.start_splash() {
            return;
        }
        let Some(splash) = &self.splash else { return };
        if splash.last_frame.elapsed().as_secs_f32() < FRAME_TIME {
            return;
        }
        let time = splash.start.elapsed().as_secs_f32();
        self.handle_events();
        self.draw_splash((time / FADE_IN).min(1.0), 1.0);
    }

    /// Shows the splash until it has been up long enough (or a key is pressed), then fades it out.
    pub(super) fn finish_splash(&mut self) {
        if !self.start_splash() {
            return;
        }
        let elapsed = |engine: &Self| engine.splash.as_ref().map(|splash| splash.start.elapsed().as_secs_f32());
        let hold_until = elapsed(self).unwrap_or(0.0).max(FADE_IN + HOLD);
        let mut fade_out_start: Option<Instant> = None;
        while self.running {
            self.handle_events();
            let Some(time) = elapsed(self) else { break };
            if fade_out_start.is_none() && (time >= hold_until || !self.keys_pressed.is_empty() || self.mouse_clicked) {
                fade_out_start = Some(Instant::now());
            }
            let fade_out = fade_out_start.map_or(1.0, |start| 1.0 - start.elapsed().as_secs_f32() / FADE_OUT);
            if fade_out <= 0.0 {
                break;
            }
            self.draw_splash((time / FADE_IN).min(1.0).min(fade_out), 0.0);
        }
        self.splash = None;
        self.splash_done = true;
    }

    /// `fade` 0..1 fades everything in, `loading` 0..1 shows the loading bar.
    fn draw_splash(&mut self, fade: f32, loading: f32) {
        let Some(splash) = &mut self.splash else { return };
        splash.last_frame = Instant::now();
        let time = splash.start.elapsed().as_secs_f32();

        unsafe {
            glClearColor(0.0, 0.0, 0.0, 1.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
        }

        let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 2.0, 3.4), Vec3::ZERO, Vec3::Y);
        let projection = glam::camera::rh::proj::opengl::perspective(45f32.to_radians(), self.aspect, 0.1, 100.0);

        splash.shader.use_program();
        splash.shader.set(c"view", view);
        splash.shader.set(c"projection", projection);
        splash.logo.color = Vec4::new(fade, fade, fade, 1.0);
        splash.logo.draw(&splash.shader, &splash.white);

        let text_shader = &self.text_shader;
        text_shader.use_program();
        text_shader.set(c"view", view);
        text_shader.set(c"projection", projection);
        unsafe {
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        }
        splash.text.color = Vec4::new(1.0, 1.0, 1.0, fade);
        splash.text.draw(text_shader, &splash.text_texture);

        if loading > 0.0 {
            //a faint track with a brighter piece sweeping back and forth along it
            let bar_center = Vec3::new(0.0, -1.32, 0.58);
            let right = splash.bar.transform.rotation * Vec3::X;
            let bar = &mut splash.bar;
            bar.transform.position = bar_center;
            bar.transform.scale = Vec3::new(1.1, 0.012, 1.0);
            bar.color = Vec4::new(1.0, 1.0, 1.0, 0.15 * fade * loading);
            bar.draw(text_shader, &splash.white);
            let sweep = (time * 1.6).sin();
            bar.transform.position = bar_center + right * sweep * 0.42 + Vec3::new(0.0, 0.0, 0.001);
            bar.transform.scale = Vec3::new(0.26, 0.012, 1.0);
            bar.color = Vec4::new(0.55, 0.7, 1.0, 0.9 * fade * loading);
            bar.draw(text_shader, &splash.white);
        }

        unsafe { glDisable(GL_BLEND) };
        if let Some(win) = &self.win {
            win.swap_window();
        }
        super::yield_to_browser();
    }
}
