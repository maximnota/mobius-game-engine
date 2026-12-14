use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::*;
use mobius_game_engine::*;

const WORDS: [&str; 20] = [
    "VENOM", "GOBLIN", "PARKER", "QUEENS", "MYSTERIO", "ELECTRO", "VULTURE", "SANDMAN", "RHINO", "LIZARD",
    "SCORPION", "CARNAGE", "OSBORN", "WEBSLINGER", "SPIDERVERSE", "AVENGER", "BUGLE", "SINISTER", "KRAVEN", "MILES",
];
const MAX_MISSES: usize = 6;
const DROP_DELAY: f32 = 1.3;
const MUSIC_VOLUME_DB: f32 = -9.0;

const PLATFORM_TOP: f32 = 1.695;
const NOOSE_TOP: Vec3 = Vec3::new(0.04, 5.44, -0.27);
const NECK_HEIGHT: f32 = 1.505;
const STAND_LENGTH: f32 = NOOSE_TOP.y - PLATFORM_TOP - NECK_HEIGHT;
const DROP_LENGTH: f32 = 3.6;
const HOLE_HALF: Vec2 = Vec2::new(1.16, 0.64);

const RED: Vec4 = Vec4::new(0.9, 0.08, 0.1, 1.0);
const BLUE: Vec4 = Vec4::new(0.4, 0.62, 1.0, 1.0);
const AMBIENT: Vec4 = Vec4::new(0.11, 0.09, 0.16, 1.0);
const FOG: Vec3 = Vec3::new(0.08, 0.03, 0.12);
const FOG_DENSITY: f32 = 0.012;
const STRIPE_RED: Vec3 = Vec3::new(0.62, 0.04, 0.08);
const STRIPE_BLUE: Vec3 = Vec3::new(0.05, 0.13, 0.55);
const STRIPES: f32 = 32.0;
const BACKDROP_RADIUS: f32 = 24.0;
const LANTERN: Vec4 = Vec4::new(2.6, 2.0, 1.55, 1.0);
const LANTERN_RANGE: f32 = 9.0;
const CANDLE_RANGE: f32 = 2.8;
const RIM_RANGE: f32 = 18.0;
const GROUND_TEXTURE_SIZE: usize = 512;
const RED_FLAME: Vec4 = Vec4::new(2.2, 0.45, 0.35, 1.0);
const BLUE_FLAME: Vec4 = Vec4::new(0.5, 0.8, 2.4, 1.0);
const TEXTURE_SIZE: usize = 256;

macro_rules! sound {
    ($engine:expr, $name:literal) => {
        $engine.add_sound(include_bytes!(concat!("../sounds/", $name)), $name)
    };
}

type MeshData = (Vec<Vertex>, Vec<u32>);

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

fn noise(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let (x, y) = (u * period as f32, v * period as f32);
    let (cell_x, cell_y) = (x.floor(), y.floor());
    let (fx, fy) = (x - cell_x, y - cell_y);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let corner = |dx: i32, dy: i32| hash((cell_x as i32 + dx).rem_euclid(period), (cell_y as i32 + dy).rem_euclid(period), seed);
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * sx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * sx;
    top + (bottom - top) * sy
}

fn fbm(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let mut total = 0.0;
    let mut amplitude = 0.5;
    for octave in 0..4 {
        total += noise(u, v, period << octave, seed + octave) * amplitude;
        amplitude *= 0.5;
    }
    total / 0.9375
}

fn make_texture(engine: &mut Engine, pattern: impl Fn(f32, f32) -> Vec3) -> Result<TextureId, String> {
    make_texture_sized(engine, TEXTURE_SIZE, pattern)
}

fn make_texture_sized(engine: &mut Engine, size: usize, pattern: impl Fn(f32, f32) -> Vec3) -> Result<TextureId, String> {
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let color = pattern(x as f32 / size as f32, y as f32 / size as f32).clamp(Vec3::ZERO, Vec3::ONE) * 255.0;
            pixels.extend([color.x as u8, color.y as u8, color.z as u8, 255]);
        }
    }
    engine.add_texture_rgba(size as u32, size as u32, &pixels, false)
}

