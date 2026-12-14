//! Drawing one frame. The order of the passes:
//! shadows -> (deferred: G-buffer) -> (forward: depth prepass) -> SSAO -> lighting ->
//! skybox -> world text -> bloom + tone mapping into the window -> screen text -> overlay.
use glam::*;
use ogl33::*;

use crate::gl::{ShaderProgram, Texture};
use crate::render::environment::PREFILTER_MAX_LOD;
use crate::render::profiler::{mark, GpuProfiler};
use crate::render::uniforms::{FrameUniforms, LightData, MAX_LIGHTS};
use crate::scene::*;
use super::Engine;

/// The fewest pixels across something must cover to be drawn: solid things, and see-through
/// ones (decals, glass), whose blending costs more and which fade into what's behind anyway.
const MIN_PIXELS: f32 = 1.0;
const MIN_PIXELS_SEE_THROUGH: f32 = 2.5;

impl Engine {
    pub(super) fn draw(&mut self) {
        //the world is drawn only for the part of the window it shows in (the view between an
        //editor's panels), at the resolution scale, then scaled into place by the composite pass
        let (window_width, window_height) = self.drawable_size;
        let region = self.view_region();
        let highlights = self.take_highlights(region);
        let scale = (self.render.resolution_scale * self.dynamic_scale).clamp(0.25, 1.0);
        let width = ((region.2 as f32 * scale).round() as i32).max(1);
        let height = ((region.3 as f32 * scale).round() as i32).max(1);
        let any_decals = self.objects.iter().any(|o| o.decal && o.visible);
        if let Err(e) = self.renderer.prepare_targets(&self.render, width, height, (region.2, region.3), any_decals) {
            println!("{e}; turning off HDR, bloom, SSAO and deferred shading");
            let render = &mut self.render;
            (render.hdr, render.bloom, render.ssao, render.deferred, render.gamma_correction) = (false, false, false, false, false);
            let _ = self.renderer.prepare_targets(&self.render, width, height, (region.2, region.3), any_decals);
        }
        let settings = self.render.clone();
        //MOBIUS_GPU_TIMINGS=1 prints them too, without the setting
        static FROM_ENV: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let from_env = *FROM_ENV.get_or_init(|| std::env::var_os("MOBIUS_GPU_TIMINGS").is_some());
        if settings.gpu_timings || from_env {
            self.profiler.get_or_insert_with(GpuProfiler::new).begin_frame();
        } else {
            self.profiler = None;
        }
        let view = self.camera.view_matrix();
        let aspect = self.view_rect.map(|r| r.w / r.h.max(1.0)).unwrap_or(self.aspect);
        let unjittered = self.camera.projection_matrix(aspect);
        //temporal antialiasing: the picture moves by a different fraction of a pixel each frame
        //(a Halton 2,3 pattern of 8), so the frames together sample every part of each pixel
        let taa = settings.temporal_aa && self.renderer.has_taa();
        let jitter = if taa {
            let i = (self.taa_frame % 8 + 1) as u32;
            Vec2::new(halton(i, 2) - 0.5, halton(i, 3) - 0.5) * 2.0 / Vec2::new(width as f32, height as f32)
        } else {
            Vec2::ZERO
        };
        let projection = Mat4::from_translation(jitter.extend(0.0)) * unjittered;

        // ---- shadow maps (drawn from each light's point of view) ----
        let mut lights: Vec<&Object> = self.objects.iter()
            .filter(|object| object.visible && object.light && object.light_range > 0.0)
            .collect();
        //those that can't reach anything in view would only cost every pixel time
        let in_view = crate::Frustum::from_matrix(projection * view);
        lights.retain(|o| match o.light_kind {
            LightKind::Directional { .. } => true,
            _ => {
                let panel = o.light_panel.map_or(0.0, |(a, b)| a.length() + b.length());
                in_view.sees_sphere(o.transform.position, o.light_range + panel)
            }
        });
        if lights.len() > MAX_LIGHTS {
            //more than the shaders take: the sun, then the lights whose reach comes nearest the
            //camera (a stable sort, so equals keep their order and don't swap from frame to frame)
            let eye = self.camera.position;
            let reach = |o: &Object| match o.light_kind {
                LightKind::Directional { .. } => f32::MIN,
                _ => (o.transform.position.distance(eye) - o.light_range).max(0.0),
            };
            lights.sort_by(|a, b| reach(a).total_cmp(&reach(b)));
            lights.truncate(MAX_LIGHTS);
        }
        let shadows = self.renderer.shadows.render(&settings, &self.camera, aspect, &lights, &self.objects, &self.textures);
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
            irradiance: renderer.environment.as_ref().map(|e| &e.irradiance),
            sky_light: renderer.sky_light.as_ref(),
            prefilter_max_lod: PREFILTER_MAX_LOD,
            settings: &settings,
            lights: &light_data,
            shadows: &shadows,
        };
        let internal = [&renderer.gbuffer_program, &renderer.deferred_program, &renderer.prepass_program, &renderer.decal_program];
        for shader in self.shaders.iter().chain(internal) {
            frame.upload(shader);
        }
        let effects = self.effects.ready(self.camera.position);
        if !effects.is_empty() {
            frame.upload(&self.effect_renderer.program);
            self.effect_renderer.upload(&self.effects);
        }

