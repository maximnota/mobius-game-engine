use glam::*;
use mobius_game_engine::*;

const PIXELS_PER_UNIT: f32 = 12.0;
const FIELD_HALF_WIDTH: f32 = 5.0;
const FIELD_HALF_HEIGHT: f32 = 3.5;
const PADDLE_X: f32 = 4.5;
const PADDLE_SIZE: Vec2 = Vec2::new(3.0 / PIXELS_PER_UNIT, 18.0 / PIXELS_PER_UNIT);
const PADDLE_SPEED: f32 = 6.0;
const BALL_SIZE: f32 = 4.0 / PIXELS_PER_UNIT;
const BALL_START_SPEED: f32 = 5.0;
const BALL_SPEEDUP: f32 = 1.05;
const MAX_BOUNCE_ANGLE: f32 = 60.0;
const AI_SPEED: f32 = 4.5;
const AI_REACTION_X: f32 = -1.0;
const AI_DEAD_ZONE: f32 = 0.15;
const SERVE_DELAY: f32 = 0.9;
const SPARK_COUNT: usize = 32;
const SPARK_LIFE: f32 = 0.45;
const HIT_SQUASH_TIME: f32 = 0.12;
const SHAKE_TIME: f32 = 0.25;
const SHAKE_PIXELS: f32 = 3.0;

macro_rules! pixel_art {
    ($engine:expr, $name:literal) => {
        $engine.add_texture_png(include_bytes!(concat!("../textures/pong/", $name, ".png")), $name, true)
    };
}

fn random_range(min: f32, max: f32) -> f32 {
    min + (max - min) * fastrand::f32()
}

fn snap(value: f32) -> f32 {
    (value * PIXELS_PER_UNIT).round() / PIXELS_PER_UNIT
}

fn snap2(position: Vec2, z: f32) -> Vec3 {
    Vec3::new(snap(position.x), snap(position.y), z)
}

fn sprite(engine: &mut Engine, texture: TextureId, width_px: f32, height_px: f32, z: f32) -> Result<ObjectId, String> {
    let id = engine.add_object(Primitive::Quad, texture, None)?;
    let object = engine.object(id);
    object.transform.scale = Vec3::new(width_px / PIXELS_PER_UNIT, height_px / PIXELS_PER_UNIT, 1.0);
    object.transform.position.z = z;
    Ok(id)
}

