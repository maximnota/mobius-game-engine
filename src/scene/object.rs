use std::rc::Rc;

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

/// A mesh made once with `Engine::add_mesh` that any number of objects can use. Objects that
/// share a mesh (and texture and material) are drawn together in one go, which is much faster.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(pub(crate) usize);

pub enum MeshSource<'p> {
    Primitive(Primitive),
    Model(&'p str),
    Custom(Vec<Vertex>, Vec<u32>),
    /// One from `Engine::add_mesh`.
    Shared(MeshId),
}

impl From<MeshId> for MeshSource<'static> {
    fn from(id: MeshId) -> Self {
        MeshSource::Shared(id)
    }
}

impl Mesh {
    /// Makes the mesh for a primitive, model file or custom vertices (not a shared one).
    pub(crate) fn from_source(source: MeshSource<'_>) -> Result<Mesh, String> {
        match source {
            MeshSource::Primitive(primitive) => {
                let (vertices, indices) = primitive.geometry();
                Mesh::new(&vertices, &indices)
            }
            MeshSource::Model(path) => {
                let (vertices, indices) = model::load_obj(path)?;
                Mesh::new(&vertices, &indices)
            }
            MeshSource::Custom(vertices, indices) => Mesh::new(&vertices, &indices),
            MeshSource::Shared(_) => Err("A shared mesh needs the engine: use Engine::add_object".into()),
        }
    }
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
    mesh: Rc<Mesh>,
    pub shader: ShaderId,
    pub texture: TextureId,
    pub transform: Transform,
    pub visible: bool,
    pub light: bool,
    pub light_range: f32,
    /// A light that's a glowing panel: from its middle to its edge, across and along (both lit
    /// from all over it, not from one point).
    pub light_panel: Option<(Vec3, Vec3)>,
    pub light_kind: LightKind,
    /// For lights: whether this light casts shadows (needs `render.shadows`, which is on by default).
    /// Up to 4 directional/spot lights and 3 point lights can have shadows at once.
    pub light_shadows: bool,
    /// Whether this object blocks light from shadow-casting lights.
    pub cast_shadows: bool,
    /// A picture lying on a surface (just off it, facing out). Decals are blended into the
    /// surface's colour before it's lit, rather than lit again on top of it.
    pub decal: bool,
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
        let mesh = Rc::new(Mesh::from_source(source)?);
        Ok(Self::with_mesh(mesh, shader, texture, transform, color))
    }

    pub(crate) fn with_mesh(mesh: Rc<Mesh>, shader: ShaderId, texture: TextureId, transform: Option<Transform>, color: Option<Vec4>) -> Self {
        let transform = transform.unwrap_or_else(Transform::new);
        Self {
            mesh,
            shader,
            texture,
            transform,
            visible: true,
            light: false,
            light_range: f32::INFINITY,
            light_panel: None,
            light_kind: LightKind::Point,
            light_shadows: false,
            cast_shadows: true,
            decal: false,
            color: color.unwrap_or(Vec4::ONE),
            material: Material::default(),
        }
    }

    /// Uses `new` if it's using `old` now (see `Engine::update_mesh`).
    pub(crate) fn swap_mesh(&mut self, old: &Rc<Mesh>, new: &Rc<Mesh>) {
        if Rc::ptr_eq(&self.mesh, old) {
            self.mesh = new.clone();
        }
    }

    pub(crate) fn mesh(&self) -> &Rc<Mesh> {
        &self.mesh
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

    /// A sphere around the object where it is now (centre, radius), for skipping what's off screen.
    pub fn bounding_sphere(&self) -> (Vec3, f32) {
        let (lo, hi) = self.mesh.bounds();
        let t = &self.transform;
        let centre = t.to_mat4().transform_point3((lo + hi) * 0.5);
        let radius = ((hi - lo) * 0.5 * t.scale.abs()).length();
        (centre, radius)
    }

    /// How far a point is from the box the object fills (0 inside it).
    pub fn distance_to(&self, point: Vec3) -> f32 {
        let (lo, hi) = self.mesh.bounds();
        let t = &self.transform;
        let local = t.rotation.inverse() * (point - t.position);
        let (a, b) = (lo * t.scale, hi * t.scale);
        local.distance(local.clamp(a.min(b), a.max(b)))
    }

    /// Partly see-through (colour alpha under 1): drawn after everything solid, blended over it.
    /// A texture's own alpha alone only cuts holes (like leaves), it doesn't blend.
    pub fn see_through(&self) -> bool {
        self.color.w < 0.999
    }

    /// True for meshless objects such as lights made with `Engine::add_light`.
    pub fn has_mesh(&self) -> bool {
        !self.mesh.is_empty()
    }

    pub fn draw(&self, shader: &ShaderProgram, texture: &Texture) {
        shader.use_program();
        shader.set(c"instanced", false);
        shader.set(c"model", self.transform.to_mat4());
        shader.set(c"color", self.color);
        texture.bind_to(0); //unit 0, which the_texture reads from
        self.mesh.draw();
    }
}
