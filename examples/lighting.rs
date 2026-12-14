use glam::*;
use mobius_game_engine::*;

const CORAL: Vec4 = Vec4::new(1.0, 0.5, 0.31, 1.0);

fn main() -> Result<(), String> {
    let mut engine = Engine::new("MOBIUS - Lighting", 800, 600, Vec4::new(0.1, 0.1, 0.1, 1.0))?;
    engine.set_background_color(0.1, 0.1, 0.1);
    engine.set_mouse_locked(true);
    engine.camera.position = Vec3::new(0.5, 0.5, 5.0);

    let white = engine.white_texture();

    engine.add_object(Primitive::Cube, white, Some(CORAL))?;

    let lamp = engine.add_object(Primitive::Cube, white, None)?;
    let lamp_object = engine.object(lamp);
    lamp_object.transform.position = Vec3::new(1.2, 1.0, 2.0);
    lamp_object.transform.scale = Vec3::splat(0.2);
    lamp_object.light = true;

    println!("Mouse + WASD to look around, 1-5 to change the light colour, Esc unlocks the mouse");

    engine.run(|engine, dt| {
        engine.fly_camera(dt);

        let colors = [
            (Key::NUM_1, Vec4::new(1.0, 1.0, 1.0, 1.0)),
            (Key::NUM_2, Vec4::new(1.0, 0.0, 0.0, 1.0)),
            (Key::NUM_3, Vec4::new(0.0, 1.0, 0.0, 1.0)),
            (Key::NUM_4, Vec4::new(0.0, 0.0, 1.0, 1.0)),
            (Key::NUM_5, Vec4::new(1.0, 0.8, 0.5, 1.0)),
        ];
        for (key, color) in colors {
            if engine.key_pressed(key) {
                engine.object(lamp).color = color;
            }
        }
    });

    Ok(())
}
