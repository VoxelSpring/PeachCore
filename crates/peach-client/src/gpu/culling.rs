//! Conservative bounds tests in WebGPU clip space: -w <= x,y <= w, 0 <= z <= w.
use glam::{Mat4, Vec3, Vec4};

pub(super) struct Frustum([Vec4; 6]);

impl Frustum {
    pub fn new(matrix: [f32; 16]) -> Self {
        let matrix = Mat4::from_cols_array(&matrix);
        let [x, y, z, w] = std::array::from_fn(|i| matrix.row(i));
        Self([w + x, w - x, w + y, w - y, z, w - z].map(|plane| {
            let length = plane.truncate().length();
            if length > 0. && length.is_finite() {
                plane / length
            } else {
                plane
            }
        }))
    }

    pub fn intersects(&self, min: Vec3, max: Vec3) -> bool {
        self.0.iter().all(|plane| {
            let normal = plane.truncate();
            let corner = Vec3::select(normal.cmpge(Vec3::ZERO), max, min);
            let distance = normal.dot(corner) + plane.w;
            // Keep touching boxes and tolerate cancellation at large coordinates.
            // Non-finite arithmetic must never hide potentially visible geometry.
            let margin = 1e-5 * (normal.abs().dot(corner.abs()) + plane.w.abs() + 1.);
            !distance.is_finite() || distance >= -margin
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peach_core::Camera;

    #[test]
    fn clip_planes_keep_touching_crossing_and_enclosing_boxes() {
        let frustum = Frustum::new(Mat4::IDENTITY.to_cols_array());
        assert!(frustum.intersects(Vec3::splat(-2.), Vec3::splat(2.)));
        assert!(frustum.intersects(Vec3::new(-1., -1., 0.), Vec3::ONE));
        assert!(frustum.intersects(Vec3::new(-2., 0., 0.), Vec3::new(-1., 1., 1.)));
        assert!(frustum.intersects(Vec3::new(1., 0., 0.), Vec3::new(2., 1., 1.)));
        for center in [
            Vec3::new(-2., 0., 0.5),
            Vec3::new(2., 0., 0.5),
            Vec3::new(0., -2., 0.5),
            Vec3::new(0., 2., 0.5),
            Vec3::new(0., 0., -1.),
            Vec3::new(0., 0., 2.),
        ] {
            assert!(!frustum.intersects(center - Vec3::splat(0.1), center + Vec3::splat(0.1)));
        }
    }

    #[test]
    fn perspective_handles_behind_near_far_and_translated_bounds() {
        let camera = Camera {
            eye: Vec3::new(10., 2., 4.),
            yaw: 0.,
            pitch: 0.,
            vertical_fov: 1.,
        };
        let frustum = Frustum::new(camera.view_projection(1.).to_cols_array());
        for offset in [Vec3::new(0., 0., -5.), Vec3::new(0., 0., -0.05)] {
            let center = camera.eye + offset;
            assert!(frustum.intersects(center - Vec3::splat(0.01), center + Vec3::splat(0.01)));
        }
        for offset in [Vec3::Z, Vec3::new(0., 0., -401.), Vec3::new(10., 0., -5.)] {
            let center = camera.eye + offset;
            assert!(!frustum.intersects(center - Vec3::splat(0.01), center + Vec3::splat(0.01)));
        }
        assert!(!frustum.intersects(Vec3::ZERO, Vec3::ONE));
    }

    #[test]
    fn shadow_frustum_retains_casters_outside_the_camera() {
        let camera = Camera {
            eye: Vec3::new(0., 2., 5.),
            yaw: 0.,
            pitch: -0.35,
            vertical_fov: 1.06,
        };
        let center = super::super::passes::SUN * (8. / super::super::passes::SUN.y);
        let min = center - Vec3::splat(0.6);
        let max = center + Vec3::splat(0.6);
        assert!(
            !Frustum::new(camera.view_projection(1280. / 720.).to_cols_array())
                .intersects(min, max)
        );
        for span in [16., 64.] {
            assert!(
                Frustum::new(super::super::passes::light_matrix(camera.eye, span))
                    .intersects(min, max)
            );
        }
    }
}
