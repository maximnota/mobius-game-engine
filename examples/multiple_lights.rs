//LearnOpenGL "Lighting maps", "Light casters" and "Multiple lights" in one scene:
//crates with a diffuse map, a specular map (only the steel frame shines) and an emission map,
//lit by a sun, four point lamps and a flashlight held by the camera.
use glam::*;
use wrath_game_engine::*;

const SIZE: u32 = 128;
const FRAME: u32 = 12;

fn main() -> Result<(), String> {
    let mut engine = Engine::new("WRATH - Multiple lights", 800, 600, Vec4::new(0.05, 0.05, 0.06, 1.0))?;
    engine.set_background_color(0.02, 0.02, 0.03);
    engine.set_mouse_locked(true);
    engine.camera.position = Vec3::new(0.0, 1.0, 7.0);

    let white = engine.add_texture_png(include_bytes!("../textures/white.png"), "white.png", false)?;
    let crate_diffuse = engine.add_texture_rgba(SIZE, SIZE, &crate_pixels(Map::Diffuse), false)?;
    let crate_specular = engine.add_texture_rgba(SIZE, SIZE, &crate_pixels(Map::Specular), false)?;
    let crate_emission = engine.add_texture_rgba(SIZE, SIZE, &crate_pixels(Map::Emission), false)?;

    let floor = engine.add_object(Primitive::Plane, white, Some(Vec4::new(0.35, 0.35, 0.4, 1.0)))?;
    engine.object(floor).transform.position = Vec3::new(0.0, -1.5, 0.0);
    engine.object(floor).transform.scale = Vec3::new(30.0, 1.0, 30.0);
    engine.object(floor).material.specular = Vec3::splat(0.2);

    let crate_positions = [
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(2.0, -0.5, -3.0),
        Vec3::new(-1.6, -1.0, -2.2),
        Vec3::new(-3.6, 0.0, -6.0),
        Vec3::new(2.6, 0.4, -6.5),
        Vec3::new(-1.4, 1.8, -5.0),
        Vec3::new(1.4, 1.6, -1.2),
        Vec3::new(4.0, -1.0, -1.0),
        Vec3::new(-4.0, -1.0, 0.5),
        Vec3::new(0.5, 0.8, -9.0),
    ];
    let mut crates = Vec::new();
    for (i, position) in crate_positions.into_iter().enumerate() {
        let id = engine.add_object(Primitive::Cube, crate_diffuse, None)?;
        let object = engine.object(id);
        object.transform.position = position;
        object.transform.rotation = Quat::from_axis_angle(Vec3::new(1.0, 0.3, 0.5).normalize(), (20.0 * i as f32).to_radians());
        object.material.specular = Vec3::ONE;
        object.material.shininess = 64.0;
        object.material.specular_map = Some(crate_specular);
        object.material.emission_map = Some(crate_emission);
        object.material.emission_strength = 0.0;
        crates.push(id);
    }

    //the sun: parallel light from above, no position, no falloff
    let sun = engine.add_light(LightKind::Directional { direction: Vec3::new(-0.2, -1.0, -0.3) }, Vec3::new(0.35, 0.32, 0.3))?;

    //point lamps: little glowing cubes with a range
    let lamp_setup = [
        (Vec3::new(0.7, 0.2, 2.0), Vec3::new(1.0, 0.6, 0.2)),
        (Vec3::new(2.3, -1.0, -4.0), Vec3::new(0.2, 1.0, 0.4)),
        (Vec3::new(-4.0, 2.0, -3.0), Vec3::new(0.3, 0.4, 1.0)),
        (Vec3::new(0.0, 0.0, -6.0), Vec3::new(1.0, 0.2, 0.6)),
    ];
    let mut lamps = Vec::new();
    for (position, color) in lamp_setup {
        let id = engine.add_object(Primitive::Cube, white, Some(color.extend(1.0)))?;
        let lamp = engine.object(id);
        lamp.transform.position = position;
        lamp.transform.scale = Vec3::splat(0.2);
        lamp.light = true;
        lamp.light_range = 7.0;
        lamps.push((id, position));
    }

    //the flashlight follows the camera every frame
    let flashlight = engine.add_light(
        LightKind::Spot { direction: Vec3::NEG_Z, inner_angle: 12.5, outer_angle: 17.5 },
        Vec3::splat(1.2),
    )?;
    engine.object(flashlight).light_range = 25.0;

    println!("Mouse + WASD to look around, Esc unlocks the mouse");
    println!("1 sun, 2 lamps, 3 flashlight, E glowing crates, P cycle the floor through material presets");

    let mut preset = None::<usize>;
    engine.run(|engine, dt| {
        camera_controls(engine, dt);
        let time = engine.time();

        if engine.key_pressed(Key::NUM_1) {
            let sun = engine.object(sun);
            sun.visible = !sun.visible;
        }
        if engine.key_pressed(Key::NUM_2) {
            for &(id, _) in &lamps {
                let lamp = engine.object(id);
                lamp.visible = !lamp.visible;
            }
        }
        if engine.key_pressed(Key::NUM_3) {
            let flashlight = engine.object(flashlight);
            flashlight.visible = !flashlight.visible;
        }
        if engine.key_pressed(Key::E) {
            for &id in &crates {
                let material = &mut engine.object(id).material;
                material.emission_strength = if material.emission_strength > 0.0 { 0.0 } else { 1.0 };
            }
        }
        if engine.key_pressed(Key::P) {
            let next = preset.map_or(0, |i| (i + 1) % MaterialPreset::ALL.len());
            preset = Some(next);
            engine.object(floor).set_material_preset(MaterialPreset::ALL[next]);
            println!("Floor: {:?}", MaterialPreset::ALL[next]);
        }

        //bob the lamps a little so the highlights move
        for (i, &(id, home)) in lamps.iter().enumerate() {
            let offset = Vec3::new((time + i as f32).sin(), (time * 1.3 + i as f32).cos() * 0.5, 0.0) * 0.6;
            engine.object(id).transform.position = home + offset;
        }

        //make the emission pulse when it's on
        for &id in &crates {
            let material = &mut engine.object(id).material;
            if material.emission_strength > 0.0 {
                material.emission_strength = 0.6 + 0.4 * (time * 3.0).sin().abs();
            }
        }

        let (camera_position, camera_front) = (engine.camera.position, engine.camera.front);
        let flashlight = engine.object(flashlight);
        flashlight.transform.position = camera_position;
        if let LightKind::Spot { direction, .. } = &mut flashlight.light_kind {
            *direction = camera_front;
        }
    });

    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Map {
    Diffuse,
    Specular,
    Emission,
}

//cheap repeatable noise so the wood has grain without needing an image file
fn hash(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn crate_pixels(map: Map) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let edge = x.min(y).min(SIZE - 1 - x).min(SIZE - 1 - y);
            let on_frame = edge < FRAME;
            let rivet = on_frame && {
                let (cx, cy) = ((x % 32) as i32 - 16, (y % 32) as i32 - 16);
                let (fx, fy) = (x.min(SIZE - 1 - x) as i32 - FRAME as i32 / 2, y.min(SIZE - 1 - y) as i32 - FRAME as i32 / 2);
                (cx * cx + fy * fy < 6 && fy.abs() < 3) || (cy * cy + fx * fx < 6 && fx.abs() < 3)
            };
            let plank = y / 26;
            let seam = y % 26 == 0;
            let grain = hash(x / 9, y + plank * 7) * 0.25 + hash(x, y) * 0.1;
            let scratch = hash(x / 3, y / 3) > 0.92;

            let rgb: [f32; 3] = match map {
                Map::Diffuse if on_frame => {
                    let steel = 0.45 + hash(x, y) * 0.08 + if rivet { 0.2 } else { 0.0 };
                    [steel, steel, steel * 1.05]
                }
                Map::Diffuse => {
                    let shade = if seam { 0.4 } else { 0.75 + grain - 0.15 };
                    [0.55 * shade, 0.34 * shade, 0.16 * shade]
                }
                //specular map: bright = shiny. steel shines, scratches shine less, wood barely at all.
                Map::Specular if on_frame => {
                    let s = if scratch { 0.35 } else if rivet { 1.0 } else { 0.8 };
                    [s, s, s]
                }
                Map::Specular => [0.03, 0.03, 0.03],
                //emission map: glowing lines in the gaps between planks and a rune in the middle
                Map::Emission => {
                    let (dx, dy) = (x as f32 - 64.0, y as f32 - 64.0);
                    let ring = ((dx * dx + dy * dy).sqrt() - 22.0).abs() < 1.6;
                    let cross = (dx.abs() < 1.5 || dy.abs() < 1.5) && dx.abs().max(dy.abs()) < 16.0;
                    if !on_frame && (seam || ring || cross) {
                        [0.1, 0.9, 1.0]
                    } else {
                        [0.0, 0.0, 0.0]
                    }
                }
            };
            pixels.extend(rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
            pixels.push(255);
        }
    }
    pixels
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
