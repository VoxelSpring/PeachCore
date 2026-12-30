use glam::{Mat4, Vec3, Vec4};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub vertical_fov: f32,
}

impl Camera {
    pub fn direction(&self) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        let (p, h) = self.pitch.sin_cos();
        Vec3::new(s * h, p, -c * h)
    }

    /// Right-handed world, Y up, clip-space depth in [0, 1].
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let forward = self.direction();
        let right = Vec3::new(self.yaw.cos(), 0., self.yaw.sin());
        let up = right.cross(forward);
        let view_axis = |axis: Vec3| axis.extend(-self.eye.dot(axis));
        let view = Mat4::from_rows(
            view_axis(right),
            view_axis(up),
            view_axis(-forward),
            Vec4::W,
        );
        let focal = 1.0 / (self.vertical_fov * 0.5).tan();
        let (near, far) = (0.05, 400.0);
        let depth = far / (near - far);
        Mat4::from_cols(
            Vec4::X * (focal / aspect),
            Vec4::Y * focal,
            Vec4::new(0., 0., depth, -1.),
            Vec4::Z * (near * depth),
        ) * view
    }

    pub fn interpolate(self, next: Self, alpha: f32) -> Self {
        let delta = next.yaw - self.yaw;
        Self {
            eye: self.eye.lerp(next.eye, alpha),
            yaw: self.yaw + delta.sin().atan2(delta.cos()) * alpha,
            pitch: self.pitch + (next.pitch - self.pitch) * alpha,
            vertical_fov: next.vertical_fov,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Ray {
    origin: Vec3,
    direction: Vec3,
    limit: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

impl Ray {
    pub fn new(origin: Vec3, direction: Vec3, limit: f32) -> Option<Self> {
        if !origin.is_finite() || !limit.is_finite() || limit < 0.0 {
            return None;
        }
        Some(Self {
            origin,
            direction: direction.try_normalize()?,
            limit,
        })
    }

    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// Unit direction, so distances along the ray are measured in meters.
    pub fn direction(&self) -> Vec3 {
        self.direction
    }

    /// Inclusive maximum hit distance in meters.
    pub fn limit(&self) -> f32 {
        self.limit
    }

    /// Closed slab intersection. Inside hits have zero distance and zero normal.
    pub fn hit_box(&self, min: Vec3, max: Vec3) -> Option<Hit> {
        if !min.is_finite() || !max.is_finite() || !min.cmple(max).all() {
            return None;
        }
        let mut near = 0.0;
        let mut far = self.limit;
        let mut normal = Vec3::ZERO;
        for axis in 0..3 {
            let o = self.origin[axis];
            let d = self.direction[axis];
            if d == 0.0 {
                if o < min[axis] || o > max[axis] {
                    return None;
                }
                continue;
            }
            let a = (min[axis] - o) / d;
            let b = (max[axis] - o) / d;
            if a.min(b) > near {
                near = a.min(b);
                normal = Vec3::ZERO;
                normal[axis] = -d.signum();
            }
            far = far.min(a.max(b));
            if near > far {
                return None;
            }
        }
        Some(Hit {
            distance: near,
            point: self.origin + self.direction * near,
            normal,
        })
    }
}
