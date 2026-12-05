use glam::{Vec3, Vec4};

use crate::geometry::{model, Mesh, Primitive, Vertex};
use crate::gl::{ShaderProgram, Texture};
use super::{LightKind, Material, MaterialPreset, Shading, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShaderId(pub(crate) usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(pub(crate) usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectId(pub(crate) usize);

pub enum MeshSource<'p> {
    Primitive(Primitive),
    Model(&'p str),
    Custom(Vec<Vertex>, Vec<u32>),
}

impl From<(Vec<Vertex>, Vec<u32>)> for MeshSource<'static> {
    fn from((vertices, indices): (Vec<Vertex>, Vec<u32>)) -> Self {
        MeshSource::Custom(vertices, indices)
    }
}

impl From<Primitive> for MeshSource<'static> {
    fn from(primitive: Primitive) -> Self {
        MeshSource::Primitive(primitive)
    }
}

impl<'p> From<&'p str> for MeshSource<'p> {
    fn from(path: &'p str) -> Self {
        MeshSource::Model(path)
    }
}

pub struct Object {
    mesh: Mesh,
    pub shader: ShaderId,
    pub texture: TextureId,
    pub transform: Transform,
    pub visible: bool,
    pub light: bool,
    pub light_range: f32,
    pub light_kind: LightKind,
    /// For lights: whether this light casts shadows (needs `render.shadows`, which is on by default).
    /// Up to 4 directional/spot lights and 3 point lights can have shadows at once.
    pub light_shadows: bool,
    /// Whether this object blocks light from shadow-casting lights.
    pub cast_shadows: bool,
    pub color: Vec4,
    pub material: Material,
}
impl Object {
    pub fn new(
        source: MeshSource<'_>,
        shader: ShaderId,
        texture: TextureId,
        transform: Option<Transform>,
        color: Option<Vec4>
    ) -> Result<Self, String> {
        let mesh = match source {
            MeshSource::Primitive(primitive) => {
                let (vertices, indices) = primitive.geometry();
                Mesh::new(&vertices, &indices)?
            }
            MeshSource::Model(path) => {
                let (vertices, indices) = model::load_obj(path)?;
                Mesh::new(&vertices, &indices)?
            }
            MeshSource::Custom(vertices, indices) => Mesh::new(&vertices, &indices)?,
        };

        let transform = transform.unwrap_or_else(Transform::new);

        Ok(Self {
            mesh,
            shader,
            texture,
            transform,
            visible: true,
            light: false,
            light_range: f32::INFINITY,
            light_kind: LightKind::Point,
            light_shadows: false,
            cast_shadows: true,
            color: color.unwrap_or(Vec4::ONE),
            material: Material::default(),
        })
    }

    /// Sets the color (diffuse) and material to one of the classic presets.
    /// Keeps any specular/emission maps already set.
    pub fn set_material_preset(&mut self, preset: MaterialPreset) {
        let (ambient, diffuse, specular, shininess) = preset.values();
        self.color = Vec3::from(diffuse).extend(self.color.w);
        self.material.shading = Shading::Phong;
        self.material.ambient = Some(Vec3::from(ambient));
        self.material.specular = Vec3::from(specular);
        self.material.shininess = shininess * 128.0;
    }

    /// True for meshless objects such as lights made with `Engine::add_light`.
    pub fn has_mesh(&self) -> bool {
        !self.mesh.is_empty()
    }

    pub fn draw(&self, shader: &ShaderProgram, texture: &Texture) {
        shader.use_program();
        shader.set(c"model", self.transform.to_mat4());
        shader.set(c"color", self.color);
        texture.bind_to(0); //unit 0, which the_texture reads from
        self.mesh.draw();
    }
}
