use glam::Vec3;

/// What kind of light an object gives off when `light` is on (LearnOpenGL: Light casters).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightKind {
    /// Shines in every direction from the object's position and fades out over `light_range`.
    Point,
    /// Like the sun: parallel rays going `direction`, same strength everywhere.
    /// The object's position doesn't matter.
    Directional { direction: Vec3 },
    /// A cone from the object's position pointing along `direction` (a flashlight).
    /// Full strength inside `inner_angle`, fading to nothing at `outer_angle` (both in degrees,
    /// measured from the centre of the cone).
    Spot { direction: Vec3, inner_angle: f32, outer_angle: f32 },
}
