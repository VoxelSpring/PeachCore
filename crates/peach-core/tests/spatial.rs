use glam::Vec3;
use peach_core::{Camera, Ray};
use std::f32::consts::{FRAC_PI_2, PI};

fn camera(eye: Vec3, yaw: f32, pitch: f32) -> Camera {
    Camera {
        eye,
        yaw,
        pitch,
        vertical_fov: 1.0,
    }
}

#[test]
fn near_and_far_planes_map_to_zero_and_one_depth() {
    for aspect in [0.5, 1.0, 16.0 / 9.0, 20.0 / 9.0] {
        let projection = camera(Vec3::ZERO, 0.0, 0.0).view_projection(aspect);
        for (distance, depth) in [(0.05, 0.0), (400.0, 1.0)] {
            let clip = projection * Vec3::new(0.0, 0.0, -distance).extend(1.0);
            assert!((clip.w - distance).abs() < 0.000001);
            let ndc = clip.truncate() / clip.w;
            assert_eq!(ndc.x, 0.0);
            assert_eq!(ndc.y, 0.0);
            assert!((ndc.z - depth).abs() < 0.000001, "{ndc:?}");
        }
        assert!(projection.project_point3(Vec3::new(0.0, 0.0, -0.025)).z < 0.0);
        assert!(projection.project_point3(Vec3::new(0.0, 0.0, -800.0)).z > 1.0);
        let behind = projection * Vec3::Z.extend(1.0);
        assert!(behind.w < 0.0);
    }
}

#[test]
fn rotated_translated_and_vertical_cameras_keep_forward_points_centered() {
    for eye in [Vec3::ZERO, Vec3::new(2.0, 3.0, 4.0)] {
        for yaw in [0.0, 0.53, FRAC_PI_2, PI, -FRAC_PI_2] {
            for pitch in [-FRAC_PI_2, -0.2, 0.0, 0.7, FRAC_PI_2] {
                let camera = camera(eye, yaw, pitch);
                let forward = camera.direction();
                assert!((forward.length() - 1.0).abs() < 0.000001);
                for aspect in [0.5, 16.0 / 9.0, 20.0 / 9.0] {
                    let projection = camera.view_projection(aspect);
                    let clip = projection * (eye + forward * 12.0).extend(1.0);
                    assert!((clip.w - 12.0).abs() < 0.00001);
                    let ndc = clip.truncate() / clip.w;
                    assert!(ndc.truncate().length() < 0.00001, "{ndc:?}");
                    assert!((0.0..1.0).contains(&ndc.z), "{ndc:?}");
                }
            }
        }
    }
}

#[test]
fn frustum_edges_preserve_vertical_fov_and_camera_orientation() {
    let camera = camera(Vec3::new(2.0, 3.0, 4.0), 0.53, -0.2);
    let forward = camera.direction();
    let right = Vec3::new(camera.yaw.cos(), 0.0, camera.yaw.sin());
    let up = right.cross(forward);
    let distance = 12.0;
    let half_height = distance * (camera.vertical_fov * 0.5).tan();
    for aspect in [0.5, 1.0, 16.0 / 9.0, 20.0 / 9.0] {
        let projection = camera.view_projection(aspect);
        for x in [-1.0, 0.0, 1.0] {
            for y in [-1.0, 0.0, 1.0] {
                let point = camera.eye
                    + forward * distance
                    + right * (half_height * aspect * x)
                    + up * (half_height * y);
                let ndc = projection.project_point3(point);
                assert!((ndc.x - x).abs() < 0.00001, "{ndc:?}");
                assert!((ndc.y - y).abs() < 0.00001, "{ndc:?}");
                assert!((0.0..1.0).contains(&ndc.z));
            }
        }
    }
}

#[test]
fn camera_interpolation_takes_the_short_path_across_yaw_wrap() {
    let previous = camera(Vec3::ZERO, 179.0_f32.to_radians(), -0.4);
    let mut next = camera(Vec3::new(2.0, 4.0, 6.0), -179.0_f32.to_radians(), 0.4);
    next.vertical_fov = 1.2;
    let middle = previous.interpolate(next, 0.5);
    assert_eq!(middle.eye, Vec3::new(1.0, 2.0, 3.0));
    assert!(middle.pitch.abs() < 0.000001);
    assert!((middle.yaw - PI).abs() < 0.000001);
    assert_eq!(middle.vertical_fov, next.vertical_fov);
    assert!((middle.direction() - Vec3::Z).length() < 0.000001);
    assert_eq!(previous.interpolate(next, 0.0).eye, previous.eye);
    assert_eq!(previous.interpolate(next, 1.0).eye, next.eye);
}

