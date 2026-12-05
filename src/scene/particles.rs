use glam::*;

use crate::{Engine, ObjectId, Primitive, TextureId};

pub struct Spark {
    id: ObjectId,
    position: Vec2,
    velocity: Vec2,
    life: f32,
}

pub struct Particles {
    sparks: Vec<Spark>,
    pub lifetime: f32,
    pub size: f32,
    pub pixel_size: Option<f32>,
    pub z: f32,
}

fn random_range(min: f32, max: f32) -> f32 {
    min + (max - min) * fastrand::f32()
}

impl Particles {
    pub fn new(engine: &mut Engine, count: usize, texture: TextureId) -> Result<Self, String> {
        let mut sparks = Vec::with_capacity(count);
        for _ in 0..count {
            let id = engine.add_object(Primitive::Quad, texture, None)?;
            engine.object(id).visible = false;
            sparks.push(Spark { id, position: Vec2::ZERO, velocity: Vec2::ZERO, life: 0.0 });
        }
        Ok(Self { sparks, lifetime: 0.5, size: 0.1, pixel_size: None, z: 0.2 })
    }

    pub fn burst(&mut self, engine: &mut Engine, at: Vec2, count: usize, texture: TextureId, toward: Vec2) {
        let base_angle = toward.y.atan2(toward.x);
        for spark in self.sparks.iter_mut().filter(|spark| spark.life <= 0.0).take(count) {
            let angle = base_angle + random_range(-1.1, 1.1);
            spark.position = at;
            spark.velocity = Vec2::new(angle.cos(), angle.sin()) * random_range(2.0, 6.0);
            spark.life = self.lifetime * random_range(0.6, 1.0);
            engine.object(spark.id).texture = texture;
        }
    }

    pub fn update(&mut self, engine: &mut Engine, dt: f32) {
        for spark in &mut self.sparks {
            let object = engine.object(spark.id);
            if spark.life <= 0.0 {
                object.visible = false;
                continue;
            }
            spark.life -= dt;
            spark.velocity *= 1.0 - 4.0 * dt;
            spark.position += spark.velocity * dt;

            let size = if spark.life > self.lifetime * 0.4 { self.size } else { self.size / 2.0 };
            let position = match self.pixel_size {
                Some(pixel) => (spark.position / pixel).round() * pixel,
                None => spark.position,
            };
            object.visible = spark.life > 0.0;
            object.transform.position = position.extend(self.z);
            object.transform.scale = Vec3::new(size, size, 1.0);
        }
    }
}