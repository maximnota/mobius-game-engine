//! Drawing one frame. The order of the passes:
//! shadows -> (deferred: G-buffer) -> (forward: depth prepass) -> SSAO -> lighting ->
//! skybox -> world text -> bloom + tone mapping into the window -> screen text.
use glam::*;
use ogl33::*;

use crate::gl::{ShaderProgram, Texture};
use crate::render::environment::PREFILTER_MAX_LOD;
use crate::render::profiler::{mark, GpuProfiler};
use crate::render::uniforms::{FrameUniforms, LightData, MAX_LIGHTS};
use crate::scene::*;
use super::Engine;

impl Engine {
    pub(super) fn draw(&mut self) {
        let (width, height) = self.drawable_size;
        if let Err(e) = self.renderer.prepare_targets(&self.render, width, height) {
            println!("{e}; turning off HDR, bloom, SSAO and deferred shading");
            let render = &mut self.render;
            (render.hdr, render.bloom, render.ssao, render.deferred, render.gamma_correction) = (false, false, false, false, false);
            let _ = self.renderer.prepare_targets(&self.render, width, height);
        }
        let settings = self.render.clone();
        if settings.gpu_timings {
            self.profiler.get_or_insert_with(GpuProfiler::new).begin_frame();
        } else {
            self.profiler = None;
        }
        let view = self.camera.view_matrix();
        let projection = self.camera.projection_matrix(self.aspect);

        // ---- shadow maps (drawn from each light's point of view) ----
        let lights: Vec<&Object> = self.objects.iter()
            .filter(|object| object.visible && object.light && object.light_range > 0.0)
            .take(MAX_LIGHTS)
            .collect();
        let shadows = self.renderer.shadows.render(&settings, &self.camera, &lights, &self.objects, &self.textures);
        mark(&mut self.profiler, "shadows");

        // ---- uniforms that are the same for every object this frame ----
        let renderer = &self.renderer;
        let light_data = LightData::gather(&lights);
        let frame = FrameUniforms {
            view,
            projection,
            camera_position: self.camera.position,
            ambient_color: self.ambient_color,
            fog_color: self.fog_color,
            fog_density: self.fog_density,
            screen_size: Vec2::new(width as f32, height as f32),
            has_environment: renderer.environment.is_some(),
            prefilter_max_lod: PREFILTER_MAX_LOD,
            settings: &settings,
            lights: &light_data,
            shadows: &shadows,
        };
        let internal = [&renderer.gbuffer_program, &renderer.deferred_program, &renderer.prepass_program];
        for shader in self.shaders.iter().chain(internal) {
            frame.upload(shader);
        }

        let default = self.default_shader;
        //objects drawn with the built-in lit shader; the deferred and prepass passes only handle these
        let lit_by_default = || self.objects.iter().filter(|o| o.visible && o.has_mesh() && o.shader == default);
        let bind_scene = || match &renderer.scene {
            Some(scene) => scene.bind(),
            None => unsafe {
                //only if the scene target couldn't be made: draw straight into the window
                glBindFramebuffer(GL_FRAMEBUFFER, 0);
                glViewport(0, 0, width, height);
            },
        };
        unsafe { glViewport(0, 0, width, height) };

        // ---- deferred: every default-shader object's surface into the G-buffer ----
        if settings.deferred {
            if let Some(gbuffer) = &renderer.gbuffer {
                gbuffer.clear(true); //a depth of 1 (the far plane) marks "nothing drawn here"
                let program = &renderer.gbuffer_program;
                unsafe { glEnable(GL_FRAMEBUFFER_SRGB) }; //so the sRGB albedo texture gets encoded on write
                for object in lit_by_default() {
                    self.apply_material(program, object);
                    object.draw(program, self.texture(object.texture));
                }
                unsafe { glDisable(GL_FRAMEBUFFER_SRGB) };
            }
            mark(&mut self.profiler, "gbuffer");
        }

        // ---- clear the scene target ----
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
                //shares the scene's depth texture, which was just cleared
                Some(prepass) => prepass.clear(false),
                None => unsafe { glColorMask(GL_FALSE, GL_FALSE, GL_FALSE, GL_FALSE) },
            }
            let program = &renderer.prepass_program;
            for object in lit_by_default() {
                object.draw(program, self.texture(object.texture));
            }
            unsafe { glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE) };
            mark(&mut self.profiler, "prepass");
        }

        if settings.ssao {
            renderer.run_ssao(&settings, view, projection);
            mark(&mut self.profiler, "ssao");
        }

        bind_scene();
        renderer.bind_lighting_textures(settings.ssao);

        if settings.deferred {
            renderer.run_deferred_lighting();
            mark(&mut self.profiler, "deferred lighting");
        }

        // ---- forward: everything not already lit from the G-buffer ----
        for object in self.objects.iter().filter(|o| o.visible && o.has_mesh()) {
            let shader = &self.shaders[object.shader.0];
            if object.shader == default {
                if settings.deferred {
                    continue;
                }
            } else {
                //your own shaders: lights don't light themselves
                shader.use_program();
                shader.set(c"light_count", if object.light { 0 } else { light_data.count() as i32 });
                shader.set(c"ambient_color", if object.light { Vec4::ONE } else { self.ambient_color });
            }
            //objects already in the depth buffer only need to match it; the rest test and write as usual
            let in_prepass = prepassed && object.shader == default;
            unsafe {
                glDepthFunc(if in_prepass { GL_LEQUAL } else { GL_LESS });
                glDepthMask(if in_prepass { GL_FALSE } else { GL_TRUE });
            }
            self.apply_material(shader, object);
            object.draw(shader, self.texture(object.texture));
        }
        unsafe {
            glDepthFunc(GL_LESS);
            glDepthMask(GL_TRUE);
        }
        mark(&mut self.profiler, "forward");

        if let (true, Some(environment)) = (settings.skybox, &renderer.environment) {
            environment.draw_skybox(view, projection, settings.skybox_blur, 1.0);
        }

        // ---- world-space text: depth tested, but doesn't hide what's behind it ----
        unsafe { glDepthMask(GL_FALSE) };
        self.draw_texts(false, view, projection);
        unsafe { glDepthMask(GL_TRUE) };
        mark(&mut self.profiler, "sky+text");

        // ---- bloom, tone mapping, gamma: HDR buffer -> window ----
        let bloom = renderer.run_bloom(&settings);
        mark(&mut self.profiler, "bloom");
        renderer.composite(&settings, width, height, bloom);
        mark(&mut self.profiler, "composite");

        // ---- screen text, on top of everything ----
        let screen = glam::camera::rh::proj::opengl::orthographic(-self.aspect, self.aspect, -1.0, 1.0, -1.0, 1.0);
        unsafe { glDisable(GL_DEPTH_TEST) };
        self.draw_texts(true, Mat4::IDENTITY, screen);
        unsafe { glEnable(GL_DEPTH_TEST) };
        mark(&mut self.profiler, "ui");

        if let Some(profiler) = &mut self.profiler {
            profiler.end_frame();
            profiler.report();
        }
    }

    fn texture(&self, id: TextureId) -> &Texture {
        &self.textures[id.0]
    }

    /// Sets the material uniforms and binds its maps to units 1-7 (white where a map isn't set).
    fn apply_material(&self, shader: &ShaderProgram, object: &Object) {
        shader.use_program();
        let material = &object.material;
        let shading = if object.light { Shading::Unlit } else { material.shading };
        shader.set(c"material.shading", shading as i32);
        shader.set(c"material.ambient", material.ambient.unwrap_or(object.color.truncate()));
        shader.set(c"material.specular", material.specular);
        shader.set(c"material.shininess", material.shininess.max(1.0));
        shader.set(c"material.emission_strength", material.emission_strength);
        shader.set(c"material.parallax_scale", material.parallax_scale);
        shader.set(c"material.metallic", material.metallic);
        shader.set(c"material.roughness", material.roughness);
        shader.set(c"material.ao", material.ao);

        let maps = [
            (c"material.has_specular_map", material.specular_map),
            (c"material.has_emission_map", material.emission_map),
            (c"material.has_normal_map", material.normal_map),
            (c"material.has_depth_map", material.depth_map),
            (c"material.has_metallic_map", material.metallic_map),
            (c"material.has_roughness_map", material.roughness_map),
            (c"material.has_ao_map", material.ao_map),
        ];
        for (unit, (has_map, map)) in (1..).zip(maps) {
            shader.set(has_map, map.is_some());
            self.texture(map.unwrap_or(self.white_texture())).bind_to(unit);
        }
    }

    /// Draws the visible screen texts (`screen`) or world texts, blended over what's there.
    fn draw_texts(&self, screen: bool, view: Mat4, projection: Mat4) {
        let shader = &self.text_shader;
        shader.use_program();
        shader.set(c"view", view);
        shader.set(c"projection", projection);
        unsafe {
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        }
        for text in self.texts.iter().filter(|text| text.visible && text.screen == screen) {
            shader.set(c"model", text.transform.to_mat4());
            shader.set(c"color", text.color);
            self.fonts[text.font.0].texture.bind_to(0);
            text.mesh.draw();
        }
        unsafe { glDisable(GL_BLEND) };
    }

    pub(super) fn write_screenshot(&self, path: &str) -> Result<(), String> {
        let (width, height) = self.drawable_size;
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        unsafe {
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glPixelStorei(GL_PACK_ALIGNMENT, 1);
            glReadPixels(0, 0, width, height, GL_RGBA, GL_UNSIGNED_BYTE, pixels.as_mut_ptr().cast());
        }
        //OpenGL's rows start at the bottom, PNG's at the top
        let flipped = crate::gl::flip_rows(&pixels, width as usize * 4);
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&flipped).map_err(|e| e.to_string())
    }
}
