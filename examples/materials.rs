//LearnOpenGL "Materials": every preset from the classic material table on its own sphere,
//lit by one lamp that circles the grid.
use glam::*;
use wrath_game_engine::*;

fn main() -> Result<(), String> {
    //the preset table expects a white ambient light; each preset's own ambient value keeps it dim
    let mut engine = Engine::new("WRATH - Materials", 800, 600, Vec4::ONE)?;
    engine.set_background_color(0.05, 0.05, 0.07);
    engine.set_mouse_locked(true);
    engine.camera.position = Vec3::new(0.0, 0.0, 9.0);

    let white = engine.add_texture_png(include_bytes!("../textures/white.png"), "white.png", false)?;

    const COLUMNS: usize = 6;
    let rows = MaterialPreset::ALL.len().div_ceil(COLUMNS);
    let mut shapes = Vec::new();
    for (i, preset) in MaterialPreset::ALL.into_iter().enumerate() {
        let (column, row) = (i % COLUMNS, i / COLUMNS);
        let id = engine.add_object(Primitive::Sphere, white, None)?;
        let object = engine.object(id);
        object.set_material_preset(preset);
        object.transform.position = Vec3::new(
            (column as f32 - (COLUMNS - 1) as f32 / 2.0) * 1.3,
            ((rows - 1) as f32 / 2.0 - row as f32) * 1.3,
            0.0,
        );
        shapes.push(id);
    }

    let lamp = engine.add_object(Primitive::Cube, white, None)?;
    engine.object(lamp).transform.scale = Vec3::splat(0.15);
    engine.object(lamp).light = true;

    println!("Mouse + WASD to look around, C toggles a colour-changing light, Esc unlocks the mouse");

    let mut changing_color = false;
    engine.run(|engine, dt| {
        camera_controls(engine, dt);
        let time = engine.time();

        if engine.key_pressed(Key::C) {
            changing_color = !changing_color;
        }

        let lamp_object = engine.object(lamp);
        lamp_object.transform.position = Vec3::new((time * 0.6).sin() * 4.5, (time * 0.9).sin() * 2.0, 2.5 + (time * 0.6).cos() * 1.5);
        lamp_object.color = if changing_color {
            //same trick as the tutorial: drift the light colour through three sine waves
            Vec3::new((time * 2.0).sin(), (time * 0.7).sin(), (time * 1.3).sin()).abs().extend(1.0)
        } else {
            Vec4::ONE
        };

        for &id in &shapes {
            engine.object(id).transform.rotation = Quat::from_rotation_y(time * 0.4);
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
