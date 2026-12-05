//LearnOpenGL "Advanced Lighting" in one scene: Blinn-Phong, gamma correction, shadows from a sun,
//a spot light and a point light, normal + parallax mapped bricks, HDR, bloom, SSAO and deferred shading.
//
//  cargo run --example advanced_lighting
//  cargo run --example advanced_lighting -- --capture shot.png   (saves one frame and quits)
use glam::*;
use wrath_game_engine::*;

const BRICK_SIZE: u32 = 512;
/// How many world units one copy of the brick texture covers. Same on every surface,
/// so bricks are the same size everywhere instead of being stretched to fit.
const BRICK_TILE: f32 = 1.5;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let capture = args.iter().position(|a| a == "--capture").and_then(|i| args.get(i + 1)).cloned();
    //--size 1512x982 (window points; the drawable is twice that on a Retina screen)
    let (width, height) = args.iter().position(|a| a == "--size").and_then(|i| args.get(i + 1))
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((1000, 700));
    //how many frames to run before saving the capture (more frames = more timing reports)
    let capture_frame: u32 = args.iter().position(|a| a == "--frames").and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok()).unwrap_or(20);

    let mut engine = Engine::new("WRATH - Advanced lighting", width, height, Vec4::new(0.03, 0.03, 0.04, 1.0))?;
    engine.set_background_color(0.02, 0.02, 0.03);
    engine.camera.position = Vec3::new(0.0, 2.2, 7.5);
    engine.camera.pitch = -12.0;
    engine.camera.update_front();
    if capture.is_none() {
        engine.set_mouse_locked(true);
    }

    engine.render.hdr = true;
    engine.render.gamma_correction = true;
    engine.render.bloom = true;
    engine.render.ssao = true;
    engine.render.exposure = 1.2;
    for arg in &args {
        match arg.as_str() {
            "--deferred" => engine.render.deferred = true,
            "--no-ssao" => engine.render.ssao = false,
            "--no-bloom" => engine.render.bloom = false,
            "--no-hdr" => engine.render.hdr = false,
            "--no-gamma" => engine.render.gamma_correction = false,
            "--timings" => engine.render.gpu_timings = true,
            "--no-shadows" => engine.render.shadows = false,
            _ => {}
        }
    }

    let white = engine.add_texture_png(include_bytes!("../textures/white.png"), "white.png", false)?;
    let bricks = BrickMaps::new();
    let brick_albedo = engine.add_texture_rgba(BRICK_SIZE, BRICK_SIZE, &bricks.albedo, false)?;
    let brick_normal = engine.add_texture_rgba(BRICK_SIZE, BRICK_SIZE, &bricks.normal, false)?;
    let brick_depth = engine.add_texture_rgba(BRICK_SIZE, BRICK_SIZE, &bricks.depth, false)?;
    let brick_specular = engine.add_texture_rgba(BRICK_SIZE, BRICK_SIZE, &bricks.specular, false)?;

    //floor and back wall: bricks with a normal map and a depth map for parallax.
    //Their UVs repeat every BRICK_TILE units, so the 16 x 8 wall has the same size bricks as the 16 x 16 floor.
    let floor = engine.add_object(tiled_quad(16.0, 16.0), brick_albedo, None)?;
    let wall = engine.add_object(tiled_quad(16.0, 8.0), brick_albedo, None)?;
    engine.object(wall).transform.rotation = Quat::from_rotation_x(90f32.to_radians());
    engine.object(wall).transform.position = Vec3::new(0.0, 4.0, -4.0);
    let brick_surfaces = [floor, wall];
    for &id in &brick_surfaces {
        let material = &mut engine.object(id).material;
        material.normal_map = Some(brick_normal);
        material.depth_map = Some(brick_depth);
        material.parallax_scale = 0.03;
        material.specular = Vec3::splat(0.6);
        material.specular_map = Some(brick_specular);
        material.shininess = 24.0;
    }

    //things to cast shadows
    let mut spinners = Vec::new();
    let boxes = [
        (Vec3::new(-2.5, 0.5, 0.5), Vec3::splat(1.0), Vec4::new(0.8, 0.25, 0.2, 1.0)),
        (Vec3::new(-1.2, 1.5, -1.5), Vec3::new(0.6, 3.0, 0.6), Vec4::new(0.85, 0.85, 0.8, 1.0)),
        (Vec3::new(2.8, 0.35, 1.0), Vec3::splat(0.7), Vec4::new(0.25, 0.5, 0.85, 1.0)),
    ];
    for (position, scale, color) in boxes {
        let id = engine.add_object(Primitive::Cube, white, Some(color))?;
        let object = engine.object(id);
        object.transform.position = position;
        object.transform.scale = scale;
        object.material.shininess = 64.0;
    }
    for i in 0..3 {
        let id = engine.add_object(Primitive::Sphere, white, Some(Vec4::new(0.9, 0.9, 0.9, 1.0)))?;
        let object = engine.object(id);
        object.transform.position = Vec3::new(0.6 + i as f32 * 0.9, 0.4 + i as f32 * 0.35, -0.2);
        object.transform.scale = Vec3::splat(0.6);
        //PBR spheres next to Phong boxes: polished metal, plastic, rough metal
        object.material = Material::pbr([1.0, 0.0, 1.0][i], [0.15, 0.3, 0.6][i]);
        object.color = [Vec4::new(1.0, 0.78, 0.35, 1.0), Vec4::new(0.2, 0.7, 0.3, 1.0), Vec4::new(0.9, 0.9, 0.95, 1.0)][i];
        spinners.push(id);
    }

    //a dim evening sun with a shadow
    let sun_direction = Vec3::new(-0.5, -0.8, -0.35);
    let sun = engine.add_light(LightKind::Directional { direction: sun_direction }, Vec3::new(0.9, 0.75, 0.6))?;
    engine.object(sun).light_shadows = true;
    engine.set_environment_sky(Sky {
        zenith: Vec3::new(0.05, 0.08, 0.2),
        horizon: Vec3::new(0.5, 0.3, 0.25),
        ground: Vec3::new(0.05, 0.04, 0.04),
        sun_direction,
        sun_color: Vec3::new(20.0, 12.0, 6.0),
        sun_size: 2.0,
    })?;
    engine.render.environment_intensity = 0.4;
    engine.render.skybox = false;

    //a point light with shadows that circles the scene; bright enough (>1) to bloom
    let orb = engine.add_object(Primitive::Sphere, white, Some(Vec4::new(6.0, 2.5, 0.8, 1.0)))?;
    engine.object(orb).transform.scale = Vec3::splat(0.18);
    engine.object(orb).light = true;
    engine.object(orb).light_range = 9.0;
    engine.object(orb).light_shadows = true;

    //a spot light from above with shadows
    let spot = engine.add_light(
        LightKind::Spot { direction: Vec3::new(0.3, -1.0, 0.2), inner_angle: 18.0, outer_angle: 26.0 },
        Vec3::new(1.5, 2.0, 3.0),
    )?;
    engine.object(spot).transform.position = Vec3::new(1.5, 6.0, -0.5);
    engine.object(spot).light_range = 14.0;
    engine.object(spot).light_shadows = true;

    //little glowing lamps on the wall, for bloom
    for (i, color) in [Vec3::new(0.2, 2.0, 4.0), Vec3::new(4.0, 0.3, 1.5), Vec3::new(0.5, 4.0, 0.8)].into_iter().enumerate() {
        let id = engine.add_object(Primitive::Cube, white, Some(color.extend(1.0)))?;
        let lamp = engine.object(id);
        lamp.transform.position = Vec3::new(-3.0 + i as f32 * 3.0, 2.8, -3.85);
        lamp.transform.scale = Vec3::new(0.5, 0.12, 0.12);
        lamp.light = true;
        lamp.light_range = 3.0;
    }

    println!("Mouse + WASD to look around, Esc unlocks the mouse");
    println!("1 deferred   2 HDR   3 bloom   4 gamma   5 SSAO   6 shadows   7 Blinn-Phong");
    println!("8 normal maps   9 parallax   T tone mapping   [ ] exposure   F12 screenshot");

    let mut frame = 0;
    engine.run(|engine, dt| {
        frame += 1;
        if let Some(path) = &capture {
            if frame == capture_frame {
                engine.save_screenshot(path);
            } else if frame > capture_frame {
                engine.quit();
            }
        } else {
            camera_controls(engine, dt);
        }
        let time = if capture.is_some() { 2.0 } else { engine.time() };

        //read the keys first: engine.render is borrowed mutably below
        let keys = [Key::NUM_1, Key::NUM_2, Key::NUM_3, Key::NUM_4, Key::NUM_5, Key::NUM_6, Key::NUM_7];
        let pressed = keys.map(|key| engine.key_pressed(key));
        let render = &mut engine.render;
        let toggles: [(&str, &mut bool); 7] = [
            ("deferred shading", &mut render.deferred),
            ("HDR", &mut render.hdr),
            ("bloom", &mut render.bloom),
            ("gamma correction", &mut render.gamma_correction),
            ("SSAO", &mut render.ssao),
            ("shadows", &mut render.shadows),
            ("Blinn-Phong", &mut render.blinn_phong),
        ];
        for ((name, value), hit) in toggles.into_iter().zip(pressed) {
            if hit {
                *value = !*value;
                println!("{name}: {}", if *value { "on" } else { "off" });
            }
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
        if engine.key_pressed(Key::NUM_8) {
            for &id in &brick_surfaces {
                let material = &mut engine.object(id).material;
                material.normal_map = if material.normal_map.is_some() { None } else { Some(brick_normal) };
                println!("normal mapping: {}", if material.normal_map.is_some() { "on" } else { "off" });
            }
        }
        if engine.key_pressed(Key::NUM_9) {
            for &id in &brick_surfaces {
                let material = &mut engine.object(id).material;
                material.depth_map = if material.depth_map.is_some() { None } else { Some(brick_depth) };
                println!("parallax mapping: {}", if material.depth_map.is_some() { "on" } else { "off" });
            }
        }

        engine.object(orb).transform.position = Vec3::new((time * 0.7).sin() * 3.0, 1.4 + (time * 1.3).sin() * 0.3, (time * 0.7).cos() * 2.0 + 0.5);
        for (i, &id) in spinners.iter().enumerate() {
            engine.object(id).transform.rotation = Quat::from_rotation_y(time + i as f32);
        }
    });

    Ok(())
}