fn main() -> Result<(), String> {
    let mut engine = Engine::new("PONG", 768, 576, Vec4::ONE)?;
    engine.show_fps = false;
    engine.set_background_color(0.05, 0.035, 0.1);
    engine.camera.position = Vec3::new(0.0, 0.0, 10.0);
    engine.camera.orthographic = Some(96.0 / PIXELS_PER_UNIT);
    engine.camera.orthographic_min_width = Some(128.0 / PIXELS_PER_UNIT);

    let background_texture = pixel_art!(engine, "background")?;
    let player_texture = pixel_art!(engine, "paddle_player")?;
    let ai_texture = pixel_art!(engine, "paddle_ai")?;
    let ball_texture = pixel_art!(engine, "ball")?;
    let spark_white = pixel_art!(engine, "spark_white")?;
    let spark_cyan = pixel_art!(engine, "spark_cyan")?;
    let spark_pink = pixel_art!(engine, "spark_pink")?;
    let digits = [
        pixel_art!(engine, "digit_0")?, pixel_art!(engine, "digit_1")?, pixel_art!(engine, "digit_2")?,
        pixel_art!(engine, "digit_3")?, pixel_art!(engine, "digit_4")?, pixel_art!(engine, "digit_5")?,
        pixel_art!(engine, "digit_6")?, pixel_art!(engine, "digit_7")?, pixel_art!(engine, "digit_8")?,
        pixel_art!(engine, "digit_9")?,
    ];

    let paddle_sound = engine.add_sound(include_bytes!("../sounds/paddle.wav"), "paddle.wav")?;
    let wall_sound = engine.add_sound(include_bytes!("../sounds/wall.wav"), "wall.wav")?;
    let score_sound = engine.add_sound(include_bytes!("../sounds/score.wav"), "score.wav")?;

    sprite(&mut engine, background_texture, 192.0, 144.0, -5.0)?;

    let score_digits = [
        [sprite(&mut engine, digits[0], 8.0, 12.0, -1.0)?, sprite(&mut engine, digits[0], 8.0, 12.0, -1.0)?],
        [sprite(&mut engine, digits[0], 8.0, 12.0, -1.0)?, sprite(&mut engine, digits[0], 8.0, 12.0, -1.0)?],
    ];
    let score_x = [-22.0, 14.0];

    let left = sprite(&mut engine, player_texture, 3.0, 18.0, 0.0)?;
    let right = sprite(&mut engine, ai_texture, 3.0, 18.0, 0.0)?;
    let ball = sprite(&mut engine, ball_texture, 4.0, 4.0, 0.1)?;

    let mut particles = Particles::new(&mut engine, SPARK_COUNT, spark_white)?;
    particles.lifetime = SPARK_LIFE;
    particles.size = 2.0 / PIXELS_PER_UNIT;
    particles.pixel_size = Some(1.0 / PIXELS_PER_UNIT);

    println!("PONG: you are the cyan paddle. W/S or Up/Down to move, Esc quits");

    let ball_radius = BALL_SIZE / 2.0;
    let paddle_limit = FIELD_HALF_HEIGHT - PADDLE_SIZE.y / 2.0;
    let mut ball_pos = Vec2::ZERO;
    let mut ball_vel = Vec2::new(1.0, 0.5).normalize() * BALL_START_SPEED;
    let mut paddle_y = [0.0f32, 0.0];
    let mut squash = [0.0f32, 0.0];
    let mut scores = [0u32, 0];
    let mut score_pop = [0.0f32, 0.0];
    let mut serve_timer = SERVE_DELAY;
    let mut shake = 0.0f32;
    let mut ai_aim = 0.0;

    engine.run(move |engine, dt| {
        if engine.key_pressed(Key::ESCAPE) {
            engine.quit();
        }

        let mut direction = 0.0;
        if engine.key_held(Key::W) || engine.key_held(Key::UP) { direction += 1.0; }
        if engine.key_held(Key::S) || engine.key_held(Key::DOWN) { direction -= 1.0; }
        paddle_y[0] = (paddle_y[0] + direction * PADDLE_SPEED * dt).clamp(-paddle_limit, paddle_limit);

        let target = if ball_vel.x > 0.0 && ball_pos.x > AI_REACTION_X && serve_timer <= 0.0 {
            ball_pos.y + ai_aim
        } else {
            0.0
        };
        let gap = target - paddle_y[1];
        if gap.abs() > AI_DEAD_ZONE {
            paddle_y[1] += gap.signum() * (AI_SPEED * dt).min(gap.abs());
        }
        paddle_y[1] = paddle_y[1].clamp(-paddle_limit, paddle_limit);

        if serve_timer > 0.0 {
            serve_timer -= dt;
        } else {
            ball_pos += ball_vel * dt;

            let wall_limit = FIELD_HALF_HEIGHT - ball_radius;
            if ball_pos.y.abs() > wall_limit {
                ball_pos.y = ball_pos.y.clamp(-wall_limit, wall_limit);
                ball_vel.y = -ball_vel.y;
                engine.play_sound(wall_sound);
                let edge = Vec2::new(ball_pos.x, ball_pos.y.signum() * FIELD_HALF_HEIGHT);
                particles.burst(engine, edge, 4, spark_white, Vec2::new(0.0, -ball_pos.y.signum()));
            }

            for (index, (x, side)) in [(-PADDLE_X, -1.0f32), (PADDLE_X, 1.0)].into_iter().enumerate() {
                let reach_x = PADDLE_SIZE.x / 2.0 + ball_radius;
                let reach_y = PADDLE_SIZE.y / 2.0 + ball_radius;
                if ball_vel.x * side > 0.0
                    && (ball_pos.x - x).abs() < reach_x
                    && (ball_pos.y - paddle_y[index]).abs() < reach_y
                {
                    let offset = ((ball_pos.y - paddle_y[index]) / reach_y).clamp(-1.0, 1.0);
                    let angle = (offset * MAX_BOUNCE_ANGLE).to_radians();
                    let speed = ball_vel.length() * BALL_SPEEDUP;
                    ball_vel = Vec2::new(-side * angle.cos(), angle.sin()) * speed;
                    ball_pos.x = x - side * reach_x;
                    squash[index] = HIT_SQUASH_TIME;
                    engine.play_sound(paddle_sound);
                    let color = if side < 0.0 { spark_cyan } else { spark_pink };
                    particles.burst(engine, Vec2::new(x - side * PADDLE_SIZE.x / 2.0, ball_pos.y), 8, color, Vec2::new(-side, 0.0));
                    if side < 0.0 {
                        ai_aim = random_range(-1.0, 1.0) * PADDLE_SIZE.y * 0.4;
                    }
                }
            }

            if ball_pos.x.abs() > FIELD_HALF_WIDTH + 0.5 {
                let scorer = if ball_pos.x > 0.0 { 0 } else { 1 };
                scores[scorer] = (scores[scorer] + 1).min(99);
                score_pop[scorer] = 0.3;
                shake = SHAKE_TIME;
                engine.play_sound(score_sound);
                let color = if scorer == 0 { spark_cyan } else { spark_pink };
                let exit = Vec2::new(ball_pos.x.signum() * FIELD_HALF_WIDTH, ball_pos.y);
                particles.burst(engine, exit, 16, color, Vec2::new(-ball_pos.x.signum(), 0.0));

                let serve_toward = if scorer == 0 { 1.0 } else { -1.0 };
                ball_pos = Vec2::ZERO;
                ball_vel = Vec2::new(serve_toward, random_range(-0.6, 0.6)).normalize() * BALL_START_SPEED;
                serve_timer = SERVE_DELAY;
            }
        }

        for (index, &id) in [left, right].iter().enumerate() {
            squash[index] = (squash[index] - dt).max(0.0);
            let t = squash[index] / HIT_SQUASH_TIME;
            let x = if index == 0 { -PADDLE_X } else { PADDLE_X };
            let object = engine.object(id);
            object.transform.position = snap2(Vec2::new(x, paddle_y[index]), 0.0);
            object.transform.scale.x = (3.0 + 2.0 * t).round() / PIXELS_PER_UNIT;
            object.transform.scale.y = (18.0 - 2.0 * t).round() / PIXELS_PER_UNIT;
        }

        let blinking = serve_timer > 0.0 && (serve_timer * 8.0) as i32 % 2 == 1;
        let ball_object = engine.object(ball);
        ball_object.transform.position = snap2(ball_pos, 0.1);
        ball_object.visible = !blinking;

        particles.update(engine, dt);

        for side in 0..2 {
            score_pop[side] = (score_pop[side] - dt).max(0.0);
            let pop = 1.0 + score_pop[side];
            let score = scores[side];
            let [tens, ones] = score_digits[side];
            for (slot, id, digit) in [(0.0, tens, score / 10), (1.0, ones, score % 10)] {
                let object = engine.object(id);
                object.texture = digits[digit as usize];
                object.visible = slot == 1.0 || score >= 10;
                let x_px = score_x[side] + slot * 10.0 - if score < 10 { 5.0 } else { 0.0 };
                object.transform.position = Vec3::new(snap(x_px / PIXELS_PER_UNIT), snap(2.9), -1.0);
                object.transform.scale = Vec3::new((8.0 * pop).round() / PIXELS_PER_UNIT, (12.0 * pop).round() / PIXELS_PER_UNIT, 1.0);
            }
        }

        shake = (shake - dt).max(0.0);
        let strength = SHAKE_PIXELS * shake / SHAKE_TIME;
        let offset = Vec2::new(random_range(-strength, strength), random_range(-strength, strength)).round() / PIXELS_PER_UNIT;
        engine.camera.position = Vec3::new(offset.x, offset.y, 10.0);
    });

    Ok(())
}
