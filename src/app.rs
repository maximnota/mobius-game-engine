use std::collections::HashSet;
use std::time::Instant;

use beryllium::*;
use glam::*;
use ogl33::*;

use super::camera::Camera;
use super::input::Key;
use super::object::*;
use super::primitives::Primitive;
use super::shader::ShaderProgram;
use super::sound::{SoundId, SoundManager};
use super::texture::Texture;
use super::text::*;
use super::clear_color;
use super::environment::{decode_hdr, Environment, Sky, PREFILTER_MAX_LOD};
use super::gpu::Framebuffer;
use super::render::*;

const DEFAULT_VERT_SHADER: &str = include_str!("../shaders/vert_shader.glsl");
const SPLASH_FRAG_SHADER: &str = "#version 330 core
in vec3 frag_normal;

out vec4 final_color;

uniform vec4 color;
uniform mat4 view;

void main() {
    vec3 normal = normalize(frag_normal);
    if (!gl_FrontFacing) {
        normal = -normal;
    }
    vec3 v = mat3(view) * normal;

    vec3 facing = vec3(0.25, 0.4, 1.0);
    vec3 side = vec3(1.0, 0.72, 0.88);
    vec3 up = vec3(0.45, 1.0, 0.7);
    vec3 down = vec3(0.75, 0.2, 1.0);

    float side_weight = v.x * v.x;
    float facing_weight = pow(max(v.z, 0.0), 2.0) + 0.35 * pow(max(-v.z, 0.0), 2.0);
    float up_weight = pow(max(v.y, 0.0), 2.0);
    float down_weight = pow(max(-v.y, 0.0), 2.0);
    float total = max(side_weight + facing_weight + up_weight + down_weight, 0.0001);
    vec3 base = (side * side_weight + facing * facing_weight + up * up_weight + down * down_weight) / total;

    float light = 0.75 + 0.35 * max(dot(normal, normalize(vec3(0.3, 0.7, 0.8))), 0.0);
    final_color = vec4(base * light * color.rgb, 1.0);
}
";
const FPS_FONTS: &[&str] = &[
    "/System/Library/Fonts/Monaco.ttf",
    "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];
const TEXT_FRAG_SHADER: &str = include_str!("../shaders/text_frag_shader.glsl");
pub const MAX_LIGHTS: usize = 16;
const SPLASH_FADE_IN: f32 = 0.5;
const SPLASH_HOLD: f32 = 1.5;
const SPLASH_FADE_OUT: f32 = 0.8;
const SPLASH_FRAME_TIME: f32 = 1.0 / 60.0;

struct Splash {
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
        let mut logo = Object::new(Primitive::Mobius.into(), default_shader, TextureId(0), None, None)?;
        logo.transform.scale = Vec3::splat(2.5);

        let mut text = Object::new(Primitive::Quad.into(), default_shader, TextureId(0), None, None)?;
        text.transform.position = Vec3::new(0.0, -1.0, 0.4);
        text.transform.rotation = Quat::from_rotation_x(-0.53);
        text.transform.scale = Vec3::new(2.2, 2.2 * 121.0 / 1146.0, 1.0);

        let mut bar = Object::new(Primitive::Quad.into(), default_shader, TextureId(0), None, None)?;
        bar.transform.rotation = text.transform.rotation;

        Ok(Self {
            logo,
            text,
            bar,
            shader: ShaderProgram::from_vert_frag(DEFAULT_VERT_SHADER, SPLASH_FRAG_SHADER)?,
            white: Texture::from_png_bytes(include_bytes!("../textures/white.png"), "white.png", false)?,
            text_texture: Texture::from_png_bytes(include_bytes!("../textures/engine/logo_text.png"), "logo_text.png", false)?,
            start: Instant::now(),
            last_frame: Instant::now(),
        })
    }
}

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
    textures: Vec<Texture>,
    //bound to texture units that a material leaves empty, so nothing samples an unbound unit
    blank_texture: Texture,
    default_shader: ShaderId,
    fonts: Vec<Font>,
    texts: Vec<Text>,
    text_shader: ShaderProgram,
    fps_text: Option<TextId>,
    renderer: Renderer,
    profiler: Option<super::profiler::GpuProfiler>,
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

    win: video::GlWindow,
    sdl: Sdl,
}