/// A flat rectangle in the XZ plane, `width` x `depth` world units, facing +Y.
/// The texture repeats once every BRICK_TILE units in both directions, so it never stretches.
fn tiled_quad(width: f32, depth: f32) -> MeshSource<'static> {
    let (hw, hd) = (width / 2.0, depth / 2.0);
    let (ru, rv) = (width / BRICK_TILE, depth / BRICK_TILE);
    let up = [0.0, 1.0, 0.0];
    let vertices = vec![
        Vertex::new([-hw, 0.0, hd], up, [0.0, 0.0]),
        Vertex::new([hw, 0.0, hd], up, [ru, 0.0]),
        Vertex::new([hw, 0.0, -hd], up, [ru, rv]),
        Vertex::new([-hw, 0.0, -hd], up, [0.0, rv]),
    ];
    (vertices, vec![0, 1, 2, 0, 2, 3]).into()
}

/// Bricks made in code: a height field, then a colour map, a normal map worked out from the
/// height's slopes, a depth map (the height upside down) for parallax and a specular map.
/// Everything tiles: noise wraps around, and the brick pattern fits the texture exactly.
struct BrickMaps {
    albedo: Vec<u8>,
    normal: Vec<u8>,
    depth: Vec<u8>,
    specular: Vec<u8>,
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ seed.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Smooth "value noise": random values on a grid, blended between with a smooth curve.
/// The grid wraps every `period` cells so the texture tiles. x and y are in grid cells.
fn value_noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |i: f32, j: f32| hash((i as i32).rem_euclid(period) as u32, (j as i32).rem_euclid(period) as u32, seed);
    let top = at(x0, y0) + (at(x0 + 1.0, y0) - at(x0, y0)) * sx;
    let bottom = at(x0, y0 + 1.0) + (at(x0 + 1.0, y0 + 1.0) - at(x0, y0 + 1.0)) * sx;
    top + (bottom - top) * sy
}

