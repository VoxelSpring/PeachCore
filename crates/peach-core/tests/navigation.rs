use glam::Vec3;
use peach_core::{
    character::Collider,
    navigation::NavGrid,
    physics::{Body, PhysicsWorld},
};

#[test]
fn route_avoids_expensive_ground_then_replans_after_a_door_is_closed() {
    let mut grid = NavGrid::new(3, 3);
    let route = |grid: &NavGrid| grid.path([0, 1], [2, 1]);
    let direct = vec![[0, 1], [1, 1], [2, 1]];
    assert_eq!(route(&grid), Some(direct.clone()));
    grid.set_cost([1, 1], 9);
    // Equally cheap detours, deterministic smaller row first.
    let north = vec![[0, 1], [0, 0], [1, 0], [2, 0], [2, 1]];
    assert_eq!(route(&grid), Some(north));
    grid.set_blocked([1, 0], true);
    assert_eq!(route(&grid).unwrap()[2], [1, 2]);
    grid.set_blocked([1, 2], true);
    assert_eq!(route(&grid), Some(direct));
    grid.set_blocked([1, 1], true);
    assert!(route(&grid).is_none());
    grid.set_blocked([1, 0], false);
    assert_eq!(route(&grid).unwrap()[2], [1, 0]);
}

#[test]
fn endpoints_and_untrusted_grid_sizes_are_checked() {
    assert!(NavGrid::try_new(0, 2).is_none());
    assert!(NavGrid::try_new(u32::MAX, u32::MAX).is_none());
    let mut grid = NavGrid::new(2, 2);
    assert_eq!(grid.path([1, 1], [1, 1]), Some(vec![[1, 1]]));
    assert!(!grid.set_blocked([u32::MAX, u32::MAX], true));
    assert!(grid.path([0, 0], [2, 0]).is_none());
    grid.set_blocked([0, 1], true);
    grid.set_blocked([1, 0], true);
    assert!(grid.path([0, 0], [1, 1]).is_none());
    assert!(grid.path([0, 1], [0, 1]).is_none());
    assert!(grid.path([0, 0], [0, 1]).is_none());
}

#[test]
fn capsule_edges_find_a_gap_around_a_wall_between_centres() {
    let grid = NavGrid::new(2, 2);
    let wall = Collider::aabb(Vec3::new(0.5, 0., -1.), Vec3::new(0.501, 2., 0.5));
    let path = grid.character_path([0, 0], [1, 0], Vec3::ZERO, 1., &[wall]);
    assert_eq!(
        path,
        Some(vec![Vec3::ZERO, Vec3::Z, Vec3::Z + Vec3::X, Vec3::X])
    );
    let closed = Collider::aabb(Vec3::new(0.5, 0., -1.), Vec3::new(0.501, 2., 0.8));
    assert!(
        grid.character_path([0, 0], [1, 0], Vec3::ZERO, 1., &[closed])
            .is_none()
    );
}

#[test]
fn moving_a_crate_reopens_the_route_on_the_next_simulation_step() {
    let grid = NavGrid::new(2, 1);
    let mut world = PhysicsWorld::default();
    world.set_gravity(Vec3::ZERO);
    let id = world.add(Body::dynamic(
        Vec3::new(0.5, 1., 0.),
        Vec3::new(0.1, 1., 0.1),
        1.,
    ));
    let path = |world: &PhysicsWorld| {
        let solids: Vec<_> = world.colliders().map(|(_, bounds)| bounds).collect();
        grid.character_path([0, 0], [1, 0], Vec3::ZERO, 1., &solids)
    };
    assert!(path(&world).is_none());
    world.impulse(id, Vec3::Z * 36.);
    assert!(path(&world).is_none());
    world.step();
    assert_eq!(path(&world), Some(vec![Vec3::ZERO, Vec3::X]));
}
