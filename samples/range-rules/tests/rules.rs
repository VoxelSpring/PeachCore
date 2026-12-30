use glam::Vec3;
use peach_core::{Action, Button, Clock, Ray};
use range_rules::{Magazine, Range, Shot, Surface, Target, target_hit};
use std::time::Duration;

fn forward() -> Ray {
    Ray::new(Vec3::ZERO, Vec3::NEG_Z, 100.0).unwrap()
}

#[test]
fn magazine_enforces_rate_capacity_and_reload_completion() {
    let mut magazine = Magazine::default();
    assert!(!magazine.reload(0));
    for tick in 0..180 {
        assert_eq!(magazine.try_fire(tick), tick % 6 == 0);
        assert!(!magazine.try_fire(tick));
    }
    assert_eq!(magazine.rounds(), 0);
    assert!(!magazine.try_fire(180));
    assert!(magazine.reload(180));
    assert!(!magazine.reload(181));
    assert!(!magazine.try_fire(269));
    magazine.advance(270);
    assert_eq!(magazine.rounds(), 30);
    assert!(magazine.try_fire(270));
    assert!(!magazine.try_fire(269));
    assert!(!magazine.try_fire(275));
    assert!(magazine.try_fire(276));
}

#[test]
fn firing_near_tick_limit_does_not_wrap_cooldown() {
    let mut magazine = Magazine::default();
    assert!(magazine.try_fire(u64::MAX - 5));
    assert!(!magazine.try_fire(u64::MAX));
    assert!(!magazine.try_fire(0));
}

#[test]
fn target_front_face_range_and_moving_target_are_deterministic() {
    let hit = target_hit(&forward()).unwrap();
    assert_eq!(hit.distance, 12.0);
    assert_eq!(hit.point, Vec3::new(0.0, 0.0, -12.0));
    assert_eq!(hit.normal, Vec3::Z);
    assert!(target_hit(&Ray::new(Vec3::ZERO, Vec3::NEG_Z, 11.99).unwrap()).is_none());
    let moving = Target {
        travel: 3.0,
        period: 120,
        ..Target::default()
    };
    assert!(moving.hit(&forward(), 0).is_none());
    assert!(moving.hit(&forward(), 30).is_some());
    assert!(moving.hit(&forward(), 60).is_none());
    assert_eq!(moving.center_at(30), moving.center_at(150));
}

#[test]
fn nearest_wall_occludes_until_removed() {
    let mut range = Range::default();
    let first = range.step(0, &forward(), true, false).unwrap();
    assert_eq!(first.impact.unwrap().surface, Surface::Wall(0));
    assert_eq!(first.impact.unwrap().hit.distance, 4.0);
    range.walls.clear();
    let second = range.step(6, &forward(), true, false).unwrap();
    assert_eq!(second.impact.unwrap().surface, Surface::Target(0));
    assert_eq!(second.impact.unwrap().hit.distance, 12.0);
}

#[test]
fn nearest_geometry_wins_and_a_miss_still_spends_a_round() {
    let mut range = Range::default();
    range.walls[0].min.z = -20.0;
    range.walls[0].max.z = -19.0;
    assert_eq!(
        range.trace(&forward(), 0).unwrap().surface,
        Surface::Target(0)
    );
    range.walls[0].max.z = -12.0;
    assert_eq!(
        range.trace(&forward(), 0).unwrap().surface,
        Surface::Wall(0)
    );
    let away = Ray::new(Vec3::ZERO, Vec3::Y, 100.0).unwrap();
    assert!(range.step(0, &away, true, false).unwrap().impact.is_none());
    assert_eq!(range.magazine.rounds(), 29);
}

fn replay(fps: u64) -> (Vec<Shot>, u8, u64) {
    let mut clock = Clock::default();
    clock.push(Duration::ZERO, Action::Key(Button::Primary, true));
    let mut range = Range::default();
    range.targets.push(Target {
        travel: 2.0,
        period: 120,
        ..Target::default()
    });
    let mut shots = Vec::new();
    let mut ticks = 0;
    for frame in 1..=fps {
        clock.advance(Duration::from_nanos(frame * 1_000_000_000 / fps), |tick| {
            ticks += 1;
            if tick.number == 6 {
                range.walls.clear();
            }
            if tick.number == 12 {
                range.targets.remove(0);
            }
            if let Some(shot) = range.step(
                tick.number,
                &forward(),
                tick.input.held(Button::Primary),
                false,
            ) {
                shots.push(shot);
            }
        });
    }
    (shots, range.magazine.rounds(), ticks)
}

#[test]
fn one_second_replays_identically_at_30_60_and_120_frames() {
    let expected = replay(60);
    assert_eq!(expected.0.len(), 10);
    assert_eq!(expected.1, 20);
    assert_eq!(expected.2, 60);
    assert_eq!(expected.0[0].impact.unwrap().surface, Surface::Wall(0));
    assert_eq!(expected.0[1].impact.unwrap().surface, Surface::Target(0));
    assert!(expected.0[2].impact.is_none());
    assert!(expected.0[4].impact.is_some());
    assert!(expected.0[9].impact.is_none());
    assert_eq!(replay(30), expected);
    assert_eq!(replay(120), expected);
}