        let default = self.default_shader;
        //decals go into the decal buffer (forward rendering), else they're drawn like any other
        let decal_buffer = self.renderer.decals.is_some();
        //what's worth drawing: visible, with a mesh, and at least partly in front of the camera
        let frustum = crate::Frustum::from_matrix(projection * view);
        //screen-size culling (Unity's LOD "culled", Unreal's minimum screen radius, Godot's
        //visibility ranges): something that would cover under a pixel or two is left out. How
        //many pixels across one unit of radius is at one unit of distance:
        let pixels_per_unit = match self.camera.orthographic {
            Some(size) => -(height as f32 * 2.0 / size.max(1e-3)), //negative: no distance in it
            None => height as f32 / (self.camera.fov.to_radians() * 0.5).tan().max(1e-4),
        };
        let camera_position = self.camera.position;
        let big_enough = |centre: Vec3, radius: f32, see_through: bool| {
            let at_least = if see_through { MIN_PIXELS_SEE_THROUGH } else { MIN_PIXELS };
            if pixels_per_unit < 0.0 {
                return radius * -pixels_per_unit >= at_least;
            }
            let distance = centre.distance(camera_position);
            distance <= radius || radius * pixels_per_unit >= at_least * distance
        };
        let mut on_screen: Vec<bool> = self.objects.iter()
            //fully see-through objects (alpha 0) draw nothing, so they're skipped
            .map(|o| o.visible && o.has_mesh() && o.color.w > 0.002 && {
                let (centre, radius) = o.bounding_sphere();
                frustum.sees_sphere(centre, radius) && (o.light || big_enough(centre, radius, o.see_through()))
            })
            .collect();
        //and what's hidden behind other things (as last frame's queries found)
        let occluding = settings.occlusion_culling && !settings.deferred && self.renderer.scene.is_some()
            && std::env::var_os("MOBIUS_NO_OCCLUSION").is_none();
        if occluding {
            if self.occlusion.is_none() {
                match crate::render::occlusion::Occlusion::new() {
                    Ok(o) => self.occlusion = Some(o),
                    Err(e) => {
                        println!("{e}; turning off occlusion culling");
                        self.render.occlusion_culling = false;
                    }
                }
            }
            if let Some(occlusion) = &mut self.occlusion {
                let objects = &self.objects;
                let spheres = objects.iter().enumerate().zip(&on_screen)
                    .filter(|((_, o), on)| **on && !o.light)
                    .map(|((i, o), _)| {
                        let (centre, radius) = o.bounding_sphere();
                        (i, centre, radius)
                    })
                    .collect::<Vec<_>>();
                occlusion.cull(spheres.into_iter(), &mut on_screen, self.camera.position, self.camera.front, projection * view);
            }
        } else {
            self.occlusion = None;
        }
        let drawn = || self.objects.iter().zip(&on_screen).filter(|(_, on)| **on).map(|(o, _)| o);
        //objects drawn with the built-in lit shader; the deferred and prepass passes only handle these
        let lit_by_default = || drawn().filter(|o| o.shader == default);
        //most of those are drawn instanced, together with every other copy of the same mesh,
        //texture and material; lights (drawn unlit) go one at a time
        let mut instancer = renderer.instancer.borrow_mut();
        let batches = instancer.build(
            &self.objects,
            self.objects.iter().enumerate().zip(&on_screen)
                .filter(|((_, o), on)| **on && o.shader == default && !o.light && !o.see_through() && !(o.decal && decal_buffer))
                .map(|((i, _), _)| i),
            true,
        );
        let lights_by_default = || lit_by_default().filter(|o| o.light);
        let bind_scene = || match &renderer.scene {
            Some(scene) => scene.bind(),
            None => unsafe {
                //only if the scene target couldn't be made: draw straight into the window
                glBindFramebuffer(GL_FRAMEBUFFER, 0);
                glViewport(region.0, region.1, region.2, region.3);
            },
        };
        unsafe { glViewport(0, 0, width, height) };

