//! The Engine: owns the window, everything in the scene and the renderer, and runs the game loop.
//!
//! - mod.rs: setup and the game loop
//! - resources.rs: adding textures, shaders, objects, lights, fonts, text, sounds, environments
//! - input.rs: keyboard and mouse
//! - draw.rs: drawing a frame (which render passes run, in what order)
//! - splash.rs: the logo shown while loading
mod draw;
mod input;
mod resources;
mod splash;

use std::collections::HashSet;
use std::time::Instant;

use beryllium::*;
use glam::*;
use ogl33::*;

use crate::gl::{ShaderProgram, Texture};
use crate::render::profiler::GpuProfiler;
use crate::render::shaders::{forward_frag_source, program, MESH_VERT, TEXT_FRAG};
use crate::render::{Renderer, RenderSettings};
use crate::scene::*;
use crate::sound::SoundManager;
use splash::Splash;

pub use input::Key;

const FPS_FONTS: &[&str] = &[
    "/System/Library/Fonts/Monaco.ttf",
    "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];

pub struct Engine {
    pub camera: Camera,
    pub show_fps: bool,
    pub show_splash: bool,
    pub ambient_color: Vec4,
    pub fog_color: Vec3,
    pub fog_density: f32,
    /// Shadows, HDR, bloom, gamma correction, SSAO, deferred shading...
    pub render: RenderSettings,

    objects: Vec<Object>,
    shaders: Vec<ShaderProgram>,
    /// textures[0] is plain white: what objects without a texture use, and what's bound for
    /// material maps that aren't set
    textures: Vec<Texture>,
    default_shader: ShaderId,
    fonts: Vec<Font>,
    texts: Vec<Text>,
    text_shader: ShaderProgram,
    fps_text: Option<TextId>,
    renderer: Renderer,
    profiler: Option<GpuProfiler>,
    screenshot: Option<String>,
    background: Vec3,
    drawable_size: (i32, i32),

    keys_held: HashSet<Key>,
    keys_pressed: HashSet<Key>,
    mouse_delta: Vec2,
    mouse_clicked: bool,
    mouse_locked: bool,

    aspect: f32,
    running: bool,
    start_time: Instant,
    sound: Option<SoundManager>,
    splash: Option<Splash>,
    splash_done: bool,

    //dropped last, after every GL object above
    win: video::GlWindow,
    sdl: Sdl,
}

impl Engine {
    pub fn new(title: &str, width: i32, height: i32, ambient_color: Vec4) -> Result<Self, String> {
        let sdl = Sdl::init(init::InitFlags::EVERYTHING);
        let error = |e| format!("{e:?}");
        sdl.set_gl_context_major_version(3).map_err(error)?;
        sdl.set_gl_context_minor_version(3).map_err(error)?;
        sdl.set_gl_profile(video::GlProfile::Core).map_err(error)?;
        sdl.set_gl_depth_bits(24).map_err(error)?;
        #[cfg(target_os = "macos")]
        sdl.set_gl_context_flags(video::GlContextFlags::FORWARD_COMPATIBLE).map_err(error)?;

        let win = sdl
            .create_gl_window(video::CreateWinArgs {
                title,
                width,
                height,
                allow_high_dpi: true,
                borderless: false,
                resizable: true,
            })
            .map_err(|e| format!("Couldn't make a window and context: {e:?}"))?;

        if let Err(e) = win.set_swap_interval(video::GlSwapInterval::Vsync) {
            println!("Couldn't turn on vsync: {e:?}");
        }

        unsafe {
            load_gl_with(|f_name| win.get_proc_address(f_name.cast()));
            glEnable(GL_DEPTH_TEST);
        }

        let mut engine = Self {
            camera: Camera::new(Vec3::new(0.0, 0.0, 3.0)),
            show_fps: true,
            show_splash: true,
            ambient_color,
            fog_color: Vec3::ZERO,
            fog_density: 0.0,
            render: RenderSettings::default(),
            objects: Vec::new(),
            shaders: Vec::new(),
            textures: vec![Texture::white()],
            default_shader: ShaderId(0),
            fonts: Vec::new(),
            texts: Vec::new(),
            text_shader: program(MESH_VERT, TEXT_FRAG, "Text")?,
            fps_text: None,
            renderer: Renderer::new()?,
            profiler: None,
            screenshot: None,
            background: Vec3::new(0.2, 0.3, 0.3),
            drawable_size: (1, 1),
            keys_held: HashSet::new(),
            keys_pressed: HashSet::new(),
            mouse_delta: Vec2::ZERO,
            mouse_clicked: false,
            mouse_locked: false,
            aspect: 1.0,
            running: true,
            start_time: Instant::now(),
            sound: SoundManager::new()
                .inspect_err(|e| println!("{e}, sound is turned off"))
                .ok(),
            splash: None,
            splash_done: false,
            win,
            sdl,
        };
        engine.default_shader = engine.add_shader(MESH_VERT, &forward_frag_source())
            .map_err(|e| format!("Default lit shader: {e}"))?;
        engine.update_viewport();
        Ok(engine)
    }

    /// Calls `update` every frame with the seconds since the last one, then draws, until quit.
    pub fn run(&mut self, mut update: impl FnMut(&mut Engine, f32)) {
        self.finish_splash();

        let mut last_frame = Instant::now();
        let mut fps_frames: u32 = 0;
        let mut fps_timer = Instant::now();

        while self.running {
            self.handle_events();

            let dt = last_frame.elapsed().as_secs_f32();
            last_frame = Instant::now();

            update(self, dt);

            self.draw();
            if let Some(path) = self.screenshot.take() {
                match self.write_screenshot(&path) {
                    Ok(()) => println!("Saved {path}"),
                    Err(e) => println!("Couldn't save the screenshot: {e}"),
                }
            }
            self.win.swap_window();

            if self.show_fps {
                fps_frames += 1;
                let fps_elapsed = fps_timer.elapsed().as_secs_f32();
                if fps_elapsed >= 1.0 {
                    let fps = fps_frames as f32 / fps_elapsed;
                    self.update_fps_text(&format!("FPS: {:.0} ({:.2} ms)", fps, 1000.0 / fps));
                    fps_frames = 0;
                    fps_timer = Instant::now();
                }
            }
            if let Some(id) = self.fps_text {
                let (aspect, show) = (self.aspect, self.show_fps);
                let text = self.text(id);
                text.visible = show;
                text.transform.position = Vec3::new(-aspect + 0.04, 0.94, 0.0);
            }
        }
    }

    fn update_fps_text(&mut self, content: &str) {
        if self.fps_text.is_none() {
            let id = FPS_FONTS.iter()
                .find_map(|path| self.load_font(path, 32.0).ok())
                .and_then(|font| self.add_text("", font).ok());
            let Some(id) = id else {
                println!("{content}");
                return;
            };
            let _ = self.set_text_align(id, TextAlign::Left);
            let text = self.text(id);
            text.screen = true;
            text.transform.scale = Vec3::splat(0.06);
            text.color = Vec4::new(1.0, 1.0, 0.3, 1.0);
            self.fps_text = Some(id);
        }
        if let Some(id) = self.fps_text {
            let _ = self.set_text(id, content);
        }
    }

    /// Width / height of the window.
    pub fn aspect(&self) -> f32 {
        self.aspect
    }

    /// Seconds since the engine started.
    pub fn time(&self) -> f32 {
        self.start_time.elapsed().as_secs_f32()
    }

    pub fn quit(&mut self) {
        self.running = false;
    }

    pub fn set_background_color(&mut self, r: f32, g: f32, b: f32) {
        self.background = Vec3::new(r, g, b);
    }

    /// Saves the next finished frame as a PNG.
    pub fn save_screenshot(&mut self, path: &str) {
        self.screenshot = Some(path.to_string());
    }

    fn update_viewport(&mut self) {
        let (w, h) = self.win.get_drawable_size();
        self.drawable_size = (w.max(1), h.max(1));
        unsafe { glViewport(0, 0, w, h) };
        self.aspect = w as f32 / h.max(1) as f32;
    }
}
