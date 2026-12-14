use glam::*;
use mobius_game_engine::*;

const CRAWL: &str = "EPISODE I
THE FIRST TRIANGLE

Deep inside a project folder,
a lone programmer stares into
an empty black window.

For weeks the GPU has refused
to draw anything at all. Shaders
fail to compile, uniforms vanish
without a trace, and the depth
buffer keeps its secrets.

Armed with nothing but a borrow
checker and a stack of tutorials,
our hero sets out to build an
engine worthy of the name....";

const CRAWL_SPEED: f32 = 0.35;
const CRAWL_TILT: f32 = 1.1;
const STAR_COUNT: usize = 300;

fn main() -> Result<(), String> {
    let mut engine = Engine::new("MOBIUS - Crawl", 1024, 576, Vec4::ONE)?;
    engine.show_fps = false;
    engine.set_background_color(0.0, 0.0, 0.0);
    engine.camera.position = Vec3::new(0.0, 0.0, 6.0);

    let font = engine.load_font("/System/Library/Fonts/Supplemental/Arial Bold.ttf", 64.0)?;
    let white = engine.white_texture();

    for _ in 0..STAR_COUNT {
        let star = engine.add_object(Primitive::Quad, white, Some(Vec4::splat(0.4 + 0.6 * fastrand::f32())))?;
        let object = engine.object(star);
        object.transform.position = Vec3::new(fastrand::f32() * 60.0 - 30.0, fastrand::f32() * 34.0 - 17.0, -20.0);
        object.transform.scale = Vec3::splat(0.04 + 0.05 * fastrand::f32());
    }

    let crawl = engine.add_text(CRAWL, font)?;
    let crawl_up = Quat::from_rotation_x(-CRAWL_TILT) * Vec3::Y;
    let crawl_start = Vec3::new(0.0, -5.0, 0.0);
    {
        let text = engine.text(crawl);
        text.color = Vec4::new(1.0, 0.82, 0.2, 1.0);
        text.transform.rotation = Quat::from_rotation_x(-CRAWL_TILT);
        text.transform.scale = Vec3::splat(0.6);
        text.transform.position = crawl_start;
    }

    println!("Esc quits");

    let mut travelled = 0.0;
    engine.run(move |engine, dt| {
        if engine.key_pressed(Key::ESCAPE) {
            engine.quit();
        }

        travelled += dt * CRAWL_SPEED;
        let text = engine.text(crawl);
        text.transform.position = crawl_start + crawl_up * travelled;
        let fade = (1.0 - (travelled - 9.0) / 4.0).clamp(0.0, 1.0);
        text.color.w = fade;
    });

    Ok(())
}