fn cobblestone(u: f32, v: f32) -> Vec3 {
    let cells = 7;
    let (x, y) = (u * cells as f32, v * cells as f32);
    let (cell_x, cell_y) = (x.floor() as i32, y.floor() as i32);
    let mut nearest = (f32::MAX, 0, 0);
    let mut second = f32::MAX;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (cell_x + dx, cell_y + dy);
            let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(cells));
            let point = Vec2::new(cx as f32 + 0.05 + 0.9 * hash(wx, wy, 70), cy as f32 + 0.05 + 0.9 * hash(wx, wy, 71));
            let distance = point.distance(Vec2::new(x, y));
            if distance < nearest.0 {
                second = nearest.0;
                nearest = (distance, wx, wy);
            } else if distance < second {
                second = distance;
            }
        }
    }
    let edge = second - nearest.0;
    let tint = hash(nearest.1, nearest.2, 72);
    let stone = Vec3::new(0.36, 0.34, 0.33).lerp(Vec3::new(0.3, 0.27, 0.3), tint) * (0.75 + 0.35 * hash(nearest.1, nearest.2, 73));
    let grain = 0.8 + 0.3 * fbm(u, v, 32, 74);
    let bevel = 0.55 + 0.45 * smoothstep(0.0, 0.35, edge);
    let wet = ((fbm(u, v, 4, 75) - 0.5) * 3.0).clamp(0.0, 1.0);
    let mortar = Vec3::new(0.07, 0.06, 0.06) * (0.8 + 0.4 * fbm(u, v, 16, 76));
    let rock = stone * grain * bevel * (1.0 - 0.35 * wet);
    mortar.lerp(rock, smoothstep(0.04, 0.1, edge))
}

struct Textures {
    white: TextureId,
    rope: TextureId,
    dark_wood: TextureId,
    stone: TextureId,
    mud: TextureId,
    wax: TextureId,
    stripes: TextureId,
    gallows: TextureId,
}

fn make_textures(engine: &mut Engine) -> Result<Textures, String> {
    Ok(Textures {
        white: engine.white_texture(),
        rope: make_texture(engine, |u, v| {
            let strands = ((u * 6.0 + v * 18.0) * TAU).sin().abs();
            Vec3::new(0.64, 0.53, 0.32) * (0.6 + 0.4 * strands) * (0.85 + 0.2 * fbm(u, v, 16, 7))
        })?,
        dark_wood: make_texture(engine, |u, v| {
            let rings = ((u * 9.0 + fbm(u, v, 4, 20) * 2.5) * TAU).sin() * 0.5 + 0.5;
            Vec3::new(0.2, 0.14, 0.1) * (0.7 + 0.18 * rings + 0.12 * fbm(u, v, 32, 29))
        })?,
        stone: make_texture(engine, |u, v| {
            let base = fbm(u, v, 8, 40);
            let moss = ((fbm(u, v, 4, 41) - 0.55) * 3.0).clamp(0.0, 1.0);
            Vec3::new(0.38, 0.39, 0.43).lerp(Vec3::new(0.18, 0.24, 0.2), moss) * (0.65 + 0.5 * base)
        })?,
        mud: make_texture_sized(engine, GROUND_TEXTURE_SIZE, cobblestone)?,
        wax: make_texture(engine, |u, v| Vec3::new(0.88, 0.84, 0.8) * (0.9 + 0.1 * fbm(u, v, 8, 60)))?,
        stripes: {
            let width = 2048;
            let pixels: Vec<u8> = (0..4 * width)
                .flat_map(|index| {
                    let wave = ((index % width) as f32 / width as f32 * STRIPES * PI).sin();
                    let color = STRIPE_RED.lerp(STRIPE_BLUE, smoothstep(-0.03, 0.03, wave)) * 255.0;
                    [color.x as u8, color.y as u8, color.z as u8, 255]
                })
                .collect();
            engine.add_texture_rgba(width as u32, 4, &pixels, false)?
        },
        gallows: engine.load_texture("./textures/gallows.png")?,
    })
}

fn grid(points: &[Vec3], uvs: &[Vec2], rows: usize, columns: usize, wrap_rows: bool, wrap_columns: bool) -> MeshData {
    let mut indices = Vec::new();
    let row_count = if wrap_rows { rows } else { rows - 1 };
    let column_count = if wrap_columns { columns } else { columns - 1 };
    for row in 0..row_count {
        let next_row = (row + 1) % rows;
        for column in 0..column_count {
            let next_column = (column + 1) % columns;
            let a = (row * columns + column) as u32;
            let b = (row * columns + next_column) as u32;
            let c = (next_row * columns + column) as u32;
            let d = (next_row * columns + next_column) as u32;
            indices.extend([a, c, d, a, d, b]);
        }
    }
    let mut normals = vec![Vec3::ZERO; points.len()];
    for triangle in indices.chunks_exact(3) {
        let [a, b, c] = [triangle[0] as usize, triangle[1] as usize, triangle[2] as usize];
        let normal = (points[b] - points[a]).cross(points[c] - points[a]);
        for index in [a, b, c] {
            normals[index] += normal;
        }
    }
    if !wrap_columns {
        for row in 0..rows {
            let (first, last) = (row * columns, row * columns + columns - 1);
            let shared = normals[first] + normals[last];
            normals[first] = shared;
            normals[last] = shared;
        }
    }
    let vertices = points
        .iter()
        .zip(uvs)
        .zip(normals)
        .map(|((point, uv), normal)| Vertex::new(point.to_array(), normal.normalize_or_zero().to_array(), uv.to_array()))
        .collect();
    (vertices, indices)
}

