//! The Engine: owns the window, everything in the scene and the renderer, and runs the game loop.
//!
//! - mod.rs: setup and the game loop
//! - resources.rs: adding textures, shaders, objects, lights, fonts, text, sounds, environments
//! - input.rs: keyboard and mouse
//! - draw.rs: drawing a frame (which render passes run, in what order)
//! - splash.rs: the logo shown while loading
mod draw;
mod input;
mod plain;
mod resources;
#[cfg(target_os = "macos")]
mod offscreen;
mod splash;
mod ui;

use std::collections::HashSet;
use std::time::Instant;

use beryllium::*;
use glam::*;
use ogl33::*;

use crate::gl::{ShaderProgram, Texture};
use crate::render::overlay::Overlay;
use crate::render::profiler::GpuProfiler;
use crate::render::shaders::{forward_frag_source, program, MESH_VERT, TEXT_FRAG};
use crate::render::{Renderer, RenderSettings};
use crate::scene::*;
use crate::sound::SoundManager;
use splash::Splash;

pub use plain::{Highlight, LittleScene, Piece};
pub use input::{Finger, Gamepad, Key, MouseButton};

const FPS_FONTS: &[&str] = &[
    "/System/Library/Fonts/Monaco.ttf",
    "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];

pub struct Engine {
    pub camera: Camera,
    pub show_fps: bool,
    /// Frames a second while the window isn't the one in use (another app is), to leave the
    /// computer's power to it; 0 runs at full speed regardless. A minimized or hidden window runs
    /// at 5.
    pub background_fps: f32,
    /// The window has the keyboard (is the one in use), and isn't minimized or hidden.
    pub(crate) focused: bool,
    pub(crate) minimized: bool,
    pub show_splash: bool,
    pub ambient_color: Vec4,
    pub fog_color: Vec3,
    pub fog_density: f32,
    /// Shadows, HDR, bloom, gamma correction, SSAO, deferred shading...
    pub render: RenderSettings,

    objects: Vec<Object>,
    /// Meshes from `add_mesh`, and each primitive's mesh, made the first time it's used.
    meshes: Vec<std::rc::Rc<crate::Mesh>>,
    primitive_meshes: std::collections::HashMap<crate::Primitive, std::rc::Rc<crate::Mesh>>,
    shaders: Vec<ShaderProgram>,
    /// textures[0] is plain white: what objects without a texture use, and what's bound for
    /// material maps that aren't set
    textures: Vec<Texture>,
    default_shader: ShaderId,
    fonts: Vec<Font>,
    texts: Vec<Text>,
    text_shader: ShaderProgram,
    fps_text: Option<TextId>,
    /// The engine's own vsync (see `pace`): whether it's on, the display's refresh rate (asked
    /// again now and then: the window can move to another screen), and when the next frame is due.
    paced: std::cell::Cell<bool>,
    refresh_hz: f64,
    refresh_checked: Option<Instant>,
    next_frame: Instant,
    /// Dynamic resolution (see `RenderSettings::dynamic_resolution`): the fraction of the
    /// resolution scale drawn at, when the last frame's work began, and the average work time.
    dynamic_scale: f32,
    frame_began: Instant,
    work_ms: f64,
    frames_since_change: u32,
    /// The work time just before the last step down, to see whether it helped (it doesn't
    /// when the CPU is what's slow), and how many frames to wait before trying again if not.
    work_before_drop: Option<f64>,
    hold_frames: u32,
    renderer: Renderer,
    profiler: Option<GpuProfiler>,
    /// Made on first use, if occlusion culling is on.
    occlusion: Option<crate::render::occlusion::Occlusion>,
    /// Temporal antialiasing: frames drawn (for the jitter pattern and which history to write)
    /// and last frame's view-projection without jitter (to find where pixels were).
    taa_frame: u64,
    taa_previous: Option<Mat4>,
    screenshot: Option<String>,
    background: Vec3,
    drawable_size: (i32, i32),

    keys_held: HashSet<Key>,
    keys_pressed: HashSet<Key>,
    mouse_delta: Vec2,
    mouse_clicked: bool,
    mouse_locked: bool,
    mouse_position: Vec2,
    mouse_held: [bool; 3],
    mouse_pressed: [bool; 3],
    mouse_released: [bool; 3],
    mouse_double_clicked: bool,
    mouse_wheel: Vec2,
    typed_text: String,
    gamepads: Vec<input::Gamepad>,
    fingers: Vec<input::Finger>,
    pinch: input::Pinch,
    had_input: bool,
    overlay: Overlay,
    /// An endless grid drawn under the scene (off by default), for editors.
    pub grid: crate::render::grid::Grid,
    /// Particles, beams and trails: filled anew for each frame.
    pub effects: crate::render::effects::Effects,
    effect_renderer: crate::render::effects::EffectRenderer,
    /// Little scenes drawn into pictures, and outlines (see `plain`): made on first use.
    plain: Option<plain::Plain>,
    highlights: Vec<Highlight>,
    view_rect: Option<crate::render::overlay::Rect>,
    grid_renderer: crate::render::grid::GridRenderer,

    aspect: f32,
    running: bool,
    start_time: Instant,
    sound: Option<SoundManager>,
    splash: Option<Splash>,
    splash_done: bool,

    //dropped last, after every GL object above
    //(neither when drawing without a window: see `offscreen`)
    win: Option<video::GlWindow>,
    sdl: Option<Sdl>,
}

impl Engine {
    pub fn new(title: &str, width: i32, height: i32, ambient_color: Vec4) -> Result<Self, String> {
        //a click on an unfocused window counts as a click, not only as focusing the window
        unsafe {
            use fermium::hints::{SDL_SetHint, SDL_HINT_MOUSE_FOCUS_CLICKTHROUGH};
            SDL_SetHint(SDL_HINT_MOUSE_FOCUS_CLICKTHROUGH.as_ptr().cast(), c"1".as_ptr());
            //a Mac's trackpad says where its fingers are (for `pinch`), as well as being the mouse
            SDL_SetHint(c"SDL_TRACKPAD_IS_TOUCH_ONLY".as_ptr(), c"1".as_ptr());
        }
        //browsers' SDL has no force feedback (haptic) or sensors, and asking for them fails
        #[cfg(target_os = "emscripten")]
        let sdl = Sdl::init(init::InitFlags::VIDEO | init::InitFlags::AUDIO | init::InitFlags::EVENTS | init::InitFlags::JOYSTICK | init::InitFlags::GAMECONTROLLER | init::InitFlags::TIMER);
        #[cfg(not(target_os = "emscripten"))]
        let sdl = Sdl::init(init::InitFlags::EVERYTHING);
        let error = |e| format!("{e:?}");
        sdl.set_gl_context_major_version(3).map_err(error)?;
        //in a browser: OpenGL ES 3.0, which is WebGL2
        #[cfg(target_os = "emscripten")]
        {
            sdl.set_gl_context_minor_version(0).map_err(error)?;
            sdl.set_gl_profile(video::GlProfile::ES).map_err(error)?;
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            sdl.set_gl_context_minor_version(3).map_err(error)?;
            sdl.set_gl_profile(video::GlProfile::Core).map_err(error)?;
        }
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

        //macOS ties OpenGL's vsync to 60Hz even on 120Hz (ProMotion) screens, and lets the
        //screen drop to whatever it likes in between; the engine paces frames itself there instead
        //(see `pace`). The window server shows finished frames without tearing either way.
        let interval = if cfg!(target_os = "macos") && std::env::var_os("MOBIUS_GLVSYNC").is_none() { video::GlSwapInterval::Immediate } else { video::GlSwapInterval::Vsync };
        if let Err(e) = win.set_swap_interval(interval) {
            println!("Couldn't set vsync: {e:?}");
        }

        unsafe {
            load_gl_with(|f_name| win.get_proc_address(f_name.cast()));
        }
        Self::build(Some(win), Some(sdl), ambient_color)
    }

    /// An engine that draws pictures `width` by `height` with no window, sound or input (see
    /// `picture`): for checking how things look without taking over the screen. Macs only.
    #[cfg(target_os = "macos")]
    pub fn offscreen(width: i32, height: i32, ambient_color: Vec4) -> Result<Self, String> {
        offscreen::start(width, height)?;
        let mut engine = Self::build(None, None, ambient_color)?;
        engine.show_splash = false;
        engine.drawable_size = (width, height);
        engine.aspect = width as f32 / height as f32;
        Ok(engine)
    }

    /// Draws `frames` frames (so what builds up over a few of them has) and saves the last as a PNG.
    pub fn picture(&mut self, path: &str, frames: u32) -> Result<(), String> {
        for _ in 0..frames.max(1) {
            self.draw();
        }
        self.write_screenshot(path)
    }

    /// Where the mouse is, and whether its left button is down, for an engine with no window.
    #[cfg(target_os = "macos")]
    pub fn set_mouse(&mut self, at: glam::Vec2, held: bool) {
        self.mouse_position = at;
        self.mouse_pressed[0] = held && !self.mouse_held[0];
        self.mouse_released[0] = !held && self.mouse_held[0];
        self.mouse_held[0] = held;
    }

    /// Says whether a key is down, as `set_mouse` does for the mouse.
    pub fn set_key(&mut self, key: Key, held: bool) {
        self.keys_pressed.remove(&key);
        if held && self.keys_held.insert(key) {
            self.keys_pressed.insert(key);
        } else if !held {
            self.keys_held.remove(&key);
        }
    }

    /// The engine itself, once OpenGL is there to draw with.
    fn build(win: Option<video::GlWindow>, sdl: Option<Sdl>, ambient_color: Vec4) -> Result<Self, String> {
        unsafe { glEnable(GL_DEPTH_TEST) };
        let windowed = win.is_some();
        let mut engine = Self {
            camera: Camera::new(Vec3::new(0.0, 0.0, 3.0)),
            show_fps: true,
            background_fps: 15.0,
            focused: true,
            minimized: false,
            show_splash: true,
            ambient_color,
            fog_color: Vec3::ZERO,
            fog_density: 0.0,
            render: RenderSettings::default(),
            objects: Vec::new(),
            meshes: Vec::new(),
            primitive_meshes: Default::default(),
            shaders: Vec::new(),
            textures: vec![Texture::white()],
            default_shader: ShaderId(0),
            fonts: Vec::new(),
            texts: Vec::new(),
            text_shader: program(MESH_VERT, TEXT_FRAG, "Text")?,
            fps_text: None,
            paced: std::cell::Cell::new(cfg!(target_os = "macos")),
            refresh_hz: 60.0,
            refresh_checked: None,
            next_frame: Instant::now(),
            dynamic_scale: 1.0,
            frame_began: Instant::now(),
            work_ms: 0.0,
            frames_since_change: 0,
            work_before_drop: None,
            hold_frames: 0,
            renderer: Renderer::new()?,
            profiler: None,
            occlusion: None,
            taa_frame: 0,
            taa_previous: None,
            screenshot: None,
            background: Vec3::new(0.2, 0.3, 0.3),
            drawable_size: (1, 1),
            keys_held: HashSet::new(),
            keys_pressed: HashSet::new(),
            mouse_delta: Vec2::ZERO,
            mouse_clicked: false,
            mouse_locked: false,
            mouse_position: Vec2::ZERO,
            mouse_held: [false; 3],
            mouse_pressed: [false; 3],
            mouse_released: [false; 3],
            mouse_double_clicked: false,
            mouse_wheel: Vec2::ZERO,
            typed_text: String::new(),
            gamepads: Vec::new(),
            fingers: Vec::new(),
            pinch: Default::default(),
            had_input: false,
            overlay: Overlay::new()?,
            grid: Default::default(),
            effects: Default::default(),
            effect_renderer: crate::render::effects::EffectRenderer::new()?,
            plain: None,
            highlights: Vec::new(),
            view_rect: None,
            grid_renderer: crate::render::grid::GridRenderer::new()?,
            aspect: 1.0,
            running: true,
            start_time: Instant::now(),
            sound: windowed.then(SoundManager::new).and_then(|s| s.inspect_err(|e| println!("{e}, sound is turned off")).ok()),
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
            let frame_start = Instant::now();
            self.handle_events();

            let dt = last_frame.elapsed().as_secs_f32();
            last_frame = Instant::now();

            let t = Instant::now();
            update(self, dt);
            let update_ms = t.elapsed().as_secs_f64() * 1000.0;

            self.draw();
            if let Some(path) = self.screenshot.take() {
                match self.write_screenshot(&path) {
                    Ok(()) => println!("Saved {path}"),
                    Err(e) => println!("Couldn't save the screenshot: {e}"),
                }
            }
            let t = Instant::now();
            if let Some(win) = &self.win {
                win.swap_window();
            }
            let swap_ms = t.elapsed().as_secs_f64() * 1000.0;
            yield_to_browser();
            let t = Instant::now();
            if self.paced.get() {
                self.pace();
            }
            if let Some(profiler) = &mut self.profiler {
                profiler.cpu("(update)", update_ms);
                profiler.cpu("(swap)", swap_ms);
                profiler.cpu("(pace)", t.elapsed().as_secs_f64() * 1000.0);
            }
            self.rest(frame_start);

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

    /// Whether the window is the one in use (has the keyboard, and isn't minimized).
    pub fn focused(&self) -> bool {
        self.focused && !self.minimized
    }

    /// Out of use (see `background_fps`): waits out the rest of a slower frame.
    fn rest(&mut self, frame_start: Instant) {
        if cfg!(target_os = "emscripten") || self.focused() {
            return; //(a browser slows a hidden tab itself)
        }
        let fps = if self.minimized { 5.0 } else { self.background_fps };
        if fps <= 0.0 {
            return;
        }
        let period = std::time::Duration::from_secs_f32(1.0 / fps);
        let spent = frame_start.elapsed();
        if spent < period {
            std::thread::sleep(period - spent);
        }
        self.next_frame = Instant::now(); //pacing starts afresh once it's back in use
    }

    /// The engine's own vsync: waits until the next refresh of the screen is due, at the screen's
    /// real rate (120 on a ProMotion Mac). Sleeps most of the way, then spins the last moment,
    /// as sleeping alone overshoots by a millisecond or more.
    fn pace(&mut self) {
        use std::time::Duration;
        if self.refresh_checked.is_none_or(|t| t.elapsed().as_secs_f32() > 1.0) {
            self.refresh_hz = display_refresh_rate().unwrap_or(60.0);
            self.refresh_checked = Some(Instant::now());
        }
        let period = Duration::from_secs_f64(1.0 / self.refresh_hz.clamp(30.0, 500.0));
        let now = Instant::now();
        self.adjust_resolution(now - self.frame_began, period);
        //a frame took too long: start counting again from now rather than racing to catch up
        let due = if self.next_frame + period < now { now } else { self.next_frame };
        loop {
            let now = Instant::now();
            if now >= due {
                break;
            }
            let left = due - now;
            if left > Duration::from_micros(1500) {
                std::thread::sleep(left - Duration::from_micros(1000));
            } else {
                std::hint::spin_loop();
            }
        }
        self.next_frame = due + period;
        self.frame_began = Instant::now();
    }

    /// Dynamic resolution: from how long the frame's work took (updating, drawing, and waiting
    /// for the GPU at the swap), steps the resolution down while it's near the refresh period
    /// and back up when there's room to spare. Steps are coarse and spaced out, as each one
    /// makes new render targets.
    fn adjust_resolution(&mut self, work: std::time::Duration, period: std::time::Duration) {
        const LOWEST: f32 = 0.7;
        const STEP: f32 = 0.05;
        if !(self.render.dynamic_resolution && self.render.temporal_aa) {
            self.dynamic_scale = 1.0;
            return;
        }
        let period_ms = period.as_secs_f64() * 1000.0;
        //one long hitch (loading, a script) isn't the GPU being too slow: count it as one period
        let ms = (work.as_secs_f64() * 1000.0).min(period_ms * 2.0);
        self.work_ms += (ms - self.work_ms) * 0.1;
        self.frames_since_change += 1;
        self.hold_frames = self.hold_frames.saturating_sub(1);
        if self.frames_since_change < 30 {
            return;
        }
        //the last step down didn't make frames quicker: the GPU isn't what holds them back,
        //so go back to the sharper picture and leave it be for a while
        if let Some(before) = self.work_before_drop.take() {
            if self.work_ms > before * 0.97 {
                self.dynamic_scale = (self.dynamic_scale + STEP).min(1.0);
                self.frames_since_change = 0;
                self.hold_frames = 1200;
                return;
            }
        }
        let scale = if self.work_ms > period_ms * 0.95 && self.hold_frames == 0 {
            (self.dynamic_scale - STEP).max(LOWEST)
        } else if self.work_ms < period_ms * 0.75 {
            (self.dynamic_scale + STEP).min(1.0)
        } else {
            self.dynamic_scale
        };
        if scale != self.dynamic_scale {
            if scale < self.dynamic_scale {
                self.work_before_drop = Some(self.work_ms);
            }
            self.dynamic_scale = scale;
            self.frames_since_change = 0;
        }
    }

    /// The fraction of the resolution scale dynamic resolution is drawing at now (1 = all).
    pub fn dynamic_resolution(&self) -> f32 {
        self.dynamic_scale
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
        let Some(win) = &self.win else { return };
        let (w, h) = win.get_drawable_size();
        self.drawable_size = (w.max(1), h.max(1));
        unsafe { glViewport(0, 0, w, h) };
        self.aspect = w as f32 / h.max(1) as f32;
    }
}

/// In a browser the page only draws once the program gives control back, so each frame does that
/// (the game is built with Emscripten's ASYNCIFY, which lets this return next frame).
#[cfg(target_os = "emscripten")]
pub(crate) fn yield_to_browser() {
    unsafe extern "C" {
        fn emscripten_sleep(ms: u32);
    }
    unsafe { emscripten_sleep(0) };
}

#[cfg(not(target_os = "emscripten"))]
pub(crate) fn yield_to_browser() {}

/// The refresh rate of the screen the window is on, if SDL knows it.
fn display_refresh_rate() -> Option<f64> {
    #[cfg(not(target_os = "emscripten"))]
    unsafe {
        use fermium::video::*;
        let window = SDL_GL_GetCurrentWindow();
        if window.is_null() {
            return None;
        }
        let display = SDL_GetWindowDisplayIndex(window);
        let mut mode: SDL_DisplayMode = std::mem::zeroed();
        if display < 0 || SDL_GetCurrentDisplayMode(display, &mut mode) != 0 || mode.refresh_rate <= 0 {
            return None;
        }
        Some(mode.refresh_rate as f64)
    }
    #[cfg(target_os = "emscripten")]
    None
}
