use glam::{IVec3, Vec3};
use peach_core::{Clock, Ray};
use peach_voxel::VoxelWorld;
use std::time::Duration;

#[test]
fn queries_see_only_committed_edits_at_simulation_boundaries() {
    let ray = Ray::new(Vec3::new(0.25, 0.25, 0.), Vec3::NEG_Z, 20.).unwrap();
    let wall = IVec3::new(0, 0, -5);
    let mut world = VoxelWorld::default();
    world.set(wall, 1);
    let mut clock = Clock::default();
    let mut hits = Vec::new();
    for ms in [17, 34] {
        clock.advance(Duration::from_millis(ms), |step| {
            let mut edit = world.begin_edit();
            if step.number == 0 {
                edit.set(wall, 0);
            }
            let far = ray
                .hit_box(Vec3::new(0., 0., -13.), Vec3::new(1., 1., -12.))
                .unwrap();
            let hit = world
                .raycast(&ray)
                .filter(|v| v.hit.distance <= far.distance);
            hits.push((
                step.number,
                hit.map(|v| v.cell),
                hit.map_or(far, |v| v.hit).distance,
            ));
            world.commit(edit).unwrap();
        });
    }
    assert_eq!(hits, [(0, Some(wall), 4.), (1, None, 12.)]);
    assert_eq!(world.get(wall), 0);
}