impl Engine {
    pub fn new(title: &str, width: i32, height: i32, ambient_color: Vec4) -> Result<Self, String> {
        let sdl = Sdl::init(init::InitFlags::EVERYTHING);

        sdl.set_gl_context_major_version(3).map_err(|e| format!("{e:?}"))?;
        sdl.set_gl_context_minor_version(3).map_err(|e| format!("{e:?}"))?;
        sdl.set_gl_profile(video::GlProfile::Core).map_err(|e| format!("{e:?}"))?;
        sdl.set_gl_depth_bits(24).map_err(|e| format!("{e:?}"))?;

        #[cfg(target_os = "macos")]
        {
            sdl.set_gl_context_flags(video::GlContextFlags::FORWARD_COMPATIBLE).map_err(|e| format!("{e:?}"))?;
        }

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
        clear_color(0.2, 0.3, 0.3, 1.0);

        let mut engine = Self {
            camera: Camera::new(Vec3::new(0.0, 0.0, 3.0)),
            show_fps: true,
            show_splash: true,
            ambient_color: ambient_color,
            fog_color: Vec3::ZERO,
            fog_density: 0.0,
            render: RenderSettings::default(),
            objects: Vec::new(),
            shaders: Vec::new(),
            textures: Vec::new(),
            blank_texture: Texture::from_png_bytes(include_bytes!("../textures/white.png"), "white.png", false)?,
            default_shader: ShaderId(0),
            fonts: Vec::new(),
            texts: Vec::new(),
            text_shader: ShaderProgram::from_vert_frag(DEFAULT_VERT_SHADER, TEXT_FRAG_SHADER)?,
            fps_text: None,
            renderer: Renderer::new(DEFAULT_VERT_SHADER)?,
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
            sound: match SoundManager::new() {
                Ok(sound) => Some(sound),
                Err(e) => {
                    println!("{e}, sound is turned off");
                    None
                }
            },
            splash: None,
            splash_done: false,
            win,
            sdl,
        };
        engine.default_shader = engine.add_shader(DEFAULT_VERT_SHADER, &forward_frag_source())
            .map_err(|e| format!("Default lit shader: {e}"))?;
        engine.update_viewport();
        Ok(engine)
    }

    pub fn load_shader(&mut self, vert_path: &str, frag_path: &str) -> Result<ShaderId, String> {
        let vert = std::fs::read_to_string(vert_path)
            .map_err(|e| format!("Couldn't read shader {vert_path}: {e}"))?;
        let frag = std::fs::read_to_string(frag_path)
            .map_err(|e| format!("Couldn't read shader {frag_path}: {e}"))?;
        self.add_shader(&vert, &frag)
    }

    pub fn add_shader(&mut self, vert_source: &str, frag_source: &str) -> Result<ShaderId, String> {
        let shader = ShaderProgram::from_vert_frag(vert_source, frag_source)?;
        //tell each sampler which texture unit to read from; these never change
        assign_units(&shader, &LIGHTING_UNITS);
        self.shaders.push(shader);
        Ok(ShaderId(self.shaders.len() - 1))
    }

    pub fn default_shader(&self) -> ShaderId {
        self.default_shader
    }

    pub fn load_texture(&mut self, path: &str) -> Result<TextureId, String> {
        self.loading_frame();
        self.textures.push(Texture::from_png(path)?);
        Ok(TextureId(self.textures.len() - 1))
    }

    pub fn load_sound(&mut self, path: &str) -> Result<SoundId, String> {
        self.loading_frame();
        match &mut self.sound {
            Some(sound) => sound.load_sound(path),
            None => Ok(SoundId(0)),
        }
    }

    pub fn add_sound(&mut self, bytes: &'static [u8], name: &str) -> Result<SoundId, String> {
        self.loading_frame();
        match &mut self.sound {
            Some(sound) => sound.add_sound(bytes, name),
            None => Ok(SoundId(0)),
        }
    }