fn revolve(rings: &[(f32, f32)]) -> MeshData {
    let columns = 33;
    let mut points = Vec::new();
    let mut uvs = Vec::new();
    for (ring, &(y, radius)) in rings.iter().enumerate() {
        for column in 0..columns {
            let u = column as f32 / (columns - 1) as f32;
            let angle = u * TAU;
            points.push(Vec3::new(radius * angle.cos(), y, radius * angle.sin()));
            uvs.push(Vec2::new(u, ring as f32 / (rings.len() - 1) as f32));
        }
    }
    grid(&points, &uvs, rings.len(), columns, false, false)
}

fn cylinder(radius: f32, height: f32) -> MeshData {
    revolve(&[(0.0, 0.0), (0.0, radius), (height, radius), (height, 0.0)])
}

fn torus(major: f32, minor: f32) -> MeshData {
    let (rows, columns) = (40, 12);
    let mut points = Vec::new();
    let mut uvs = Vec::new();
    for row in 0..rows {
        let around = row as f32 / rows as f32 * TAU;
        for column in 0..columns {
            let tube = column as f32 / columns as f32 * TAU;
            let radius = major + minor * tube.cos();
            points.push(Vec3::new(radius * around.cos(), minor * tube.sin(), radius * around.sin()));
            uvs.push(Vec2::new(column as f32 / columns as f32, row as f32 / rows as f32 * 4.0));
        }
    }
    grid(&points, &uvs, rows, columns, true, true)
}

