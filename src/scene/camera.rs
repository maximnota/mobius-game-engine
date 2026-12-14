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
    /// Nothing closer than `near` or farther than `far` is drawn. A bigger range shows more of
    /// a large world, but makes depth less precise far away (distant surfaces can flicker).
    pub near: f32,
    pub far: f32,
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
            near: 0.1,
            far: 1000.0,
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
                camera::rh::proj::opengl::orthographic(-half_width, half_width, -half_height, half_height, self.near, self.far)
            }
            None => camera::rh::proj::opengl::perspective(self.fov.to_radians(), aspect, self.near, self.far),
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

/// What a camera can see: six planes, each facing inwards.
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    /// From a camera's `projection * view` matrix.
    pub fn from_matrix(m: Mat4) -> Self {
        let rows = [m.row(0), m.row(1), m.row(2), m.row(3)];
        let planes = [
            rows[3] + rows[0],
            rows[3] - rows[0],
            rows[3] + rows[1],
            rows[3] - rows[1],
            rows[3] + rows[2],
            rows[3] - rows[2],
        ]
        .map(|p| p / p.truncate().length().max(1e-12));
        Self { planes }
    }

    /// Whether any of the sphere might be visible.
    pub fn sees_sphere(&self, centre: Vec3, radius: f32) -> bool {
        self.planes.iter().all(|p| p.truncate().dot(centre) + p.w >= -radius)
    }

    /// Like `sees_sphere`, but anything in front of the near plane counts too.
    pub fn sees_sphere_ignoring_near(&self, centre: Vec3, radius: f32) -> bool {
        self.planes.iter().enumerate().all(|(i, p)| i == 4 || p.truncate().dot(centre) + p.w >= -radius)
    }
}
