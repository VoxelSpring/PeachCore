use glam::{Vec2, Vec3};
use peach_core::{
    Ray,
    character::{Character, Collider, EYE_HEIGHT, HEIGHT, RADIUS, sweep_capsule},
};

fn ground() -> Collider {
    Collider::aabb(Vec3::new(-20., -1., -20.), Vec3::new(20., 0., 20.))
}

fn platform(height: f32) -> Collider {
    Collider::aabb(Vec3::new(1., 0., -2.), Vec3::new(8., height, 2.))
}

fn walk(player: &mut Character, solids: &[Collider], input: Vec2, count: u32) {
    for _ in 0..count {
        player.step(input, 0., false, solids);
        for solid in solids {
            assert!(!solid.overlaps(player.feet), "{player:?} inside {solid:?}");
        }
        assert!(player.velocity.with_y(0.).length() <= 4.20001);
    }
}

#[test]
fn yaw_and_diagonal_input_respect_speed_and_ground_braking() {
    let mut player = Character::new(Vec3::ZERO);
    assert_eq!(player.eye(), Vec3::Y * EYE_HEIGHT);
    player.step(Vec2::Y, std::f32::consts::FRAC_PI_2, false, &[ground()]);
    assert!((player.velocity - Vec3::X * (28. / 60.)).length() < 0.00001);
    walk(&mut player, &[ground()], Vec2::ONE, 60);
    assert!((player.velocity.length() - 4.2).abs() < 0.00001);
    assert!(player.feet.x > 2. && player.feet.z < -2.);
    walk(&mut player, &[ground()], Vec2::ZERO, 7);
    assert!(player.velocity.length() < 0.00001);
}

#[test]
fn the_capsule_rounds_corners_and_only_rejects_volume_overlap() {
    let block = Collider::aabb(Vec3::ZERO, Vec3::ONE);
    assert!(!block.overlaps(Vec3::Y));
    assert!(!block.overlaps(-Vec3::Y * HEIGHT));
    assert!(!block.overlaps(-Vec3::X * RADIUS));
    assert!(block.overlaps(-Vec3::X * (RADIUS - 0.001)));
    assert!(!block.overlaps(Vec3::new(-0.25, 0., -0.25)));
    assert!(block.overlaps(Vec3::new(-0.2, 0., -0.2)));
    let diagonal = (Vec3::X + Vec3::Z).normalize();
    let corner = sweep_capsule(-diagonal, diagonal * 2., &[block]).unwrap();
    assert!((corner.distance - (1. - RADIUS)).abs() < 0.00001);
    assert!((corner.normal + diagonal).length() < 0.00001);
}

#[test]
fn thin_wall_stops_a_long_sweep_and_allows_sliding_and_retreat() {
    let wall = Collider::aabb(Vec3::new(1., 0., -10.), Vec3::new(1.001, 3., 10.));
    let hit = sweep_capsule(Vec3::ZERO, Vec3::X * 20., &[ground(), wall]).unwrap();
    assert!((hit.distance - (1. - RADIUS)).abs() < 0.00001);
    assert_eq!(hit.normal, -Vec3::X);
    let mut player = Character::new(Vec3::ZERO);
    walk(&mut player, &[wall, ground()], Vec2::ONE, 60);
    assert!((0.67..0.681).contains(&player.feet.x));
    assert!(player.feet.z < -2.);
    walk(&mut player, &[wall, ground()], -Vec2::X, 30);
    assert!(player.feet.x < 0.);
    assert_eq!(player.blocked_steps, 0);
}

#[test]
fn low_steps_need_a_walkable_landing_and_headroom() {
    for height in [0.2, 0.35] {
        let mut player = Character::new(Vec3::ZERO);
        walk(&mut player, &[ground(), platform(height)], Vec2::X, 40);
        assert!(player.feet.x > 1.5 && player.grounded, "{player:?}");
        assert!((player.feet.y - height).abs() < 0.00001);
    }
    let ceiling = Collider::aabb(Vec3::new(-1., 1.9, -2.), Vec3::new(2., 2., 2.));
    let mut player = Character::new(Vec3::ZERO);
    walk(
        &mut player,
        &[ground(), platform(0.2), ceiling],
        Vec2::X,
        40,
    );
    assert!(player.feet.x < 0.71 && player.grounded);
    assert!(player.feet.y.abs() < 0.00001);
}

