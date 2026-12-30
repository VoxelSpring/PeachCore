use glam::Vec3;
use peach_core::{
    Ray,
    physics::{Body, Event, PhysicsWorld},
};

#[test]
fn falling_box_rests_on_floor_and_loses_sideways_speed() {
    let mut world = PhysicsWorld::default();
    let floor = world.add(Body::fixed(-Vec3::Y, Vec3::new(5., 1., 5.)));
    let id = world.add(Body::dynamic(Vec3::Y * 3., Vec3::splat(0.5), 2.));
    assert!(!world.impulse(floor, Vec3::X));
    assert!(world.impulse(id, Vec3::X * 4.));
    assert_eq!(world.body(id).unwrap().velocity(), Vec3::X * 2.);
    for _ in 0..120 {
        world.step();
        assert!(world.body(id).unwrap().position().y >= 0.49999);
    }
    let body = world.body(id).unwrap();
    assert!((body.position().y - 0.5).abs() < 0.0001);
    assert!(body.velocity().length() < 0.0001);
    assert!(body.collider().unwrap().min().y.abs() < 0.0001);
    assert_eq!(world.clipped_steps, 0);
}

#[test]
fn one_tick_can_cross_a_sensor_and_hit_a_thin_wall_but_not_a_sensor_beyond_it() {
    let mut world = PhysicsWorld::default();
    world.set_gravity(Vec3::ZERO);
    let shape = Vec3::new(0.001, 1., 1.);
    let front = world.add(Body::sensor(Vec3::X, shape));
    let wall = world.add(Body::fixed(Vec3::X * 2., shape));
    world.add(Body::sensor(Vec3::X * 3., shape));
    let ball = world.add(Body::dynamic(Vec3::ZERO, Vec3::splat(0.1), 1.));
    world.impulse(ball, Vec3::X * 300.);
    world.step();
    assert_eq!(
        world.events(),
        &[
            Event::Enter {
                sensor: front,
                body: ball
            },
            Event::Exit {
                sensor: front,
                body: ball
            },
            Event::Contact {
                a: wall,
                b: ball,
                normal: Vec3::X,
                impulse: 300.
            },
        ]
    );
    assert!((world.body(ball).unwrap().position().x - 1.899).abs() < 0.0001);
    world.step();
    assert!(world.events().is_empty());
}

#[test]
fn sensor_edges_and_removal_do_not_reuse_handles() {
    let mut world = PhysicsWorld::default();
    world.set_gravity(Vec3::ZERO);
    let sensor = world.add(Body::sensor(Vec3::ZERO, Vec3::ONE));
    assert!(world.body(sensor).unwrap().collider().is_none());
    let body = world.add(Body::dynamic(Vec3::ZERO, Vec3::splat(0.25), 1.));
    world.step();
    assert_eq!(world.events(), &[Event::Enter { sensor, body }]);
    world.step();
    assert!(world.events().is_empty());
    assert!(!world.impulse(body, Vec3::NAN));
    world.impulse(body, Vec3::Y * 90.);
    world.step();
    assert_eq!(world.events(), &[Event::Exit { sensor, body }]);
    let previous = world.remove(body).unwrap();
    assert_ne!(world.add(previous), body);
    assert!(!world.impulse(body, Vec3::Y));
    assert!(world.body(body).is_none());
}

#[test]
fn opposing_boxes_exchange_momentum_then_finish_the_remaining_time() {
    let mut world = PhysicsWorld::default();
    world.set_gravity(Vec3::ZERO);
    let particle = |p| Body::dynamic(p, Vec3::splat(0.5), 1.).with_material(1., 0.);
    let a = world.add(particle(-Vec3::X));
    let b = world.add(particle(Vec3::X));
    world.impulse(a, Vec3::X * 60.);
    world.impulse(b, -Vec3::X * 60.);
    world.step();
    assert_eq!(world.body(a).unwrap().velocity(), -Vec3::X * 60.);
    assert_eq!(world.body(b).unwrap().velocity(), Vec3::X * 60.);
    assert!((world.body(a).unwrap().position().x + 1.).abs() < 0.0001);
    assert!((world.body(b).unwrap().position().x - 1.).abs() < 0.0001);
}

#[test]
fn initial_penetration_is_corrected_in_inverse_mass_proportion() {
    let mut world = PhysicsWorld::default();
    world.set_gravity(Vec3::ZERO);
    let a = world.add(Body::dynamic(Vec3::ZERO, Vec3::ONE, 1.));
    let b = world.add(Body::dynamic(Vec3::X, Vec3::ONE, 3.));
    world.step();
    assert!((world.body(a).unwrap().position().x + 0.75).abs() < 0.0001);
    assert!((world.body(b).unwrap().position().x - 1.25).abs() < 0.0001);
    assert_eq!(world.clipped_steps, 0);
}

#[test]
fn projectile_can_push_a_crate_off_a_sight_line() {
    let mut world = PhysicsWorld::default();
    world.set_gravity(Vec3::ZERO);
    world.add(Body::sensor(Vec3::ZERO, Vec3::ONE));
    let backdrop = world.add(Body::fixed(Vec3::Z * 5., Vec3::ONE));
    let target = world.add(Body::dynamic(Vec3::Z * 2., Vec3::splat(0.25), 1.));
    let ray = Ray::new(Vec3::ZERO, Vec3::Z, 5.).unwrap();
    let (id, hit) = world.raycast(&ray).unwrap();
    assert_eq!(id, target);
    assert_eq!(hit.distance, 1.75);
    assert!(world.impulse(id, Vec3::X * 30.));
    world.step();
    assert_eq!(world.raycast(&ray).unwrap().0, backdrop);
}