    pub fn play_sound(&mut self, id: SoundId) {
        if let Some(sound) = &mut self.sound {
            sound.play_sound(id);
        }
    }

    pub fn play_music(&mut self, id: SoundId, volume_db: f32) {
        if let Some(sound) = &mut self.sound {
            sound.play_music(id, volume_db);
        }
    }

    pub fn add_texture_rgba(&mut self, width: u32, height: u32, pixels: &[u8], pixel_art: bool) -> Result<TextureId, String> {
        self.loading_frame();
        self.textures.push(Texture::from_rgba(width, height, pixels, pixel_art)?);
        Ok(TextureId(self.textures.len() - 1))
    }

    pub fn add_texture_png(&mut self, bytes: &[u8], name: &str, pixel_art: bool) -> Result<TextureId, String> {
        self.loading_frame();
        self.textures.push(Texture::from_png_bytes(bytes, name, pixel_art)?);
        Ok(TextureId(self.textures.len() - 1))
    }

    pub fn set_background_color(&mut self, r: f32, g: f32, b: f32) {
        self.background = Vec3::new(r, g, b);
        clear_color(r, g, b, 1.0);
    }

    /// Lights PBR materials (and the background, if `render.skybox`) with a made-up sky.
    pub fn set_environment_sky(&mut self, sky: Sky) -> Result<(), String> {
        self.loading_frame();
        self.renderer.environment = None;
        let environment = Environment::from_sky(&sky);
        self.update_viewport();
        self.renderer.environment = Some(environment?);
        Ok(())
    }

    /// Lights PBR materials with an equirectangular Radiance .hdr image.
    pub fn load_environment_hdr(&mut self, path: &str) -> Result<(), String> {
        let bytes = std::fs::read(super::find_asset(path)).map_err(|e| format!("Couldn't open {path}: {e}"))?;
        self.add_environment_hdr(&bytes, path)
    }

    pub fn add_environment_hdr(&mut self, bytes: &[u8], name: &str) -> Result<(), String> {
        self.loading_frame();
        let (width, height, rgb) = decode_hdr(bytes).map_err(|e| format!("Couldn't read {name}: {e}"))?;
        self.renderer.environment = None;
        let environment = Environment::from_equirect(width, height, &rgb);
        self.update_viewport();
        self.renderer.environment = Some(environment?);
        Ok(())
    }

    /// Saves the next finished frame as a PNG.
    pub fn save_screenshot(&mut self, path: &str) {
        self.screenshot = Some(path.to_string());
    }