        // ---- deferred: every default-shader object's surface into the G-buffer ----
        if settings.deferred {
            if let Some(gbuffer) = &renderer.gbuffer {
                gbuffer.clear(true); //a depth of 1 (the far plane) marks "nothing drawn here"
                let program = &renderer.gbuffer_program;
                //so the sRGB albedo texture gets encoded on write (WebGL2 always does that)
                #[cfg(not(target_os = "emscripten"))]
                unsafe { glEnable(GL_FRAMEBUFFER_SRGB) };
                for batch in &batches {
                    let object = &self.objects[batch.object];
                    self.apply_material(program, object);
                    nudged(object, || instancer.draw(&self.objects, batch, program, self.texture(object.texture)));
                }
                for object in lights_by_default() {
                    self.apply_material(program, object);
                    object.draw(program, self.texture(object.texture));
                }
                #[cfg(not(target_os = "emscripten"))]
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
        //decals need the prepass's depth to lie on
        let prepassed = !settings.deferred && (settings.depth_prepass || settings.ssao || decal_buffer);
        if prepassed {
            match &renderer.prepass {
                //shares the scene's depth texture, which was just cleared
                Some(prepass) => prepass.clear(false),
                None => unsafe { glColorMask(GL_FALSE, GL_FALSE, GL_FALSE, GL_FALSE) },
            }
            let program = &renderer.prepass_program;
            program.use_program();
            for batch in &batches {
                let object = &self.objects[batch.object];
                nudged(object, || instancer.draw(&self.objects, batch, program, self.texture(object.texture)));
            }
            for object in lights_by_default() {
                object.draw(program, self.texture(object.texture));
            }
            unsafe { glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE) };
            mark(&mut self.profiler, "prepass");
        }

        if settings.ssao {
            renderer.run_ssao(&settings, view, projection);
            mark(&mut self.profiler, "ssao");
        }

        // ---- decals: their colour into the decal buffer, for the lit pass to mix in ----
        if let (true, Some(target)) = (decal_buffer, &renderer.decals) {
            let decals: Vec<usize> = self.objects.iter().enumerate().zip(&on_screen)
                .filter(|((_, o), on)| **on && o.decal && o.shader == default)
                .map(|((i, _), _)| i)
                .collect();
            target.bind();
            unsafe {
                let zero = [0.0f32; 4];
                glClearBufferfv(GL_COLOR, 0, zero.as_ptr());
            }
            if !decals.is_empty() {
                let mut decal_instancer = renderer.decal_instancer.borrow_mut();
                let batches = decal_instancer.build(&self.objects, decals.into_iter(), true);
                let program = &renderer.decal_program;
                program.use_program();
                unsafe {
                    glEnable(GL_BLEND);
                    //premultiplied "over": colour adds in, coverage builds up
                    glBlendFuncSeparate(GL_ONE, GL_ONE_MINUS_SRC_ALPHA, GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
                    glDepthMask(GL_FALSE);
                    glDepthFunc(GL_LEQUAL);
                }
                for batch in &batches {
                    let object = &self.objects[batch.object];
                    self.apply_material(program, object);
                    //pulled a little towards the camera, so a decal on a surface always wins
                    pulled(object, -10.0, || decal_instancer.draw(&self.objects, batch, program, self.texture(object.texture)));
                }
                unsafe {
                    glDisable(GL_BLEND);
                    glDepthFunc(GL_LESS);
                    glDepthMask(GL_TRUE);
                }
            }
            mark(&mut self.profiler, "decals");
        }

        bind_scene();
        renderer.bind_lighting_textures(settings.ssao);

        if settings.deferred {
            renderer.run_deferred_lighting();
            mark(&mut self.profiler, "deferred lighting");
        }

        // ---- forward: everything not already lit from the G-buffer ----
        if !settings.deferred {
            let shader = &self.shaders[default.0];
            unsafe {
                glDepthFunc(if prepassed { GL_LEQUAL } else { GL_LESS });
                glDepthMask(if prepassed { GL_FALSE } else { GL_TRUE });
            }
            shader.use_program();
            shader.set(c"has_decals", decal_buffer);
            for batch in &batches {
                let object = &self.objects[batch.object];
                self.apply_material(shader, object);
                nudged(object, || instancer.draw(&self.objects, batch, shader, self.texture(object.texture)));
            }
            shader.use_program();
            shader.set(c"has_decals", false);
        }
        for object in drawn() {
            let shader = &self.shaders[object.shader.0];
            if object.shader == default {
                if settings.deferred || !object.light {
                    continue; //lit from the G-buffer, or drawn instanced above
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

        //the depth buffer now holds every solid thing: ask which cells were hidden behind them
        if occluding {
            if let Some(occlusion) = &mut self.occlusion {
                occlusion.ask(projection * view, self.camera.position);
                if from_env && occlusion.frame() % 120 == 0 {
                    println!("occlusion: {} objects hidden", occlusion.culled);
                }
                mark(&mut self.profiler, "occlusion");
            }
        }

        if let (true, Some(environment)) = (settings.skybox, &renderer.environment) {
            environment.draw_skybox(&frame, self.start_time.elapsed().as_secs_f32());
        }

        // ---- see-through objects, blended over everything solid, farthest first ----
        let mut see_through: Vec<(usize, f32)> = self.objects.iter().enumerate().zip(&on_screen)
            .filter(|((_, o), on)| **on && o.shader == default && !o.light && o.see_through() && !(o.decal && decal_buffer))
            .map(|((i, o), _)| (i, o.transform.position.distance_squared(self.camera.position)))
            .collect();
        if !see_through.is_empty() || !effects.is_empty() {
            see_through.sort_by(|a, b| b.1.total_cmp(&a.1));
            //the solid passes are done with the instance buffer, so it can be refilled
            //distance bands, finer near the camera (an eighth of a doubling each): order between
            //bands is kept, objects inside one are drawn together
            let batches = instancer.build_sorted(&self.objects, &see_through, |d2| (d2.max(1e-4).log2() * 4.0).floor() as i32);
            let shader = &self.shaders[default.0];
            shader.use_program();
            shader.set(c"blended", true);
            shader.set(c"has_ssao", false); //SSAO is about the solid surface behind
            unsafe {
                glEnable(GL_BLEND);
                glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
                glDepthMask(GL_FALSE);
                glDepthFunc(GL_LEQUAL);
            }
            //particles, beams and trails go between them, by how far they are
            let mut effects = effects.iter().peekable();
            let draw_effect = |draw: &crate::render::effects::EffectDraw| self.effect_renderer.draw(draw, self.texture(draw.texture));
            for batch in &batches {
                let object = &self.objects[batch.object];
                let distance = object.transform.position.distance_squared(self.camera.position);
                while let Some(effect) = effects.next_if(|e| e.distance > distance) {
                    draw_effect(effect);
                }
                self.apply_material(shader, object);
                unsafe { if object.material.one_sided { glEnable(GL_CULL_FACE) } else { glDisable(GL_CULL_FACE) } };
                //pulled a little towards the camera, so a texture lying on a surface always wins
                pulled(object, -4.0, || instancer.draw(&self.objects, batch, shader, self.texture(object.texture)));
            }
            effects.for_each(draw_effect);
            shader.use_program();
            unsafe {
                glDisable(GL_CULL_FACE);
                glDepthFunc(GL_LESS);
                glDepthMask(GL_TRUE);
                glDisable(GL_BLEND);
            }
            shader.set(c"blended", false);
            shader.set(c"has_ssao", settings.ssao);
            mark(&mut self.profiler, "see-through");
        }

        if self.grid.visible {
            self.grid_renderer.draw(&self.grid, view, projection, self.camera.position);
        }

        // ---- world-space text: depth tested, but doesn't hide what's behind it ----
        unsafe { glDepthMask(GL_FALSE) };
        self.draw_texts(false, view, projection);
        unsafe { glDepthMask(GL_TRUE) };
        mark(&mut self.profiler, "sky+text");

        // ---- bloom, tone mapping, gamma: HDR buffer -> window ----
        let bloom = renderer.run_bloom(&settings);
        mark(&mut self.profiler, "bloom");
        if renderer.scene.is_some() && region != (0, 0, window_width, window_height) {
            //around the view (behind the panels) the window would otherwise keep old frames
            unsafe {
                glBindFramebuffer(GL_FRAMEBUFFER, 0);
                glViewport(0, 0, window_width, window_height);
                glClearColor(0.0, 0.0, 0.0, 1.0);
                glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
            }
        }
        let view_projection = unjittered * view;
        let resolved = if taa {
            //where each pixel was last frame: back out of this frame's clip space, into last frame's
            let reproject = self.taa_previous.unwrap_or(view_projection) * view_projection.inverse();
            if self.taa_previous.is_none() {
                renderer.reset_taa();
            }
            let resolved = renderer.run_taa(self.taa_frame, reproject, jitter * 0.5);
            mark(&mut self.profiler, "taa");
            resolved
        } else {
            None
        };
        self.taa_previous = taa.then_some(view_projection);
        self.taa_frame += 1;
        let camera = Some((view_projection, self.camera.near, self.camera.far));
        renderer.composite(&settings, region, bloom, Vec4::new(0.0, 0.0, 1.0, 1.0), camera, resolved);
        //the rest is drawn over the whole window
        unsafe { glViewport(0, 0, window_width, window_height) };
        mark(&mut self.profiler, "composite");

        self.draw_highlights(&highlights, view_projection, region);

        // ---- screen text, on top of everything ----
        let screen = glam::camera::rh::proj::opengl::orthographic(-self.aspect, self.aspect, -1.0, 1.0, -1.0, 1.0);
        unsafe { glDisable(GL_DEPTH_TEST) };
        self.draw_texts(true, Mat4::IDENTITY, screen);
        unsafe { glEnable(GL_DEPTH_TEST) };
        let window_size = self.window_size();
        let scene_depth = renderer.scene.as_ref().and_then(|s| s.depth.as_ref()).map(|d| (d, region, self.camera.near, self.camera.far));
        self.overlay.draw(window_size, (window_width, window_height), &self.fonts, &self.textures, &self.textures[0], scene_depth);
        mark(&mut self.profiler, "ui");

        if let Some(profiler) = &mut self.profiler {
            profiler.end_frame();
            profiler.report();
        }
    }

    /// Where the world shows in the window, in pixels: x, y (from the bottom), width, height.
    fn view_region(&self) -> (i32, i32, i32, i32) {
        let (width, height) = self.drawable_size;
        let Some(r) = self.view_rect else { return (0, 0, width, height) };
        let ratio = width as f32 / self.window_size().x.max(1.0);
        let left = ((r.x * ratio).round() as i32).clamp(0, width - 1);
        let right = (((r.x + r.w) * ratio).round() as i32).clamp(left + 1, width);
        let top = ((r.y * ratio).round() as i32).clamp(0, height - 1);
        let bottom = (((r.y + r.h) * ratio).round() as i32).clamp(top + 1, height);
        (left, height - bottom, right - left, bottom - top)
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
        //instanced copies each have their own colour, so the shader picks it per copy
        shader.set(c"material.ambient_from_color", material.ambient.is_none());
        shader.set(c"material.specular", material.specular);
        shader.set(c"material.shininess", material.shininess.max(1.0));
        shader.set(c"material.emission_strength", material.emission_strength);
        shader.set(c"material.parallax_scale", material.parallax_scale);
        shader.set(c"material.metallic", material.metallic);
        shader.set(c"material.roughness", material.roughness);
        shader.set(c"material.ao", material.ao);
        shader.set(c"uv_tile", material.uv_tile);
        shader.set(c"foliage", material.foliage);
        shader.set(c"terrain", material.terrain.is_some());
        if let Some(terrain) = &material.terrain {
            shader.set(c"terrain_tiles", terrain.tiles.max(Vec4::splat(0.01)));
            shader.set(c"terrain_roughness", terrain.roughness);
            shader.set(c"terrain_cells", Vec4::from(terrain.cells.map(|c| c as f32)));
            shader.set(c"terrain_side_cells", Vec4::from(terrain.side_cells.map(|c| c as f32)));
            shader.set(c"terrain_side_tiles", terrain.side_tiles.max(Vec4::splat(0.01)));
            shader.set(c"terrain_grid", terrain.grid.max(1) as f32);
        }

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

/// Draws a solid object; a sheet (a road's painted lines, a poster) goes a hair nearer the camera,
/// so it wins over what it lies on even where the depth buffer can't tell the two apart. Every
/// solid pass does the same, so their depths still match. (Decals and see-through things, drawn
/// after, are pulled further still.)
fn nudged(object: &Object, draw: impl FnOnce()) {
    pulled(object, if object.mesh().is_sheet() { -5.0 } else { 0.0 }, draw);
}

/// Draws an object that far nearer the camera, plus a step for each of its `depth_order`: in the
/// smallest steps the depth buffer has. (None of it in proportion to the surface's slope: seen
/// at a glancing angle that's more than what's really between two surfaces, and a window's glass
/// would come and go in front of its bars.)
fn pulled(object: &Object, units: f32, draw: impl FnOnce()) {
    let order = object.material.depth_order as f32;
    let units = units - order * 3.0;
    if units == 0.0 {
        return draw();
    }
    unsafe {
        glEnable(GL_POLYGON_OFFSET_FILL);
        glPolygonOffset(0.0, units);
    }
    draw();
    unsafe { glDisable(GL_POLYGON_OFFSET_FILL) };
}

/// The `index`th number of the Halton sequence in `base`: spread evenly over 0..1 however many
/// are taken (for jitter patterns).
fn halton(mut index: u32, base: u32) -> f32 {
    let (mut result, mut fraction) = (0.0, 1.0);
    while index > 0 {
        fraction /= base as f32;
        result += fraction * (index % base) as f32;
        index /= base;
    }
    result
}
