use glam::*;

pub struct Transform{
    pub position: Vec3, 
    pub rotation: Quat, 
    pub scale: Vec3
}
impl Transform {
    pub fn new() -> Transform {
        Transform { position: Vec3 { x: 0.0, y: 0.0, z: 0.0 }, rotation: Quat::IDENTITY, scale: Vec3 { x: 1.0, y: 1.0, z: 1.0 } }
    }
    pub fn to_mat4(&self) -> Mat4{
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }
}