/// Several layers of value noise, each twice as fine and half as strong ("fractal" noise).
/// u, v go 0..1 across the texture; the result is roughly 0..1.
fn fbm(u: f32, v: f32, period: i32, octaves: u32, seed: u32) -> f32 {
    let (mut total, mut amplitude, mut weight, mut p) = (0.0, 0.5, 0.0, period);
    for octave in 0..octaves {
        total += value_noise(u * p as f32, v * p as f32, p, seed + octave) * amplitude;
        weight += amplitude;
        amplitude *= 0.5;
        p *= 2;
    }
    total / weight
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl BrickMaps {
    fn new() -> Self {
        let n = BRICK_SIZE as usize;
        let nf = n as f32;
        //6 rows of 2 bricks: each brick is 3x as wide as it is tall, like real ones
        let (rows, columns) = (6.0, 2.0);
        let (brick_w, brick_h) = (nf / columns, nf / rows);
        let mortar = 5.0; //half the mortar gap, in pixels
        let bevel = 7.0;  //how far in from the edge the brick face reaches full height

        let mut height = vec![0.0f32; n * n];
        let mut albedo_f = vec![Vec3::ZERO; n * n];
        let mut shine = vec![0.0f32; n * n];
        for j in 0..n {
            for i in 0..n {
                let (u, v) = ((i as f32 + 0.5) / nf, (j as f32 + 0.5) / nf);
                let row = (v * rows).floor();
                let shift = if row as i32 % 2 == 0 { 0.0 } else { 0.5 / columns };
                let us = (u + shift).fract();
                let column = (us * columns).floor();
                let (lx, ly) = ((us * columns).fract() * brick_w, (v * rows).fract() * brick_h);

                //distance to the brick's edge, roughened so edges look chipped instead of ruler-straight
                let chips = (fbm(u, v, 16, 3, 7) - 0.5) * 6.0;
                let edge = lx.min(brick_w - lx).min(ly).min(brick_h - ly) - mortar + chips;
                let face = smoothstep(0.0, bevel, edge);

                let brick_id = (column as u32 + 7, row as u32 + 3);
                let pick = hash(brick_id.0, brick_id.1, 1);
                let large = fbm(u, v, 4, 3, 11);   //big blotches of discolouration
                let fine = fbm(u, v, 32, 3, 23);   //fine surface texture

                let brick_height = 0.82 + (large - 0.5) * 0.1 + (fine - 0.5) * 0.05;
                let mortar_height = 0.12 + (fine - 0.5) * 0.08;
                height[j * n + i] = mortar_height + (brick_height - mortar_height) * face;

                //each brick gets its own shade between dark red and orange-brown; a few are scorched
                let mut brick_color = Vec3::new(0.42, 0.2, 0.15).lerp(Vec3::new(0.6, 0.36, 0.27), pick);
                brick_color *= 0.8 + hash(brick_id.0, brick_id.1, 2) * 0.3;
                if hash(brick_id.0, brick_id.1, 3) < 0.12 {
                    brick_color *= 0.6;
                }
                brick_color *= 0.85 + (large - 0.5) * 0.4 + (fine - 0.5) * 0.25;
                brick_color *= 0.75 + 0.25 * face; //darker where the edge rolls off
                let mortar_color = Vec3::new(0.58, 0.55, 0.5) * (0.85 + (fine - 0.5) * 0.4);
                albedo_f[j * n + i] = mortar_color.lerp(brick_color, face);

                //brick faces have a slight sheen, mortar is dull
                shine[j * n + i] = (0.2 + (large - 0.5) * 0.2) * face;
            }
        }

        let at = |i: isize, j: isize| height[j.rem_euclid(n as isize) as usize * n + i.rem_euclid(n as isize) as usize];
        let mut albedo = Vec::with_capacity(n * n * 4);
        let mut normal = Vec::with_capacity(n * n * 4);
        let mut depth = Vec::with_capacity(n * n * 4);
        let mut specular = Vec::with_capacity(n * n * 4);
        //images are written top row first; from_rgba flips them so the last row ends up at v = 0
        for image_row in 0..n {
            let j = n - 1 - image_row;
            for i in 0..n {
                let index = j * n + i;
                albedo.extend(albedo_f[index].to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
                albedo.push(255);

                //slopes along u and v -> tangent space normal (x along u, y along v, z out of the surface)
                let (ii, jj) = (i as isize, j as isize);
                let du = (at(ii + 1, jj) - at(ii - 1, jj)) * 0.5;
                let dv = (at(ii, jj + 1) - at(ii, jj - 1)) * 0.5;
                let strength = 8.0;
                let n_ts = Vec3::new(-du * strength, -dv * strength, 1.0).normalize();
                normal.extend((n_ts * 0.5 + 0.5).to_array().map(|c| (c * 255.0).round() as u8));
                normal.push(255);

                let d = ((1.0 - height[index]).clamp(0.0, 1.0) * 255.0) as u8;
                depth.extend([d, d, d, 255]);

                let s = (shine[index].clamp(0.0, 1.0) * 255.0) as u8;
                specular.extend([s, s, s, 255]);
            }
        }
        Self { albedo, normal, depth, specular }
    }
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
