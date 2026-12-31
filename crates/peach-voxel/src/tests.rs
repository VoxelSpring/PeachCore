use super::*;

#[test]
fn cloned_worlds_and_mesh_jobs_share_cells_until_an_edit() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::ZERO, 1);
    world.set(IVec3::X * CHUNK_SIZE, 2);
    let snapshot = world.clone();
    let bytes = snapshot.to_bytes();
    assert!(Arc::ptr_eq(
        &world.chunks[&[0, 0, 0]].blocks,
        &snapshot.chunks[&[0, 0, 0]].blocks
    ));
    let references = Arc::strong_count(&world.chunks[&[0, 0, 0]].blocks);
    let job = world.mesh_job(IVec3::ZERO);
    assert_eq!(
        Arc::strong_count(&world.chunks[&[0, 0, 0]].blocks),
        references + 1
    );
    world.set(IVec3::ZERO, 3);
    assert!(!Arc::ptr_eq(
        &world.chunks[&[0, 0, 0]].blocks,
        &snapshot.chunks[&[0, 0, 0]].blocks
    ));
    assert!(Arc::ptr_eq(
        &world.chunks[&[1, 0, 0]].blocks,
        &snapshot.chunks[&[1, 0, 0]].blocks
    ));
    assert_eq!(snapshot.get(IVec3::ZERO), 1);
    assert_eq!(snapshot.to_bytes(), bytes);
    assert!(job.build().faces.iter().all(|face| face.block == 1));
    assert!(
        world
            .mesh_chunk(IVec3::ZERO)
            .faces
            .iter()
            .all(|face| face.block == 3)
    );
}

fn ray(origin: Vec3, direction: Vec3, limit: f32) -> Ray {
    Ray::new(origin, direction, limit).expect("valid test ray")
}

#[test]
fn signed_cells_cross_chunk_boundaries_and_release_empty_chunks() {
    let mut world = VoxelWorld::default();
    for x in [-17, -16, -1, 0, 15, 16, i32::MIN, i32::MAX] {
        world.set(IVec3::new(x, -1, 16), 7);
        assert_eq!(world.get(IVec3::new(x, -1, 16)), 7);
    }
    assert_eq!(world.chunk_count(), 6);
    for x in [-17, -16, -1, 0, 15, 16, i32::MIN, i32::MAX] {
        world.set(IVec3::new(x, -1, 16), 0);
    }
    assert_eq!(world.chunk_count(), 0);
}

#[test]
fn edits_are_isolated_atomic_and_versioned() {
    let mut world = VoxelWorld::default();
    let mut edit = world.begin_edit();
    let mut stale = world.begin_edit();
    edit.set(IVec3::ZERO, 2);
    edit.set(IVec3::X, 3);
    assert_eq!(world.get(IVec3::ZERO), 0);
    assert_eq!(world.commit(edit), Ok(1));
    stale.set(IVec3::ZERO, 0);
    stale.set(IVec3::Y, 9);
    assert_eq!(
        world.commit(stale),
        Err(EditConflict {
            expected: 0,
            actual: 1
        })
    );
    assert_eq!(world.get(IVec3::ZERO), 2);
    assert_eq!(world.get(IVec3::Y), 0);
    world.set(IVec3::ZERO, 2);
    assert_eq!(world.version(), 1);
    assert_eq!(world.commit(world.begin_edit()), Ok(1));
    world.set(IVec3::ZERO, 0);
    assert_eq!(world.version(), 2);
}

#[test]
fn crosses_chunks_with_zero_direction_components_and_meter_distance() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::new(-17, 2, 0), 4);
    world.set(IVec3::new(17, 2, 0), 5);
    let left = world
        .raycast(&ray(Vec3::new(0.5, 2.5, 0.5), -Vec3::X, 40.))
        .unwrap();
    assert_eq!(left.cell, IVec3::new(-17, 2, 0));
    assert_eq!(left.hit.distance, 16.5);
    assert_eq!(left.hit.normal, Vec3::X);
    assert_eq!(left.hit.point, Vec3::new(-16., 2.5, 0.5));
    let right = world
        .raycast(&ray(Vec3::new(0.5, 2.5, 0.5), Vec3::X * 10., 40.))
        .unwrap();
    assert_eq!(right.cell, IVec3::new(17, 2, 0));
    assert_eq!(right.hit.distance, 16.5);
    assert_eq!(right.hit.normal, -Vec3::X);
    assert!(
        world
            .raycast(&ray(Vec3::new(0.5, 3., 0.5), Vec3::X, 40.))
            .is_none()
    );
}