fn ground(size: f32, tiles: f32) -> MeshData {
    let up = [0.0, 1.0, 0.0];
    (
        vec![
            Vertex::new([-size, 0.0, size], up, [0.0, 0.0]),
            Vertex::new([size, 0.0, size], up, [tiles, 0.0]),
            Vertex::new([size, 0.0, -size], up, [tiles, tiles]),
            Vertex::new([-size, 0.0, -size], up, [0.0, tiles]),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
}

fn place<'p>(engine: &mut Engine, mesh: impl Into<MeshSource<'p>>, texture: TextureId, position: Vec3, scale: Vec3, rotation: Quat) -> Result<ObjectId, String> {
    let id = engine.add_object(mesh, texture, None)?;
    let object = engine.object(id);
    object.transform.position = position;
    object.transform.scale = scale;
    object.transform.rotation = rotation;
    Ok(id)
}

fn beam_between(object: &mut Object, from: Vec3, to: Vec3, thickness: f32) {
    let difference = to - from;
    object.transform.position = (from + to) / 2.0;
    object.transform.rotation = Quat::from_rotation_arc(Vec3::Y, difference.normalize_or(Vec3::Y));
    object.transform.scale = Vec3::new(thickness, difference.length(), thickness);
}

struct Bone {
    name: &'static str,
    parts: Vec<(ObjectId, Vec3)>,
    parent: Option<usize>,
    offset: Vec3,
    stand: Quat,
    hang: Quat,
    cheer: Quat,
    stage: usize,
}

impl Bone {
    fn new(name: &'static str, parent: Option<usize>, offset: Vec3, stand: Quat, hang: Quat, cheer: Quat, stage: usize) -> Self {
        Self { name, parts: Vec::new(), parent, offset, stand, hang, cheer, stage }
    }
}

fn suit_texture(engine: &mut Engine, white: TextureId, material: &str) -> Result<(TextureId, Vec3), String> {
    let file = match material {
        "1" | "2" | "3" | "4" | "5" => format!("suit_100{material}"),
        "Frame" => "acc_1001".to_string(),
        "LED" => "acc_1002".to_string(),
        "Shoe" => "acc_1003".to_string(),
        "Lense" => "acc_1011".to_string(),
        "Webshotter" => "acc_1012".to_string(),
        _ => return Ok((white, Vec3::new(0.04, 0.04, 0.06))),
    };
    Ok((engine.load_texture(&format!("./textures/spiderman/{file}.png"))?, Vec3::ONE))
}

fn build_spiderman(engine: &mut Engine, textures: &Textures) -> Result<Vec<Bone>, String> {
    let x = Quat::from_rotation_x;
    let z = Quat::from_rotation_z;
    let none = Quat::IDENTITY;
    let mut bones = vec![
        Bone::new("chest", None, Vec3::ZERO, none, x(0.05), x(-0.08), 2),
        Bone::new("head", Some(0), Vec3::ZERO, x(0.15), z(0.45) * x(0.5), x(-0.25), 1),
        Bone::new("noose", Some(0), Vec3::new(0.0, 0.03, -0.01), x(-0.25), x(-0.1), x(-0.25), 1),
        Bone::new("pelvis", Some(0), Vec3::new(0.0, -0.287, 0.028), none, none, none, 2),
    ];
    for (side, upper_name, fore_name, stage) in [(1.0f32, "l_upperarm", "l_forearm", 3), (-1.0, "r_upperarm", "r_forearm", 4)] {
        bones.push(Bone::new(upper_name, Some(0), Vec3::new(0.188 * side, -0.066, 0.0), z(-0.62 * side), z(-0.74 * side) * x(-0.05), z(1.9 * side), stage));
        let upper = bones.len() - 1;
        bones.push(Bone::new(fore_name, Some(upper), Vec3::new(0.187 * side, -0.188, 0.024), x(0.55), x(0.85), x(0.3), stage));
    }
    for (side, thigh_name, shin_name, stage) in [(1.0f32, "l_thigh", "l_shin", 5), (-1.0, "r_thigh", "r_shin", 6)] {
        bones.push(Bone::new(thigh_name, Some(3), Vec3::new(0.098 * side, -0.275, 0.022), none, x(-0.12) * z(-0.03 * side), z(0.04 * side), stage));
        let thigh = bones.len() - 1;
        bones.push(Bone::new(shin_name, Some(thigh), Vec3::new(0.022 * side, -0.422, 0.014), none, x(0.3), none, stage));
    }

    let mut files: Vec<_> = std::fs::read_dir(find_asset("./models/spiderman"))
        .map_err(|e| format!("Couldn't read models/spiderman: {e}"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "obj"))
        .collect();
    files.sort();
    let mut materials = std::collections::HashMap::new();
    for path in files {
        let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default().to_string();
        let Some((segment, material)) = stem.rsplit_once('_') else { continue };
        let Some(bone) = bones.iter_mut().find(|bone| bone.name == segment) else { continue };
        if !materials.contains_key(material) {
            materials.insert(material.to_string(), suit_texture(engine, textures.white, material)?);
        }
        let (texture, color) = materials[material];
        let id = engine.add_object(path.to_string_lossy().as_ref(), texture, None)?;
        engine.object(id).light_range = 0.0;
        bone.parts.push((id, color));
    }
    let noose = engine.add_object(torus(0.072, 0.017), textures.rope, None)?;
    engine.object(noose).light_range = 0.0;
    bones[2].parts.push((noose, Vec3::ONE));
    Ok(bones)
}

struct Hud {
    text: TextId,
    shadow: TextId,
}

impl Hud {
    fn new(engine: &mut Engine, font: FontId, position: Vec2, scale: f32, color: Vec4) -> Result<Self, String> {
        let shadow = engine.add_text("", font)?;
        let text = engine.add_text("", font)?;
        for (id, offset, tint) in [(shadow, Vec2::new(0.007, -0.007), Vec4::new(0.02, 0.05, 0.2, 0.85)), (text, Vec2::ZERO, color)] {
            let label = engine.text(id);
            label.screen = true;
            label.color = tint;
            label.transform.position = (position + offset * scale / 0.1).extend(0.0);
            label.transform.scale = Vec3::splat(scale);
        }
        Ok(Self { text, shadow })
    }

    fn set(&self, engine: &mut Engine, content: &str) {
        let _ = engine.set_text(self.text, content);
        let _ = engine.set_text(self.shadow, content);
    }

    fn set_alpha(&self, engine: &mut Engine, alpha: f32) {
        engine.text(self.text).color.w = alpha;
        engine.text(self.shadow).color.w = alpha * 0.85;
    }
}

fn spaced(word: &str, guessed: &[char]) -> String {
    word.chars()
        .map(|c| if guessed.contains(&c) { c.to_string() } else { "_".to_string() })
        .collect::<Vec<_>>()
        .join("  ")
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ease_out_back(t: f32) -> f32 {
    let t = t - 1.0;
    1.0 + 2.7 * t * t * t + 1.7 * t * t
}

fn drop_length(time: f32) -> f32 {
    let fall_time = (2.0 * (DROP_LENGTH - STAND_LENGTH) / 9.8).sqrt();
    if time < fall_time {
        STAND_LENGTH + 0.5 * 9.8 * time * time
    } else {
        let after = time - fall_time;
        DROP_LENGTH - 0.09 * (-5.0 * after).exp() * (16.0 * after).sin().abs()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Playing,
    Won(f32),
    Lost(f32),
}

fn main() -> Result<(), String> {
    let mut engine = Engine::new("MOBIUS - Save Spider-Man", 1280, 720, AMBIENT)?;
    // engine.show_fps = false;
    engine.fog_color = FOG;
    engine.fog_density = FOG_DENSITY;
    engine.set_background_color(FOG.x, FOG.y, FOG.z);

    let textures = make_textures(&mut engine)?;
    let white = textures.white;
    let font = engine.load_font("/System/Library/Fonts/Supplemental/Arial Bold.ttf", 96.0)?;

    let music = sound!(engine, "spiderman/theme.mp3")?;
    let correct = sound!(engine, "spiderman/correct.ogg")?;
    let wrong = sound!(engine, "spiderman/wrong.ogg")?;
    let repeat = sound!(engine, "spiderman/repeat.ogg")?;
    let win = sound!(engine, "spiderman/win.ogg")?;
    let lose = sound!(engine, "spiderman/lose.ogg")?;

    let lantern_position = Vec3::new(-1.15, 4.55, -0.27);
    let lantern = place(&mut engine, Primitive::Sphere, white, lantern_position, Vec3::splat(0.14), Quat::IDENTITY)?;
    engine.object(lantern).light = true;
    engine.object(lantern).light_range = LANTERN_RANGE;
    for (position, color) in [
        (Vec3::new(-6.0, 5.5, -6.0), Vec4::new(2.0, 0.2, 0.3, 1.0)),
        (Vec3::new(6.0, 5.5, -6.0), Vec4::new(0.25, 0.45, 2.4, 1.0)),
        (Vec3::new(0.5, 6.0, 7.0), Vec4::new(1.0, 0.92, 0.95, 1.0)),
    ] {
        let rim = place(&mut engine, Primitive::Sphere, white, position, Vec3::splat(0.001), Quat::IDENTITY)?;
        let object = engine.object(rim);
        object.light = true;
        object.light_range = RIM_RANGE;
        object.color = color;
    }
    place(&mut engine, Primitive::Cube, textures.dark_wood, lantern_position + Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.13, 0.05, 0.13), Quat::IDENTITY)?;
    let chain = place(&mut engine, Primitive::Cube, textures.dark_wood, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY)?;
    beam_between(engine.object(chain), lantern_position + Vec3::new(0.0, 0.14, 0.0), lantern_position.with_y(NOOSE_TOP.y), 0.015);

    place(&mut engine, "./models/gallows.obj", textures.gallows, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY)?;
    let mut doors = Vec::new();
    for side in [-1.0f32, 1.0] {
        let door = place(&mut engine, Primitive::Cube, textures.dark_wood, Vec3::ZERO, Vec3::new(HOLE_HALF.x * 2.0, 0.1, HOLE_HALF.y), Quat::IDENTITY)?;
        engine.object(door).color = Vec4::new(2.2, 1.8, 1.5, 1.0);
        doors.push((door, side));
    }

    fastrand::seed(7);
    let backdrop = place(&mut engine, revolve(&[(-2.0, BACKDROP_RADIUS), (40.0, BACKDROP_RADIUS)]), textures.stripes, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY)?;
    engine.object(backdrop).light = true;
    engine.object(backdrop).light_range = 0.0;
    place(&mut engine, ground(BACKDROP_RADIUS, 14.0), textures.mud, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY)?;
    let mut graves = 0;
    while graves < 12 {
        let angle = fastrand::f32() * PI + PI;
        let distance = 3.5 + fastrand::f32() * 6.0;
        let base = Vec3::new(angle.cos() * distance * 1.5, 0.0, angle.sin() * distance * 0.7 - 1.0);
        if base.z > -2.2 && base.x.abs() < 6.5 {
            continue;
        }
        graves += 1;
        let tilt = Quat::from_rotation_z((fastrand::f32() - 0.5) * 0.3) * Quat::from_rotation_x((fastrand::f32() - 0.5) * 0.3) * Quat::from_rotation_y((fastrand::f32() - 0.5) * 0.8);
        place(&mut engine, Primitive::Cube, textures.stone, base + tilt * Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.45, 0.6, 0.12), tilt)?;
        place(&mut engine, Primitive::Sphere, textures.stone, base + tilt * Vec3::new(0.0, 0.6, 0.0), Vec3::new(0.45, 0.3, 0.12), tilt)?;
    }
    fastrand::seed(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64));

    let mut candles = Vec::new();
    for index in 0..MAX_MISSES {
        let base = Vec3::new(-2.95 + index as f32 * 0.3, PLATFORM_TOP, 0.9 + 0.12 * (index as f32 - 2.5).abs());
        place(&mut engine, cylinder(0.035, 0.14), textures.wax, base, Vec3::ONE, Quat::IDENTITY)?;
        let flame = place(&mut engine, Primitive::Sphere, white, base + Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.04, 0.09, 0.04), Quat::IDENTITY)?;
        let flame_object = engine.object(flame);
        flame_object.light = true;
        flame_object.light_range = CANDLE_RANGE;
        flame_object.color = if index % 2 == 0 { RED_FLAME } else { BLUE_FLAME };
        candles.push((flame, base + Vec3::new(0.0, 0.2, 0.0)));
    }
    let mut smoke = Particles::new(&mut engine, 60, white)?;
    smoke.lifetime = 1.4;
    smoke.size = 0.035;
    smoke.z = 1.0;

    let spiderman = build_spiderman(&mut engine, &textures)?;
    let build_glow = place(&mut engine, Primitive::Sphere, white, Vec3::ZERO, Vec3::splat(0.001), Quat::IDENTITY)?;
    engine.object(build_glow).light = true;
    engine.object(build_glow).light_range = 3.5;
    let rope = place(&mut engine, Primitive::Cube, textures.rope, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY)?;

    let title = Hud::new(&mut engine, font, Vec2::new(0.0, 0.84), 0.15, RED)?;
    title.set(&mut engine, "SAVE SPIDER-MAN");
    let word_hud = Hud::new(&mut engine, font, Vec2::new(0.0, -0.64), 0.13, BLUE)?;
    let info = Hud::new(&mut engine, font, Vec2::new(0.0, -0.82), 0.055, Vec4::new(0.9, 0.92, 1.0, 1.0))?;
    let banner = Hud::new(&mut engine, font, Vec2::new(0.0, 0.5), 0.2, RED)?;

    let mut word = WORDS[fastrand::usize(..WORDS.len())];
    let mut guessed: Vec<char> = Vec::new();
    let mut misses: Vec<char> = Vec::new();
    let mut state = State::Playing;
    let mut flash = 0.0f32;
    let mut started = false;
    let mut swing_kick = 1.0f32;
    let mut appear = [0.0f32; MAX_MISSES + 1];

    println!("Type letters to guess, Enter to play again, Esc quits");

    engine.run(move |engine, dt| {
        let dt = dt.min(0.05);
        if engine.key_pressed(Key::ESCAPE) {
            engine.quit();
        }
        if !started {
            engine.play_music(music, MUSIC_VOLUME_DB);
            started = true;
        }
        let time = engine.time();


        if !matches!(state, State::Playing) && engine.key_pressed(Key::RETURN) {
            word = WORDS[fastrand::usize(..WORDS.len())];
            guessed.clear();
            misses.clear();
            appear = [0.0; MAX_MISSES + 1];
            state = State::Playing;
        }

        if state == State::Playing {
            for index in 0..26 {
                if !engine.key_pressed(Key(4 + index)) {
                    continue;
                }
                let letter = (b'A' + index as u8) as char;
                if guessed.contains(&letter) || misses.contains(&letter) {
                    engine.play_sound(repeat);
                } else if word.contains(letter) {
                    guessed.push(letter);
                    if word.chars().all(|c| guessed.contains(&c)) {
                        state = State::Won(0.0);
                        engine.play_sound(win);
                    } else {
                        engine.play_sound(correct);
                    }
                } else {
                    misses.push(letter);
                    let (_, flame_position) = candles[MAX_MISSES - misses.len()];
                    smoke.burst(engine, flame_position.truncate(), 10, white, Vec2::Y);
                    flash = 0.35;
                    if misses.len() >= MAX_MISSES {
                        state = State::Lost(0.0);
                        swing_kick = if fastrand::bool() { 1.0 } else { -1.0 };
                        engine.play_sound(lose);
                    } else {
                        engine.play_sound(wrong);
                    }
                }
            }
        }

        match &mut state {
            State::Won(t) => *t += dt,
            State::Lost(t) => {
                let before = *t;
                *t += dt;
                if before < DROP_DELAY && *t >= DROP_DELAY {
                    flash = 0.7;
                }
            }
            State::Playing => {}
        }

        let won = matches!(state, State::Won(_));
        let cheer = match state {
            State::Won(t) => smoothstep(0.1, 0.7, t),
            _ => 0.0,
        };
        let lost_time = match state {
            State::Lost(t) => Some(t),
            _ => None,
        };
        let hanged = lost_time.map(|t| t - DROP_DELAY).filter(|t| *t > 0.0);

        let door_angle = hanged.map_or(0.0, |t| FRAC_PI_2 * (1.0 - (-7.0 * t).exp() * (9.0 * t).cos()));
        for &(door, side) in &doors {
            let hinge = Vec3::new(0.0, PLATFORM_TOP - 0.05, HOLE_HALF.y * side);
            let object = engine.object(door);
            object.transform.rotation = Quat::from_rotation_x(side * door_angle);
            object.transform.position = hinge + object.transform.rotation * Vec3::new(0.0, 0.0, -side * HOLE_HALF.y / 2.0);
        }

        let rope_length = hanged.map_or(STAND_LENGTH, drop_length);
        let limp = hanged.map_or(0.0, |t| smoothstep(0.3, 0.9, t));
        let fear = if lost_time.is_some() && hanged.is_none() { 1.6 } else { misses.len() as f32 / MAX_MISSES as f32 };
        let swing = match hanged {
            Some(t) => {
                let decay = (-0.18 * t).exp() * smoothstep(0.2, 0.6, t);
                Quat::from_rotation_z(swing_kick * 0.22 * (2.0 * t).sin() * decay) * Quat::from_rotation_x(0.1 * (1.6 * t + 1.0).sin() * decay)
            }
            None => Quat::IDENTITY,
        };
        let twist = match hanged {
            Some(t) => Quat::from_rotation_y(0.5 * (0.6 * t).sin()),
            None => Quat::from_rotation_y(0.03 * (time * 0.7).sin()),
        };
        let tremble = if hanged.is_none() && !won { fear * fear * 0.01 } else { 0.0 };
        let hop = cheer * 0.12 * (time * 6.0).sin().abs();
        let neck = NOOSE_TOP + swing * Vec3::new(0.0, -rope_length, 0.0) + Vec3::new((time * 37.0).sin(), 0.0, (time * 29.0).cos()) * tremble + Vec3::Y * hop;

        let built = if won || lost_time.is_some() { MAX_MISSES } else { misses.len() };
        for (stage, progress) in appear.iter_mut().enumerate().skip(1) {
            *progress = if stage <= built { (*progress + dt * 2.2).min(1.0) } else { 0.0 };
        }

        let mut strongest_glow = 0.0f32;
        let mut world: Vec<(Vec3, Quat)> = Vec::with_capacity(spiderman.len());
        for (index, bone) in spiderman.iter().enumerate() {
            let (parent_position, parent_rotation) = match bone.parent {
                Some(parent) => world[parent],
                None => (neck, swing * twist),
            };
            let phase = index as f32 * 1.7;
            let lag = hanged.map_or(0.0, |t| 0.08 * (2.1 * t + phase).sin() * (-0.25 * t).exp());
            let shiver = tremble * 6.0 * (time * 23.0 + phase).sin();
            let pose = bone.stand.slerp(bone.hang, limp).slerp(bone.cheer, cheer);
            let local = pose * Quat::from_rotation_x(lag + shiver) * Quat::from_rotation_z(lag * 0.5);
            let position = parent_position + parent_rotation * bone.offset;
            let rotation = parent_rotation * local;
            world.push((position, rotation));

            let progress = appear[bone.stage];
            let glow = 1.0 - smoothstep(0.0, 0.6, progress);
            let visible = progress > 0.0 && !(won && bone.name == "noose");
            if visible {
                strongest_glow = strongest_glow.max(glow);
            }
            for &(part, color) in &bone.parts {
                let object = engine.object(part);
                object.visible = visible;
                object.light = glow > 0.05;
                object.color = (color + Vec3::new(3.0, 0.6, 0.6) * glow).extend(1.0);
                object.transform.position = position;
                object.transform.rotation = rotation;
                object.transform.scale = Vec3::splat(ease_out_back(progress).max(0.0));
            }
        }

        let glow_light = engine.object(build_glow);
        glow_light.visible = strongest_glow > 0.02;
        glow_light.transform.position = world[0].0 + Vec3::new(0.0, -0.4, 0.5);
        glow_light.color = (Vec3::new(3.0, 0.5, 0.5) * strongest_glow).extend(1.0);

        let rope_object = engine.object(rope);
        rope_object.visible = !won;
        let (chest_position, chest_rotation) = world[0];
        let noose_back = if appear[1] > 0.0 { chest_position + chest_rotation * Vec3::new(0.0, 0.04, -0.08) } else { NOOSE_TOP - Vec3::new(0.0, 1.0, 0.0) };
        beam_between(rope_object, NOOSE_TOP, noose_back, 0.035);

        for (index, &(flame, _)) in candles.iter().enumerate() {
            let object = engine.object(flame);
            object.visible = won || index < MAX_MISSES - misses.len();
            let flicker = 1.0 + 0.25 * (time * 13.0 + index as f32 * 2.3).sin() * (time * 7.1 + index as f32).sin();
            object.transform.scale = Vec3::new(0.04, 0.09 * flicker, 0.04);
            object.color = (if index % 2 == 0 { RED_FLAME } else { BLUE_FLAME }).truncate().extend(1.0) * Vec4::new(flicker, flicker, flicker, 1.0);
        }
        smoke.update(engine, dt);

        let flicker = 0.85 + 0.08 * (time * 9.0).sin() * (time * 3.7).sin() + 0.07 * (time * 21.0).sin();
        let brightness = if won { 1.3 } else { 1.0 - 0.3 * (misses.len() as f32 / MAX_MISSES as f32) };
        engine.object(lantern).color = (LANTERN.truncate() * flicker * brightness).extend(1.0);

        flash = (flash - dt).max(0.0);
        let strike_light = flash * flash * 2.5;
        engine.ambient_color = AMBIENT + Vec4::new(1.2, 0.15, 0.2, 0.0) * strike_light;
        engine.object(backdrop).transform.rotation = Quat::from_rotation_y(time * 0.02);
        let sky = FOG + Vec3::new(0.5, 0.05, 0.08) * strike_light;
        engine.fog_color = sky;
        engine.set_background_color(sky.x, sky.y, sky.z);

        let push_in = hanged.map_or(0.0, |t| smoothstep(0.8, 5.0, t));
        let angle = 0.3 * (time * 0.12).sin() + 0.08;
        let radius = 7.8 - 1.8 * push_in - (misses.len() as f32 / MAX_MISSES as f32) * 1.4;
        let focus = Vec3::new(NOOSE_TOP.x, 3.2, 0.0);
        let target = focus.lerp(neck - Vec3::new(0.0, 0.45, 0.0), push_in);
        let shake = Vec3::new(fastrand::f32() - 0.5, fastrand::f32() - 0.5, 0.0) * strike_light * 0.08;
        engine.camera.position = focus.with_y(0.0) + Vec3::new(radius * angle.sin(), 3.9 - push_in * 3.3, radius * angle.cos()) + shake;
        engine.camera.front = (target - engine.camera.position).normalize();

        let reveal: Vec<char> = if lost_time.is_some() { word.chars().collect() } else { guessed.clone() };
        word_hud.set(engine, &spaced(word, &reveal));
        let missed = misses.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
        let status = match state {
            State::Playing if misses.is_empty() => format!("{MAX_MISSES} candles left  -  type a letter"),
            State::Playing => format!("{} candles left      missed:  {missed}", MAX_MISSES - misses.len()),
            _ => "Press Enter to play again".to_string(),
        };
        info.set(engine, &status);

        let (banner_text, banner_alpha, banner_color) = match state {
            State::Won(t) => ("SAVED!", smoothstep(0.0, 0.8, t), BLUE),
            State::Lost(t) => ("TOO LATE", smoothstep(DROP_DELAY + 0.6, DROP_DELAY + 1.6, t), RED),
            State::Playing => ("", 0.0, Vec4::ONE),
        };
        banner.set(engine, banner_text);
        engine.text(banner.text).color = banner_color;
        banner.set_alpha(engine, banner_alpha);
        title.set_alpha(engine, 1.0 - banner_alpha);
        let pulse = (time * 2.0).sin().abs();
        engine.text(title.text).color = (RED.truncate() * (0.8 + 0.25 * pulse) + Vec3::splat(strike_light)).extend(1.0 - banner_alpha);
    });

    Ok(())
}
