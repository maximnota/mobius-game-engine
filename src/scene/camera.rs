use glam::*;

pub struct Camera {
    pub position: Vec3,
    pub front: Vec3,
    pub up: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
    pub sensitivity: f32,
    pub fov: f32,
    pub orthographic: Option<f32>,
    pub orthographic_min_width: Option<f32>,
}

impl Camera {
    pub fn new(position: Vec3) -> Camera {
        Camera {
            position,
            front: Vec3::new(0.0, 0.0, -1.0),
            up: Vec3::Y,
            yaw: -90.0,
            pitch: 0.0,
            speed: 2.5,
            sensitivity: 0.1,
            fov: 45.0,
            orthographic: None,
            orthographic_min_width: None,
        }
    }

    pub fn view_matrix(&self) -> Mat4{
        glam::camera::rh::view::look_at_mat4(self.position, self.position + self.front, self.up)
    }

    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        match self.orthographic {
            Some(height) => {
                let min_width = self.orthographic_min_width.unwrap_or(0.0);
                let half_height = (height / 2.0).max(min_width / 2.0 / aspect);
                let half_width = half_height * aspect;
                camera::rh::proj::opengl::orthographic(-half_width, half_width, -half_height, half_height, 0.1, 100.0)
            }
            None => camera::rh::proj::opengl::perspective(self.fov.to_radians(), aspect, 0.1, 100.0),
        }
    }

    pub fn update_front(&mut self) {
        let yaw = self.yaw.to_radians();
        let pitch = self.pitch.to_radians();
        self.front = Vec3::new(
            yaw.cos() * pitch.cos(),
            pitch.sin(),
            yaw.sin() * pitch.cos(),
        ).normalize();
    }
}
