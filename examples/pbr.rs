//LearnOpenGL "PBR": a grid of spheres going from smooth to rough (left to right) and from
//non-metal to metal (bottom to top), lit by four point lights and image based lighting.
//
//  cargo run --example pbr                              (made-up sky)
//  cargo run --example pbr -- path/to/environment.hdr   (any equirectangular .hdr, e.g. from polyhaven.com)
//  cargo run --example pbr -- --capture shot.png        (saves one frame and quits)
use glam::*;
use wrath_game_engine::*;

const ROWS: usize = 5;
const COLUMNS: usize = 7;
const SPACING: f32 = 1.25;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let capture = args.iter().position(|a| a == "--capture").and_then(|i| args.get(i + 1)).cloned();
    let hdr_path = args.iter().find(|a| a.ends_with(".hdr")).cloned();

    //PBR wants linear lighting, a tone mapper and gamma correction
    let mut engine = Engine::new("WRATH - PBR", 1000, 700, Vec4::ZERO)?;
    engine.render.hdr = true;
    engine.render.gamma_correction = true;
    engine.render.bloom = true;
    engine.render.bloom_strength = 0.2;
    engine.camera.position = Vec3::new(0.0, 0.0, 10.0);
    if capture.is_none() {
        engine.set_mouse_locked(true);
    }

    match &hdr_path {
        Some(path) => engine.load_environment_hdr(path)?,
        None => engine.set_environment_sky(Sky::default())?,
    }

    let white = engine.add_texture_png(include_bytes!("../textures/white.png"), "white.png", false)?;
    let mut spheres = Vec::new();
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let metallic = row as f32 / (ROWS - 1) as f32;
            let roughness = (column as f32 / (COLUMNS - 1) as f32).clamp(0.05, 1.0);
            let id = engine.add_object(Primitive::Sphere, white, Some(Vec4::new(0.5, 0.0, 0.0, 1.0)))?;
            let sphere = engine.object(id);
            sphere.material = Material::pbr(metallic, roughness);
            sphere.transform.position = Vec3::new(
                (column as f32 - (COLUMNS - 1) as f32 / 2.0) * SPACING,
                (row as f32 - (ROWS - 1) as f32 / 2.0) * SPACING,
                0.0,
            );
            spheres.push(id);
        }
    }

    //four lights in front of the grid; physically based lights are bright, tone mapping brings them down
    let mut lamps = Vec::new();
    for (x, y) in [(-5.0, 5.0), (5.0, 5.0), (-5.0, -5.0), (5.0, -5.0)] {
        let id = engine.add_object(Primitive::Sphere, white, Some(Vec4::new(30.0, 30.0, 30.0, 1.0)))?;
        let lamp = engine.object(id);
        lamp.transform.position = Vec3::new(x, y, 6.0);
        lamp.transform.scale = Vec3::splat(0.3);
        lamp.light = true;
        lamp.light_range = 25.0;
        lamps.push(id);
    }

    println!("Mouse + WASD to look around, Esc unlocks the mouse");
    println!("C cycles the albedo colour, L toggles the lights, I toggles image based lighting, K toggles the skybox");
    println!("T tone mapping, [ ] exposure, F12 screenshot");

    let colors = [
        Vec4::new(0.5, 0.0, 0.0, 1.0),
        Vec4::new(1.0, 0.78, 0.34, 1.0),
        Vec4::new(0.95, 0.95, 0.95, 1.0),
        Vec4::new(0.1, 0.3, 0.8, 1.0),
    ];
    let mut color_index = 0;
    let mut frame = 0;
    engine.run(|engine, dt| {
        frame += 1;
        match &capture {
            Some(path) if frame == 20 => engine.save_screenshot(path),
            Some(_) if frame > 20 => engine.quit(),
            Some(_) => {}
            None => camera_controls(engine, dt),
        }

        if engine.key_pressed(Key::C) {
            color_index = (color_index + 1) % colors.len();
            for &id in &spheres {
                engine.object(id).color = colors[color_index];
            }
        }
        if engine.key_pressed(Key::L) {
            for &id in &lamps {
                let lamp = engine.object(id);
                lamp.visible = !lamp.visible;
            }
        }
        if engine.key_pressed(Key::I) {
            let on = engine.render.environment_intensity > 0.0;
            engine.render.environment_intensity = if on { 0.0 } else { 1.0 };
            println!("image based lighting: {}", if on { "off" } else { "on" });
        }
        if engine.key_pressed(Key::K) {
            engine.render.skybox = !engine.render.skybox;
        }
        if engine.key_pressed(Key::T) {
            engine.render.tone_mapping = match engine.render.tone_mapping {
                ToneMapping::Reinhard => ToneMapping::Exposure,
                ToneMapping::Exposure => ToneMapping::Aces,
                ToneMapping::Aces => ToneMapping::Reinhard,
            };
            println!("tone mapping: {:?}", engine.render.tone_mapping);
        }
        if engine.key_held(Key::LEFT_BRACKET) {
            engine.render.exposure = (engine.render.exposure - dt).max(0.05);
        }
        if engine.key_held(Key::RIGHT_BRACKET) {
            engine.render.exposure += dt;
        }
        if engine.key_pressed(Key::F12) {
            engine.save_screenshot("screenshot.png");
        }
    });

    Ok(())
}

fn camera_controls(engine: &mut Engine, dt: f32) {
    if engine.key_pressed(Key::ESCAPE) {
        engine.set_mouse_locked(false);
    }
    if engine.mouse_clicked() && !engine.mouse_locked() {
        engine.set_mouse_locked(true);
    }

    if engine.mouse_locked() {
        let mouse = engine.mouse_delta();
        let camera = &mut engine.camera;
        camera.yaw += mouse.x * camera.sensitivity;
        camera.pitch -= mouse.y * camera.sensitivity;
        camera.pitch = camera.pitch.clamp(-89.0, 89.0);
        camera.update_front();
    }

    let front = engine.camera.front;
    let right = front.cross(engine.camera.up).normalize();
    let mut direction = Vec3::ZERO;
    if engine.key_held(Key::W) { direction += front; }
    if engine.key_held(Key::S) { direction -= front; }
    if engine.key_held(Key::D) { direction += right; }
    if engine.key_held(Key::A) { direction -= right; }

    let camera = &mut engine.camera;
    camera.position += direction.normalize_or_zero() * camera.speed * dt;
}
