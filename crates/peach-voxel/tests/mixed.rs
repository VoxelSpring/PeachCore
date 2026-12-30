use glam::{IVec3, Vec3};
use peach_core::{Action, Button, Clock, Ray};
use peach_voxel::VoxelWorld;
use range_rules::{Magazine, target_hit};
use std::time::Duration;

#[test]
fn shot_sees_committed_world_before_and_after_removal() {
    let ray = Ray::new(Vec3::new(0.25, 0.25, 0.), Vec3::NEG_Z, 20.).unwrap();
    let wall = IVec3::new(0, 0, -5);
    let mut world = VoxelWorld::default();
    world.set(wall, 1);
    let mut clock = Clock::default();
    let mut gun = Magazine::default();
    let mut impacts = Vec::new();
    clock.push(Duration::ZERO, Action::Key(Button::Primary, true));
    for ms in [33, 66, 100, 133] {
        clock.advance(Duration::from_millis(ms), |step| {
            let mut edit = world.begin_edit();
            if step.number == 0 {
                edit.set(wall, 0);
            }
            if step.input.held(Button::Primary) && gun.try_fire(step.number) {
                let target = target_hit(&ray).unwrap();
                let occluder = world
                    .raycast(&ray)
                    .filter(|v| v.hit.distance <= target.distance);
                impacts.push((
                    step.number,
                    occluder.map(|v| v.cell),
                    occluder.map_or(target, |v| v.hit).distance,
                ));
            }
            world.commit(edit).unwrap();
        });
    }
    assert_eq!(impacts, [(0, Some(wall), 4.), (6, None, 12.)]);
    assert_eq!(gun.rounds(), 28);
}
