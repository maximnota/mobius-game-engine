//! Adding things to the engine. Each returns an id to find the thing again later.
use glam::*;

use crate::assets::{decode_hdr, find_asset};
use crate::gl::{ShaderProgram, Texture};
use crate::render::environment::Environment;
use crate::render::shaders::{assign_units, LIGHTING_UNITS};
use crate::render::Sky;
use crate::scene::*;
use crate::sound::SoundId;
use super::Engine;

impl Engine {
    // ---------- shaders ----------

    pub fn load_shader(&mut self, vert_path: &str, frag_path: &str) -> Result<ShaderId, String> {
        let read = |path: &str| std::fs::read_to_string(find_asset(path)).map_err(|e| format!("Couldn't read shader {path}: {e}"));
        let (vert, frag) = (read(vert_path)?, read(frag_path)?);
        self.add_shader(&vert, &frag)
    }

    pub fn add_shader(&mut self, vert_source: &str, frag_source: &str) -> Result<ShaderId, String> {
        let shader = ShaderProgram::from_vert_frag(vert_source, frag_source)?;
        //tell each sampler which texture unit to read from; these never change
        assign_units(&shader, &LIGHTING_UNITS);
        self.shaders.push(shader);
        Ok(ShaderId(self.shaders.len() - 1))
    }

    /// The built-in lit shader every object starts with.
    pub fn default_shader(&self) -> ShaderId {
        self.default_shader
    }

    // ---------- textures ----------

    /// A plain white texture, always there: handy for objects that are just a colour.
    pub fn white_texture(&self) -> TextureId {
        TextureId(0)
    }

    pub fn load_texture(&mut self, path: &str) -> Result<TextureId, String> {
        self.add_texture(|| Texture::from_png(path))
    }

    pub fn add_texture_png(&mut self, bytes: &[u8], name: &str, pixel_art: bool) -> Result<TextureId, String> {
        self.add_texture(|| Texture::from_png_bytes(bytes, name, pixel_art))
    }

    /// A texture from 8-bit RGBA pixels, top row first.
    pub fn add_texture_rgba(&mut self, width: u32, height: u32, pixels: &[u8], pixel_art: bool) -> Result<TextureId, String> {
        self.add_texture(|| Texture::from_rgba(width, height, pixels, pixel_art))
    }

    fn add_texture(&mut self, make: impl FnOnce() -> Result<Texture, String>) -> Result<TextureId, String> {
        self.loading_frame();
        self.textures.push(make()?);
        Ok(TextureId(self.textures.len() - 1))
    }

    // ---------- objects and lights ----------

    pub fn add_object<'p>(&mut self, source: impl Into<MeshSource<'p>>, texture: TextureId, color: Option<Vec4>) -> Result<ObjectId, String> {
        self.loading_frame();
        let object = Object::new(source.into(), self.default_shader, texture, None, color)?;
        Ok(self.push_object(object))
    }

    /// Adds a light with no mesh of its own, e.g. a sun or a flashlight.
    /// For a light you can see, add a normal object and set `light = true` on it instead.
    pub fn add_light(&mut self, kind: LightKind, color: Vec3) -> Result<ObjectId, String> {
        let source = MeshSource::Custom(Vec::new(), Vec::new());
        let mut light = Object::new(source, self.default_shader, self.white_texture(), None, Some(color.extend(1.0)))?;
        light.light = true;
        light.light_kind = kind;
        Ok(self.push_object(light))
    }

    fn push_object(&mut self, object: Object) -> ObjectId {
        self.objects.push(object);
        ObjectId(self.objects.len() - 1)
    }

    pub fn object(&mut self, id: ObjectId) -> &mut Object {
        &mut self.objects[id.0]
    }

    // ---------- text ----------

    pub fn load_font(&mut self, path: &str, size: f32) -> Result<FontId, String> {
        let bytes = std::fs::read(find_asset(path)).map_err(|e| format!("Couldn't open font {path}: {e}"))?;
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
        let align = self.texts[id.0].align();
        self.rebuild_text(id, content, align)
    }

    pub fn set_text_align(&mut self, id: TextId, align: TextAlign) -> Result<(), String> {
        let content = self.texts[id.0].content().to_string();
        self.rebuild_text(id, &content, align)
    }

    fn rebuild_text(&mut self, id: TextId, content: &str, align: TextAlign) -> Result<(), String> {
        let text = &mut self.texts[id.0];
        if text.content() == content && text.align() == align {
            return Ok(());
        }
        text.rebuild(&self.fonts[text.font.0], content, align)
    }

    // ---------- sound ----------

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

    // ---------- environment (image based lighting) ----------

    /// Lights PBR materials (and the background, if `render.skybox`) with a made-up sky.
    pub fn set_environment_sky(&mut self, sky: Sky) -> Result<(), String> {
        self.set_environment(|| Environment::from_sky(&sky))
    }

    /// Lights PBR materials with an equirectangular Radiance .hdr image.
    pub fn load_environment_hdr(&mut self, path: &str) -> Result<(), String> {
        let bytes = std::fs::read(find_asset(path)).map_err(|e| format!("Couldn't open {path}: {e}"))?;
        self.add_environment_hdr(&bytes, path)
    }

    pub fn add_environment_hdr(&mut self, bytes: &[u8], name: &str) -> Result<(), String> {
        let (width, height, rgb) = decode_hdr(bytes).map_err(|e| format!("Couldn't read {name}: {e}"))?;
        self.set_environment(|| Environment::from_equirect(width, height, &rgb))
    }

    pub fn clear_environment(&mut self) {
        self.renderer.environment = None;
    }

    fn set_environment(&mut self, make: impl FnOnce() -> Result<Environment, String>) -> Result<(), String> {
        self.loading_frame();
        self.renderer.environment = None; //free the old one first
        let environment = make();
        self.update_viewport(); //baking changed it
        self.renderer.environment = Some(environment?);
        Ok(())
    }
}
