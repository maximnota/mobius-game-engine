#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use mobius_game_engine::*;

use glam::*;

fn main() -> Result<(), String> {
    println!("Starting the MOBIUS engine");

    let mut engine = Engine::new("MOBIUS", 800, 600, Vec4::ONE)?;
    engine.set_mouse_locked(true);

    let brick = engine.load_texture("./textures/brick.png")?;

    let shapes: Vec<MeshSource> = vec![
        Primitive::Cube.into(),
        Primitive::Plane.into(),
        Primitive::Sphere.into(),
        Primitive::Pyramid.into(),
        Primitive::Circle.into(),
        Primitive::Triangle.into(),
        "./models/pyramid.obj".into(),
    ];


    let count = shapes.len() as f32;
    let mut showcase = Vec::new();

    for (i, shape) in shapes.into_iter().enumerate() {
        let id = engine.add_object(shape, brick, None)?;
        engine.object(id).transform.position = Vec3::new((i as f32 - (count - 1.0) / 2.0) * 1.2, -1.5, 0.0);
        showcase.push(id);
    }

    engine.run(|engine, dt| {
        engine.fly_camera(dt);

        let angle = engine.time() * 0.5;
        for &id in &showcase {
            engine.object(id).transform.rotation = Quat::from_rotation_y(angle);
        }
    });

    Ok(())
}