    fn write_screenshot(&self, path: &str) -> Result<(), String> {
        let (width, height) = self.drawable_size;
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        unsafe {
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glPixelStorei(GL_PACK_ALIGNMENT, 1);
            glReadPixels(0, 0, width, height, GL_RGBA, GL_UNSIGNED_BYTE, pixels.as_mut_ptr().cast());
        }
        //OpenGL's rows start at the bottom, PNG's at the top
        let row = width as usize * 4;
        let flipped: Vec<u8> = pixels.chunks_exact(row).rev().flatten().copied().collect();
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&flipped).map_err(|e| e.to_string())
    }

    pub fn clear_environment(&mut self) {
        self.renderer.environment = None;
    }

    pub fn add_object<'p>(&mut self, source: impl Into<MeshSource<'p>>, texture: TextureId, color: Option<Vec4>) -> Result<ObjectId, String> {
        self.loading_frame();
        self.objects.push(Object::new(source.into(), self.default_shader, texture, None, color)?);
        Ok(ObjectId(self.objects.len() - 1))
    }

    /// Adds a light with no mesh of its own, e.g. a sun or a flashlight.
    /// For a light you can see, add a normal object and set `light = true` on it instead.
    pub fn add_light(&mut self, kind: LightKind, color: Vec3) -> Result<ObjectId, String> {
        let source = MeshSource::Custom(Vec::new(), Vec::new());
        let mut light = Object::new(source, self.default_shader, TextureId(0), None, Some(color.extend(1.0)))?;
        light.light = true;
        light.light_kind = kind;
        self.objects.push(light);
        Ok(ObjectId(self.objects.len() - 1))
    }

    pub fn object(&mut self, id: ObjectId) -> &mut Object {
        &mut self.objects[id.0]
    }

    pub fn load_font(&mut self, path: &str, size: f32) -> Result<FontId, String> {
        let bytes = std::fs::read(super::find_asset(path)).map_err(|e| format!("Couldn't open font {path}: {e}"))?;
        self.add_font(&bytes, size)
    }

    pub fn add_font(&mut self, bytes: &[u8], size: f32) -> Result<FontId, String> {
        self.loading_frame();
        self.fonts.push(Font::from_bytes(bytes, size)?);
        Ok(FontId(self.fonts.len() - 1))
    }

    pub fn add_text(&mut self, content: &str, font: FontId) -> Result<TextId, String> {
        self.texts.push(Text::new(font, &self.fonts[font.0], content)?);
        Ok(TextId(self.texts.len() - 1))
    }

    pub fn text(&mut self, id: TextId) -> &mut Text {
        &mut self.texts[id.0]
    }

    pub fn set_text(&mut self, id: TextId, content: &str) -> Result<(), String> {
        let text = &mut self.texts[id.0];
        if text.content() == content {
            return Ok(());
        }
        let align = text.align();
        text.rebuild(&self.fonts[text.font.0], content, align)
    }

    pub fn set_text_align(&mut self, id: TextId, align: TextAlign) -> Result<(), String> {
        let text = &mut self.texts[id.0];
        let content = text.content().to_string();
        text.rebuild(&self.fonts[text.font.0], &content, align)
    }

    pub fn aspect(&self) -> f32 {
        self.aspect
    }

    pub fn time(&self) -> f32 {
        self.start_time.elapsed().as_secs_f32()
    }

    pub fn quit(&mut self) {
        self.running = false;
    }

    pub fn key_held(&self, key: Key) -> bool {
        self.keys_held.contains(&key)
    }

    pub fn key_pressed(&self, key: Key) -> bool {
        self.keys_pressed.contains(&key)
    }

    pub fn mouse_delta(&self) -> Vec2 {
        self.mouse_delta
    }

    pub fn mouse_clicked(&self) -> bool {
        self.mouse_clicked
    }

    pub fn mouse_locked(&self) -> bool {
        self.mouse_locked
    }

    pub fn set_mouse_locked(&mut self, locked: bool) {
        self.mouse_locked = self.sdl.set_relative_mouse_mode(locked).is_ok() && locked;
    }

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

    fn loading_frame(&mut self) {
        if !self.running || !self.start_splash() {
            return;
        }
        let Some((since_frame, time)) = self.splash.as_ref().map(|splash| (splash.last_frame.elapsed().as_secs_f32(), splash.start.elapsed().as_secs_f32())) else { return };
        if since_frame < SPLASH_FRAME_TIME {
            return;
        }
        self.handle_events();
        self.draw_splash((time / SPLASH_FADE_IN).min(1.0), 1.0);
    }

    fn finish_splash(&mut self) {
        if !self.start_splash() {
            return;
        }
        let hold_until = self.splash.as_ref().map_or(0.0, |splash| splash.start.elapsed().as_secs_f32()).max(SPLASH_FADE_IN + SPLASH_HOLD);
        let mut fade_out_start: Option<Instant> = None;
        while self.running {
            self.handle_events();
            let Some(time) = self.splash.as_ref().map(|splash| splash.start.elapsed().as_secs_f32()) else { break };
            if fade_out_start.is_none() && (time >= hold_until || !self.keys_pressed.is_empty() || self.mouse_clicked) {
                fade_out_start = Some(Instant::now());
            }
            let fade_out = fade_out_start.map_or(1.0, |start| 1.0 - start.elapsed().as_secs_f32() / SPLASH_FADE_OUT);
            if fade_out <= 0.0 {
                break;
            }
            let fade = (time / SPLASH_FADE_IN).min(1.0).min(fade_out);
            self.draw_splash(fade, 0.0);
        }
        if let Some(splash) = self.splash.take() {
            splash.shader.delete();
        }
        self.splash_done = true;
    }

    fn draw_splash(&mut self, fade: f32, loading: f32) {
        let Some(mut splash) = self.splash.take() else { return };
        splash.last_frame = Instant::now();
        let time = splash.start.elapsed().as_secs_f32();

        let mut background = [0.0f32; 4];
        unsafe {
            glGetFloatv(GL_COLOR_CLEAR_VALUE, background.as_mut_ptr());
            glClearColor(0.0, 0.0, 0.0, 1.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
        }

        let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 2.0, 3.4), Vec3::ZERO, Vec3::Y);
        let projection = glam::camera::rh::proj::opengl::perspective(45f32.to_radians(), self.aspect, 0.1, 100.0);

        splash.shader.use_program();
        splash.shader.set_mat4(c"view", view);
        splash.shader.set_mat4(c"projection", projection);
        splash.logo.color = Vec4::new(fade, fade, fade, 1.0);
        splash.logo.draw(&splash.shader, &splash.white);

        let text_shader = &self.text_shader;
        text_shader.use_program();
        text_shader.set_mat4(c"view", view);
        text_shader.set_mat4(c"projection", projection);
        unsafe {
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        }
        splash.text.color = Vec4::new(1.0, 1.0, 1.0, fade);
        splash.text.draw(text_shader, &splash.text_texture);

        if loading > 0.0 {
            let bar_center = Vec3::new(0.0, -1.32, 0.58);
            let right = splash.bar.transform.rotation * Vec3::X;
            splash.bar.transform.position = bar_center;
            splash.bar.transform.scale = Vec3::new(1.1, 0.012, 1.0);
            splash.bar.color = Vec4::new(1.0, 1.0, 1.0, 0.15 * fade * loading);
            splash.bar.draw(text_shader, &splash.white);
            let sweep = (time * 1.6).sin();
            splash.bar.transform.position = bar_center + right * sweep * 0.42 + Vec3::new(0.0, 0.0, 0.001);
            splash.bar.transform.scale = Vec3::new(0.26, 0.012, 1.0);
            splash.bar.color = Vec4::new(0.55, 0.7, 1.0, 0.9 * fade * loading);
            splash.bar.draw(text_shader, &splash.white);
        }

        unsafe {
            glDisable(GL_BLEND);
            glClearColor(background[0], background[1], background[2], background[3]);
        }
        self.win.swap_window();
        self.splash = Some(splash);
    }

    fn handle_events(&mut self) {
        self.keys_pressed.clear();
        self.mouse_delta = Vec2::ZERO;
        self.mouse_clicked = false;

        while let Some((event, _)) = self.sdl.poll_events() {
            match event {
                events::Event::Quit => self.running = false,
                events::Event::WindowSizeChanged { .. } => self.update_viewport(),
                events::Event::Key { pressed, repeat, scancode, .. } => {
                    let key = Key(scancode.0);
                    if pressed {
                        if repeat == 0 {
                            self.keys_pressed.insert(key);
                        }
                        self.keys_held.insert(key);
                    } else {
                        self.keys_held.remove(&key);
                    }
                }
                events::Event::MouseButton { pressed: true, .. } => self.mouse_clicked = true,
                events::Event::MouseMotion { x_delta, y_delta, .. } => {
                    self.mouse_delta += Vec2::new(x_delta as f32, y_delta as f32);
                }
                _ => (),
            }
        }
    }

    fn update_viewport(&mut self) {
        let (w, h) = self.win.get_drawable_size();
        self.drawable_size = (w.max(1), h.max(1));
        unsafe { glViewport(0, 0, w, h); }
        self.aspect = w as f32 / h.max(1) as f32;
    }

    fn draw(&mut self) {
        let (width, height) = self.drawable_size;
        if let Err(e) = self.renderer.prepare_targets(&self.render, width, height) {
            println!("{e}; turning off HDR, bloom, SSAO and deferred shading");
            self.render.hdr = false;
            self.render.bloom = false;
            self.render.ssao = false;
            self.render.deferred = false;
            self.render.gamma_correction = false;
            let _ = self.renderer.prepare_targets(&self.render, width, height);
        }
        let settings = self.render.clone();
        match (settings.gpu_timings, &mut self.profiler) {
            (true, Some(profiler)) => profiler.begin_frame(),
            (true, None) => {
                let mut profiler = super::profiler::GpuProfiler::new();
                profiler.begin_frame();
                self.profiler = Some(profiler);
            }
            (false, _) => self.profiler = None,
        }
        let view = self.camera.view_matrix();
        let projection = self.camera.projection_matrix(self.aspect);

        // ---- lights ----
        let lights: Vec<&Object> = self.objects.iter()
            .filter(|object| object.visible && object.light && object.light_range > 0.0)
            .take(MAX_LIGHTS)
            .collect();
        let light_positions: Vec<Vec3> = lights.iter().map(|light| light.transform.position).collect();
        let light_colors: Vec<Vec3> = lights.iter().map(|light| light.color.truncate()).collect();
        let light_ranges: Vec<f32> = lights.iter().map(|light| light.light_range.min(1.0e9)).collect();
        //0 = point, 1 = directional, 2 = spot (matches the #defines in lit/lighting.glsl)
        let light_types: Vec<i32> = lights.iter().map(|light| match light.light_kind {
            LightKind::Point => 0,
            LightKind::Directional { .. } => 1,
            LightKind::Spot { .. } => 2,
        }).collect();
        let light_directions: Vec<Vec3> = lights.iter().map(|light| match light.light_kind {
            LightKind::Point => Vec3::ZERO,
            LightKind::Directional { direction } | LightKind::Spot { direction, .. } => direction.normalize_or_zero(),
        }).collect();
        //the shader compares cosines, so send cos(angle) instead of the angle itself
        let light_cutoffs: Vec<Vec2> = lights.iter().map(|light| match light.light_kind {
            LightKind::Spot { inner_angle, outer_angle, .. } => {
                let outer = outer_angle.max(inner_angle);
                Vec2::new(inner_angle.to_radians().cos(), outer.to_radians().cos())
            }
            _ => Vec2::ZERO,
        }).collect();

        // ---- shadow maps (drawn from each light's point of view) ----
        let shadows = self.renderer.shadows.render(&settings, &self.camera, &lights, &self.objects, &self.textures);
        mark(&mut self.profiler, "shadows");

        // ---- uniforms that are the same for every object this frame ----
        let renderer = &self.renderer;
        let screen_size = Vec2::new(width as f32, height as f32);
        let inverse_view_projection = (projection * view).inverse();
        let internal = [&renderer.gbuffer_program, &renderer.deferred_program, &renderer.prepass_program];
        for shader in self.shaders.iter().chain(internal) {
            shader.use_program();
            shader.set_mat4(c"view", view);
            shader.set_mat4(c"projection", projection);
            shader.set_mat4(c"inverse_view_projection", inverse_view_projection);
            shader.set_vec3(c"view_pos", self.camera.position);
            shader.set_vec3(c"fog_color", self.fog_color);
            shader.set_f32(c"fog_density", self.fog_density);
            shader.set_vec4(c"ambient_color", self.ambient_color);
            shader.set_i32(c"gamma_correction", settings.gamma_correction as i32);
            shader.set_i32(c"blinn_phong", settings.blinn_phong as i32);

            shader.set_i32(c"light_count", lights.len() as i32);
            shader.set_i32_array(c"light_types", &light_types);
            shader.set_vec3_array(c"light_positions", &light_positions);
            shader.set_vec3_array(c"light_directions", &light_directions);
            shader.set_vec2_array(c"light_cutoffs", &light_cutoffs);
            shader.set_vec3_array(c"light_colors", &light_colors);
            shader.set_f32_array(c"light_ranges", &light_ranges);
            shader.set_i32_array(c"light_shadows", &shadows.light_shadows);
            shader.set_mat4_array(c"shadow_matrices", &shadows.matrices);
            shader.set_vec2_array(c"shadow_offsets", &shadows.offsets);
            shader.set_f32_array(c"point_shadow_far", &shadows.point_far);

            shader.set_i32(c"has_environment", renderer.environment.is_some() as i32);
            shader.set_f32(c"prefilter_max_lod", PREFILTER_MAX_LOD);
            shader.set_f32(c"environment_intensity", settings.environment_intensity);
            shader.set_i32(c"has_ssao", settings.ssao as i32);
            shader.set_vec2(c"screen_size", screen_size);
        }

        let default = self.default_shader;
        let drawable = |object: &&Object| object.visible && object.has_mesh();
        let scene_fbo = if settings.uses_post() { renderer.scene.as_ref().map(|scene| &scene.fbo) } else { None };
        let bind_scene = || match scene_fbo {
            Some(fbo) => fbo.bind(),
            None => Framebuffer::bind_default(),
        };
        unsafe { glViewport(0, 0, width, height); }

        // ---- deferred: every default-shader object's surface into the G-buffer ----
        if settings.deferred {
            if let Some(gbuffer) = &renderer.gbuffer {
                gbuffer.clear();
                let program = &renderer.gbuffer_program;
                unsafe { glEnable(GL_FRAMEBUFFER_SRGB); } //so the sRGB albedo texture gets encoded on write
                for object in self.objects.iter().filter(drawable).filter(|object| object.shader == default) {
                    self.apply_material(program, object);
                    object.draw(program, &self.textures[object.texture.0]);
                }
                unsafe { glDisable(GL_FRAMEBUFFER_SRGB); }
            }
            mark(&mut self.profiler, "gbuffer");
        }

        // ---- clear the scene target (the HDR buffer, or the window when nothing needs one) ----
        bind_scene();
        let background = if settings.gamma_correction { self.background.powf(2.2) } else { self.background };
        unsafe {
            glClearColor(background.x, background.y, background.z, 1.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
        }

        // ---- forward: depth prepass (plus normals when SSAO needs them) ----
        let prepassed = !settings.deferred && (settings.depth_prepass || settings.ssao);
        if prepassed {
            match &renderer.prepass {
                Some(prepass) => {
                    //shares the scene's depth texture, which was just cleared
                    prepass.fbo.bind();
                    let zero = [0.0f32; 4];
                    unsafe { glClearBufferfv(GL_COLOR, 0, zero.as_ptr()); }
                }
                None => unsafe { glColorMask(GL_FALSE, GL_FALSE, GL_FALSE, GL_FALSE); },
            }
            let program = &renderer.prepass_program;
            for object in self.objects.iter().filter(drawable).filter(|object| object.shader == default) {
                object.draw(program, &self.textures[object.texture.0]);
            }
            unsafe { glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE); }
            mark(&mut self.profiler, "prepass");
        }

        if settings.ssao {
            renderer.run_ssao(&settings, view, projection);
            unsafe { glViewport(0, 0, width, height); }
            mark(&mut self.profiler, "ssao");
        }

        bind_scene();
        renderer.bind_lighting_textures(settings.ssao);

        if let (true, Some(fbo)) = (settings.deferred, scene_fbo) {
            renderer.run_deferred_lighting(fbo, width, height);
            mark(&mut self.profiler, "deferred lighting");
        }

        for object in self.objects.iter().filter(drawable) {
            let shader = &self.shaders[object.shader.0];
            if object.shader == default {
                if settings.deferred {
                    continue; //already lit from the G-buffer
                }
            } else {
                //your own shaders: lights don't light themselves
                shader.use_program();
                shader.set_i32(c"light_count", if object.light { 0 } else { lights.len() as i32 });
                shader.set_vec4(c"ambient_color", if object.light { Vec4::ONE } else { self.ambient_color });
            }
            //objects already in the depth buffer only need to match it; the rest test and write as usual
            let in_prepass = prepassed && object.shader == default;
            unsafe {
                glDepthFunc(if in_prepass { GL_LEQUAL } else { GL_LESS });
                glDepthMask(if in_prepass { GL_FALSE } else { GL_TRUE });
            }
            self.apply_material(shader, object);
            object.draw(shader, &self.textures[object.texture.0]);
        }
        unsafe {
            glDepthFunc(GL_LESS);
            glDepthMask(GL_TRUE);
        }
        mark(&mut self.profiler, "forward");

        if let (true, Some(environment)) = (settings.skybox, &renderer.environment) {
            environment.draw_skybox(view, projection, settings.skybox_blur, 1.0);
        }

        // ---- world-space text ----
        self.text_shader.use_program();
        self.text_shader.set_mat4(c"view", view);
        self.text_shader.set_mat4(c"projection", projection);
        unsafe {
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glDepthMask(GL_FALSE);
            glActiveTexture(GL_TEXTURE0);
        }
        for text in self.texts.iter().filter(|text| text.visible && !text.screen) {
            self.draw_text(text);
        }
        unsafe {
            glDepthMask(GL_TRUE);
            glDisable(GL_BLEND);
        }

        mark(&mut self.profiler, "sky+text");

        // ---- bloom, tone mapping, gamma: HDR buffer -> window ----
        if settings.uses_post() {
            let bloom = renderer.run_bloom(&settings);
            mark(&mut self.profiler, "bloom");
            renderer.composite(&settings, width, height, bloom);
            mark(&mut self.profiler, "composite");
        }

        // ---- screen text, on top of everything ----
        self.text_shader.use_program();
        self.text_shader.set_mat4(c"view", Mat4::IDENTITY);
        self.text_shader.set_mat4(c"projection", glam::camera::rh::proj::opengl::orthographic(-self.aspect, self.aspect, -1.0, 1.0, -1.0, 1.0));
        unsafe {
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glDisable(GL_DEPTH_TEST);
            glActiveTexture(GL_TEXTURE0);
        }
        for text in self.texts.iter().filter(|text| text.visible && text.screen) {
            self.draw_text(text);
        }
        unsafe {
            glEnable(GL_DEPTH_TEST);
            glDisable(GL_BLEND);
        }
        mark(&mut self.profiler, "ui");
        if let Some(profiler) = &mut self.profiler {
            profiler.end_frame();
            profiler.report();
        }
    }

    fn apply_material(&self, shader: &ShaderProgram, object: &Object) {
        shader.use_program();
        let material = &object.material;
        let shading = if object.light { Shading::Unlit } else { material.shading };
        shader.set_i32(c"material.shading", match shading {
            Shading::Phong => 0,
            Shading::Pbr => 1,
            Shading::Unlit => 2,
        });
        shader.set_vec3(c"material.ambient", material.ambient.unwrap_or(object.color.truncate()));
        shader.set_vec3(c"material.specular", material.specular);
        shader.set_f32(c"material.shininess", material.shininess.max(1.0));
        shader.set_f32(c"material.emission_strength", material.emission_strength);
        shader.set_f32(c"material.parallax_scale", material.parallax_scale);
        shader.set_f32(c"material.metallic", material.metallic);
        shader.set_f32(c"material.roughness", material.roughness);
        shader.set_f32(c"material.ao", material.ao);

        let maps = [
            (c"material.has_specular_map", material.specular_map, GL_TEXTURE1),
            (c"material.has_emission_map", material.emission_map, GL_TEXTURE2),
            (c"material.has_normal_map", material.normal_map, GL_TEXTURE3),
            (c"material.has_depth_map", material.depth_map, GL_TEXTURE4),
            (c"material.has_metallic_map", material.metallic_map, GL_TEXTURE5),
            (c"material.has_roughness_map", material.roughness_map, GL_TEXTURE6),
            (c"material.has_ao_map", material.ao_map, GL_TEXTURE7),
        ];
        for (has_map, map, unit) in maps {
            shader.set_i32(has_map, map.is_some() as i32);
            unsafe { glActiveTexture(unit); }
            match map {
                Some(map) => self.textures[map.0].bind(),
                None => self.blank_texture.bind(),
            }
        }
    }

    fn draw_text(&self, text: &Text) {
        self.text_shader.set_mat4(c"model", text.transform.to_mat4());
        self.text_shader.set_vec4(c"color", text.color);
        self.fonts[text.font.0].texture.bind();
        text.mesh.draw();
    }
}

fn mark(profiler: &mut Option<super::profiler::GpuProfiler>, name: &'static str) {
    if let Some(profiler) = profiler {
        profiler.mark(name);
    }
}