#[test]
fn slow_movement_can_pause_on_a_step_lip_and_resume() {
    let mut player = Character::new(Vec3::ZERO);
    let level = [ground(), platform(0.35)];
    let slow = Vec2::X * 0.08;
    walk(&mut player, &level, slow, 137);
    assert!(player.feet.y > 0. && player.feet.y < 0.35);
    walk(&mut player, &level, Vec2::ZERO, 30);
    assert!(player.grounded && player.velocity.y == 0.);
    walk(&mut player, &level, slow, 80);
    assert!(player.feet.x > 1. && player.grounded);
    assert_eq!(player.blocked_steps, 0);
}

#[test]
fn falling_onto_a_steep_face_slides_to_the_floor() {
    let ramp = Collider::ramp(
        Vec3::new(1., 0., -1.),
        Vec3::new(5., 4. * 50.0_f32.to_radians().tan(), 1.),
        Vec3::X,
    );
    let mut player = Character::new(Vec3::new(2., 3., 0.));
    walk(&mut player, &[ground(), ramp], Vec2::ZERO, 120);
    assert!(player.grounded && player.feet.x < 1.);
    assert!(player.feet.y.abs() < 0.00001);
}

#[test]
fn walking_cannot_climb_a_high_platform_but_jumping_can() {
    let mut player = Character::new(Vec3::ZERO);
    let level = [ground(), platform(0.8)];
    walk(&mut player, &level, Vec2::X, 35);
    assert!(player.feet.x < 0.69 && player.grounded);
    player.step(Vec2::X, 0., true, &level);
    assert!(!player.grounded);
    assert!((player.velocity.y - (7. - 20. / 60.)).abs() < 0.00001);
    let first = player.velocity.y;
    player.step(Vec2::X, 0., true, &level);
    assert!(player.velocity.y < first);
    walk(&mut player, &level, Vec2::X, 60);
    assert!(player.feet.x > 1. && player.grounded, "{player:?}");
    assert!((player.feet.y - 0.8).abs() < 0.00001);
}

#[test]
fn low_ceiling_cancels_upward_velocity_and_landing_does_not_repeat_jump() {
    let ceiling = Collider::aabb(Vec3::new(-2., 2., -2.), Vec3::new(2., 3., 2.));
    let level = [ground(), ceiling];
    let mut player = Character::new(Vec3::ZERO);
    player.step(Vec2::ZERO, 0., true, &level);
    player.step(Vec2::ZERO, 0., false, &level);
    assert!(player.feet.y > 0.19 && player.feet.y + HEIGHT <= 2.);
    assert_eq!(player.velocity.y, 0.);
    assert!(!player.grounded);
    walk(&mut player, &level, Vec2::ZERO, 60);
    assert!(player.grounded && player.feet.y.abs() < 0.00001);
}

#[test]
fn ramp_geometry_is_shared_by_rays_and_capsules_for_all_orientations() {
    for uphill in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
        let ramp = Collider::ramp(Vec3::new(-1., 0., -1.), Vec3::new(1., 1., 1.), uphill);
        let origin = Vec3::Y * 2. - uphill * 0.5;
        let hit = ramp
            .raycast(&Ray::new(origin, -Vec3::Y, 3.).unwrap())
            .unwrap();
        assert!((hit.point.y - 0.25).abs() < 0.00001);
        assert!((hit.normal - (Vec3::Y * 2. - uphill).normalize()).length() < 0.00001);
        let contact = sweep_capsule(origin, -Vec3::Y * 3., &[ramp]).unwrap();
        assert!((contact.normal - hit.normal).length() < 0.00001);
        assert!(contact.distance < hit.distance);
        let short = Ray::new(origin, -Vec3::Y, 1.7).unwrap();
        assert!(ramp.raycast(&short).is_none());
    }
}

#[test]
fn walkable_ramps_hold_at_rest_and_steep_ramps_block_uphill_motion() {
    for degrees in [30.0_f32, 45., 50.] {
        let ramp = Collider::ramp(
            Vec3::new(1., 0., -1.),
            Vec3::new(5., 4. * degrees.to_radians().tan(), 1.),
            Vec3::X,
        );
        let level = [ground(), ramp];
        let mut player = Character::new(Vec3::ZERO);
        walk(&mut player, &level, Vec2::X, 45);
        if degrees <= 45. {
            assert!(player.feet.x > 2. && player.feet.y > 0.5, "{player:?}");
            walk(&mut player, &level, Vec2::ZERO, 10);
            let stopped = player.feet;
            walk(&mut player, &level, Vec2::ZERO, 30);
            assert!(player.grounded && player.feet.distance(stopped) < 0.0001);
            walk(&mut player, &level, -Vec2::X, 60);
            assert!(player.grounded && player.feet.y.abs() < 0.00001);
        } else {
            assert!(player.feet.x < 1. && player.feet.y.abs() < 0.00001);
        }
    }
}
