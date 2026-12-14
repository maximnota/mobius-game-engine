//! Adding things to the engine. Each returns an id to find the thing again later.
use glam::*;

use crate::assets::{decode_hdr, find_asset};
use crate::gl::{ShaderProgram, Texture};
use crate::render::environment::Environment;
use crate::render::shaders::{assign_units, LIGHTING_UNITS};
use crate::render::{Sky, SkyLight};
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

    /// Gives a texture other pixels (as `add_texture_rgba`): whatever shows it, shows those.
    pub fn update_texture_rgba(&mut self, id: TextureId, width: u32, height: u32, pixels: &[u8], pixel_art: bool) -> Result<(), String> {
        *self.textures.get_mut(id.0).ok_or("No such texture")? = Texture::from_rgba(width, height, pixels, pixel_art)?;
        Ok(())
    }

    fn add_texture(&mut self, make: impl FnOnce() -> Result<Texture, String>) -> Result<TextureId, String> {
        self.loading_frame();
        self.textures.push(make()?);
        Ok(TextureId(self.textures.len() - 1))
    }

    // ---------- objects and lights ----------

    /// Adds an object. Objects made from the same primitive or `MeshId` share one mesh, and
    /// are drawn together when they also share a texture and material.
    pub fn add_object<'p>(&mut self, source: impl Into<MeshSource<'p>>, texture: TextureId, color: Option<Vec4>) -> Result<ObjectId, String> {
        self.loading_frame();
        let mesh = match source.into() {
            MeshSource::Shared(id) => self.meshes.get(id.0).cloned().ok_or("No such mesh")?,
            MeshSource::Primitive(primitive) => match self.primitive_meshes.get(&primitive) {
                Some(mesh) => mesh.clone(),
                None => {
                    let mesh = std::rc::Rc::new(crate::Mesh::from_source(MeshSource::Primitive(primitive))?);
                    self.primitive_meshes.insert(primitive, mesh.clone());
                    mesh
                }
            },
            other => std::rc::Rc::new(crate::Mesh::from_source(other)?),
        };
        let object = Object::with_mesh(mesh, self.default_shader, texture, None, color);
        Ok(self.push_object(object))
    }

    /// Makes a mesh (from a model file or your own vertices) that many objects can share:
    /// pass the id to `add_object`.
    pub fn add_mesh<'p>(&mut self, source: impl Into<MeshSource<'p>>) -> Result<MeshId, String> {
        let source = source.into();
        if let MeshSource::Shared(id) = source {
            return Ok(id);
        }
        self.loading_frame();
        self.meshes.push(std::rc::Rc::new(crate::Mesh::from_source(source)?));
        Ok(MeshId(self.meshes.len() - 1))
    }

    /// Gives a mesh from `add_mesh` new vertices: every object using it shows them from the next
    /// frame (for sculpting or painting a mesh while it's on screen).
    pub fn update_mesh(&mut self, id: MeshId, vertices: &[crate::Vertex], indices: &[u32]) -> Result<(), String> {
        let slot = self.meshes.get_mut(id.0).ok_or("No such mesh")?;
        let new = std::rc::Rc::new(crate::Mesh::new(vertices, indices)?);
        let old = std::mem::replace(slot, new.clone());
        for object in &mut self.objects {
            object.swap_mesh(&old, &new);
        }
        Ok(())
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

    /// How far the nearest object is from the camera, of those no bigger than `radius`: to its
    /// box, so 0 inside a big one's (a building's, hilly ground's).
    pub fn nearest_object(&self, radius: f32) -> f32 {
        let eye = self.camera.position;
        self.objects.iter()
            .filter(|o| o.visible && !o.light && o.has_mesh() && (radius == f32::INFINITY || o.bounding_sphere().1 <= radius))
            .map(|o| o.distance_to(eye))
            .fold(f32::INFINITY, f32::min)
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

    /// Adds a sound decoded on another thread (see `decode_sound_file`); no waiting.
    pub fn add_decoded_sound(&mut self, sound: crate::sound::DecodedSound) -> SoundId {
        match &mut self.sound {
            Some(manager) => manager.add_decoded(sound),
            None => SoundId(0),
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

    /// Plays a sound at a volume and speed, maybe looping; the id changes or stops it later.
    pub fn play_sound_with(&mut self, id: SoundId, settings: crate::sound::PlaySettings) -> Option<crate::sound::PlayingId> {
        self.play_sound_through(id, settings, &[])
    }

    /// The same, through some effects, in order.
    pub fn play_sound_through(&mut self, id: SoundId, settings: crate::sound::PlaySettings, effects: &[crate::SoundEffect]) -> Option<crate::sound::PlayingId> {
        self.sound.as_mut()?.play_sound_with(id, settings, effects)
    }

    /// Changes what a playing sound goes through. False: that takes playing it again.
    pub fn set_playing_effects(&mut self, id: crate::sound::PlayingId, effects: &[crate::SoundEffect]) -> bool {
        self.sound.as_mut().is_none_or(|s| s.set_playing_effects(id, effects))
    }

    /// How long a sound is, in seconds.
    pub fn sound_length(&self, id: SoundId) -> f32 {
        self.sound.as_ref().map_or(0.0, |s| s.length(id))
    }

    pub fn stop_playing(&mut self, id: crate::sound::PlayingId) {
        if let Some(sound) = &mut self.sound {
            sound.stop_playing(id);
        }
    }

    pub fn set_playing_volume(&mut self, id: crate::sound::PlayingId, volume: f32) {
        if let Some(sound) = &mut self.sound {
            sound.set_playing_volume(id, volume);
        }
    }

    pub fn set_playing_speed(&mut self, id: crate::sound::PlayingId, speed: f32) {
        if let Some(sound) = &mut self.sound {
            sound.set_playing_speed(id, speed);
        }
    }

    /// Whether it's still going (a looped sound is until stopped).
    pub fn is_playing(&self, id: crate::sound::PlayingId) -> bool {
        self.sound.as_ref().is_some_and(|s| s.is_playing(id))
    }

    pub fn playing_position(&self, id: crate::sound::PlayingId) -> f32 {
        self.sound.as_ref().map_or(0.0, |s| s.playing_position(id))
    }

    /// Stops every sound playing.
    pub fn stop_all_sounds(&mut self) {
        if let Some(sound) = &mut self.sound {
            sound.stop_all();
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

    /// How much sky each place sees, for `render.indoor_ambient` (None: it's all outdoors).
    pub fn set_sky_light(&mut self, grid: Option<SkyLight>) -> Result<(), String> {
        self.renderer.sky_light = grid.map(|g| crate::render::sky_light::SkyLightMap::new(&g)).transpose()?;
        Ok(())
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