#[test]
fn ray_accessors_expose_normalized_metric_parameters() {
    let origin = Vec3::new(-2.0, 3.0, 4.0);
    let ray = Ray::new(origin, Vec3::new(0.0, 3.0, 4.0), 12.0).unwrap();
    assert_eq!(ray.origin(), origin);
    assert!((ray.direction() - Vec3::new(0.0, 0.6, 0.8)).length() < 0.000001);
    assert!((ray.direction().length() - 1.0).abs() < 0.000001);
    assert_eq!(ray.limit(), 12.0);
}

#[test]
fn ray_rejects_invalid_parameters_and_box_bounds() {
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in 0..3 {
            let mut vector = Vec3::ONE;
            vector[axis] = invalid;
            assert!(Ray::new(vector, Vec3::X, 1.0).is_none());
            assert!(Ray::new(Vec3::ZERO, vector, 1.0).is_none());
            let ray = Ray::new(Vec3::ZERO, Vec3::X, 1.0).unwrap();
            assert!(ray.hit_box(vector, Vec3::splat(2.0)).is_none());
            assert!(ray.hit_box(-Vec3::ONE, vector).is_none());
        }
        assert!(Ray::new(Vec3::ZERO, Vec3::X, invalid).is_none());
    }
    assert!(Ray::new(Vec3::ZERO, Vec3::ZERO, 1.0).is_none());
    assert!(Ray::new(Vec3::ZERO, Vec3::X, -1.0).is_none());
    let ray = Ray::new(Vec3::ZERO, Vec3::X, 10.0).unwrap();
    for axis in 0..3 {
        let mut min = -Vec3::ONE;
        min[axis] = 2.0;
        assert!(ray.hit_box(min, Vec3::ONE).is_none());
    }
}

#[test]
fn rays_hit_closed_faces_edges_corners_and_degenerate_boxes() {
    for axis in 0..3 {
        for sign in [-1.0, 1.0] {
            let mut origin = Vec3::ZERO;
            let mut direction = Vec3::ZERO;
            origin[axis] = sign * 3.0;
            direction[axis] = -sign * 2.0;
            let ray = Ray::new(origin, direction, 2.0).unwrap();
            let hit = ray.hit_box(-Vec3::ONE, Vec3::ONE).unwrap();
            let mut normal = Vec3::ZERO;
            normal[axis] = sign;
            assert_eq!(hit.distance, 2.0);
            assert_eq!(hit.point, normal);
            assert_eq!(hit.normal, normal);
            let short = Ray::new(origin, direction, 1.999).unwrap();
            assert!(short.hit_box(-Vec3::ONE, Vec3::ONE).is_none());
            let away = Ray::new(origin, -direction, 10.0).unwrap();
            assert!(away.hit_box(-Vec3::ONE, Vec3::ONE).is_none());
        }
    }
    for origin in [Vec3::new(-3.0, 1.0, 0.0), Vec3::new(-3.0, 1.0, 1.0)] {
        let ray = Ray::new(origin, Vec3::new(1.0, -0.0, 0.0), 2.0).unwrap();
        let hit = ray.hit_box(-Vec3::ONE, Vec3::ONE).unwrap();
        assert_eq!(hit.distance, 2.0);
        assert_eq!(hit.normal, -Vec3::X);
        assert_eq!(hit.point, origin + Vec3::X * 2.0);
    }
    let ray = Ray::new(Vec3::ZERO, Vec3::X, 1.0).unwrap();
    let point = ray.hit_box(Vec3::X, Vec3::X).unwrap();
    assert_eq!(point.distance, 1.0);
    assert_eq!(point.point, Vec3::X);
    assert_eq!(point.normal, -Vec3::X);
}

#[test]
fn zero_length_rays_only_hit_boxes_containing_the_origin() {
    for origin in [Vec3::ZERO, Vec3::X, Vec3::ONE] {
        for direction in [Vec3::X, -Vec3::X, Vec3::ONE] {
            let ray = Ray::new(origin, direction, 0.0).unwrap();
            let hit = ray.hit_box(-Vec3::ONE, Vec3::ONE).unwrap();
            assert_eq!(hit.distance, 0.0);
            assert_eq!(hit.point, origin);
            assert_eq!(hit.normal, Vec3::ZERO);
            assert!(ray.hit_box(Vec3::splat(2.0), Vec3::splat(3.0)).is_none());
        }
    }
}