#[test]
fn range_is_closed_and_removal_changes_the_next_query() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::new(4, 0, 0), 1);
    let origin = Vec3::new(0., 0.5, 0.5);
    assert!(world.raycast(&ray(origin, Vec3::X, 3.999)).is_none());
    assert_eq!(
        world
            .raycast(&ray(origin, Vec3::X, 4.))
            .unwrap()
            .hit
            .distance,
        4.
    );
    let mut edit = world.begin_edit();
    edit.set(IVec3::new(4, 0, 0), 0);
    assert!(world.raycast(&ray(origin, Vec3::X, 4.)).is_some());
    world.commit(edit).unwrap();
    assert!(world.raycast(&ray(origin, Vec3::X, 4.)).is_none());
}

#[test]
fn inside_zero_limit_and_signed_boundary_select_entering_cell() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::ZERO, 1);
    world.set(-IVec3::X, 2);
    let inside = world.raycast(&ray(Vec3::splat(0.5), Vec3::Y, 0.)).unwrap();
    assert_eq!(inside.hit.distance, 0.);
    assert_eq!(inside.hit.normal, Vec3::ZERO);
    let boundary = Vec3::new(0., 0.5, 0.5);
    assert_eq!(
        world.raycast(&ray(boundary, Vec3::X, 0.)).unwrap().cell,
        IVec3::ZERO
    );
    assert_eq!(
        world.raycast(&ray(boundary, -Vec3::X, 0.)).unwrap().cell,
        -IVec3::X
    );
}

#[test]
fn diagonal_ties_skip_cells_only_touched_at_an_edge() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::X, 1);
    world.set(IVec3::new(2, 2, 0), 2);
    let hit = world
        .raycast(&ray(Vec3::splat(0.5), Vec3::new(1., 1., 0.), 10.))
        .unwrap();
    assert_eq!(hit.cell, IVec3::new(2, 2, 0));
    assert!((hit.hit.distance - 1.5 * 2_f32.sqrt()).abs() < 0.00001);
    assert_eq!(hit.hit.normal, -Vec3::X);
}

#[test]
fn sparse_extremes_and_tiny_components_terminate() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::new(i32::MIN, 0, 0), 1);
    world.set(IVec3::new(i32::MAX, 0, 0), 2);
    let hit = world
        .raycast(&ray(
            Vec3::new(0., 0.5, 0.5),
            Vec3::new(-1., 1e-30, 0.),
            f32::MAX,
        ))
        .unwrap();
    assert_eq!(hit.cell.x, i32::MIN);
    assert!(
        world
            .raycast(&ray(Vec3::splat(1e30), Vec3::X, f32::MAX))
            .is_none()
    );
}

#[test]
fn chunk_corner_touch_does_not_select_a_cell() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::ZERO, 1);
    assert!(
        world
            .raycast(&ray(Vec3::new(-1., 1., 0.5), Vec3::new(1., -1., 0.), 10.))
            .is_none()
    );
}

#[test]
fn closest_chunk_is_chosen_before_rounding_to_f32_distance() {
    let mut world = VoxelWorld::default();
    world.set(IVec3::new(i32::MIN, 0, 0), 1);
    world.set(IVec3::new(i32::MIN + 16, 0, 0), 2);
    let hit = world
        .raycast(&ray(Vec3::new(0., 0.5, 0.5), -Vec3::X, f32::MAX))
        .unwrap();
    assert_eq!(hit.cell.x, i32::MIN + 16);
}
