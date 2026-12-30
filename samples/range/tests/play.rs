use glam::{Vec2, Vec3};
use peach_client::{Cue, Game, Material, Results};
use peach_core::{Action, Button, Clock, HZ, character::RADIUS};
use range::{RangeGame, calibration};
use range_rules::{FIXED_CENTER, Phase, Score, StepEvents, Surface, TARGET_HALF};
use std::time::Duration;

fn at(tick: u64) -> Duration {
    Duration::from_nanos((tick * 1_000_000_000).div_ceil(u64::from(HZ)))
}

fn step(
    clock: &mut Clock,
    game: &mut RangeGame,
    tick: u64,
    actions: impl IntoIterator<Item = Action>,
) {
    for action in actions {
        clock.push(at(tick), action);
    }
    let frame = clock.advance(at(tick + 1), |step| {
        assert_eq!(step.number, tick);
        game.tick(step);
    });
    assert_eq!(frame.steps, 1);
}

#[test]
fn calibration_reaches_the_side_lane_on_foot_then_scores_and_retries() {
    let mut game = RangeGame::default();
    let mut clock = Clock::default();
    let start = game.camera();
    let mut shots = Vec::new();
    let mut sounds = Vec::new();
    assert!(game.first_person());
    assert_eq!(start.eye, Vec3::new(0., 1.62, 0.));
    assert_eq!(game.training().target_center(), Some(FIXED_CENTER));
    for model in game.models() {
        model.mesh.validate().unwrap();
    }
    assert!(game.models().iter().any(|m| m.key == "range/cover"));

    for tick in 0..=193 {
        let actions = calibration(tick, &game);
        let before = game.camera().eye;
        step(&mut clock, &mut game, tick, actions);
        assert!(game.camera().eye.distance(before) <= 4.2 / 60. + 0.00001);
        let target = game.dynamic().iter().find(|o| o.key == "range/target");
        assert_eq!(
            target.map(|o| o.body.center),
            game.training().target_center()
        );
        if let Some(target) = target {
            assert_eq!(target.body.material, Material::Target);
            assert_eq!(target.body.size, 2. * TARGET_HALF);
        }
        let overlay = game.overlay();
        assert_eq!(overlay.ammo, Some(game.training().rounds()));
        if let Some(shot) = game.events().shot {
            let impact = shot.impact.unwrap();
            shots.push(shot.tick);
            if tick == 0 {
                assert_eq!(impact.surface, Surface::Wall(0));
                assert!((impact.hit.distance - 4.).abs() < 0.00001);
                assert!(!overlay.hit_marker);
                assert!(
                    game.dynamic()
                        .iter()
                        .any(|o| o.key.starts_with("range/mark/"))
                );
            } else {
                assert!(game.character().feet.x > 3.7);
                assert_eq!(impact.surface, Surface::Target(0));
                assert!(overlay.hit_marker);
            }
        }
        sounds.extend_from_slice(game.sounds());
        match tick {
            61 => {
                assert_eq!(game.training().phase(), Phase::AwaitReload);
                assert!(target.is_none());
                assert_eq!(overlay.reload_left, 90);
            }
            151 => {
                assert_eq!(target.unwrap().body.center.x, -3.);
                assert_eq!(overlay.progress, Some((0, 3)));
                assert_eq!(overlay.reload_left, 0);
            }
            187 => assert_eq!(overlay.progress, Some((2, 3))),
            _ => {}
        }
    }
    assert_eq!(shots, [0, 60, 181, 187, 193]);
    assert_eq!(
        sounds,
        [
            Cue::Fire,
            Cue::Wood,
            Cue::Fire,
            Cue::Metal,
            Cue::Reload,
            Cue::Loaded,
            Cue::Fire,
            Cue::Metal,
            Cue::Fire,
            Cue::Metal,
            Cue::Fire,
            Cue::Metal,
            Cue::Finish
        ]
    );
    assert_eq!(game.overlay().ammo, Some(27));
    assert_eq!(
        game.overlay().results,
        Some(Results {
            hits: 4,
            shots: 5,
            elapsed_ticks: 194
        })
    );
    assert_eq!(game.training().score().accuracy_percent(), Some(80));
    step(
        &mut clock,
        &mut game,
        194,
        [Action::Key(Button::Retry, true)],
    );
    assert!(game.events().retried);
    assert_eq!(game.camera(), start);
    assert_eq!(game.dynamic().len(), 1);
    assert_eq!(game.dynamic()[0].body.center, FIXED_CENTER);
    assert!(!game.overlay().hit_marker);
    assert!(game.overlay().results.is_none());
    for t in 195..=206 {
        step(&mut clock, &mut game, t, []);
        assert_eq!(game.events(), &StepEvents::default());
        assert!(game.sounds().is_empty());
        assert_eq!(game.training().score(), Score::default());
        assert_eq!(game.overlay().ammo, Some(30));
    }
}

#[test]
fn burst_changes_the_hud_and_plays_each_shot_once_while_zooming() {
    let mut game = RangeGame::default();
    let mut clock = Clock::default();
    let start = game.camera();
    let old_weapon = game.overlay().weapon;
    for button in [Button::SwitchWeapon, Button::Secondary, Button::Primary] {
        clock.push(at(0), Action::Key(button, true));
    }
    for t in 0..60 {
        step(&mut clock, &mut game, t, []);
        assert_ne!(old_weapon, game.overlay().weapon);
        assert!(game.camera().vertical_fov < start.vertical_fov);
        assert_eq!(game.camera().direction(), start.direction());
        match t {
            0 => assert_eq!(game.sounds(), [Cue::Switch, Cue::Burst, Cue::Wood]),
            6 | 12 => assert_eq!(game.sounds(), [Cue::Burst, Cue::Wood]),
            _ => assert!(game.sounds().is_empty()),
        }
    }
    assert_eq!(game.overlay().ammo, Some(27));
    assert_eq!(game.training().score().hits, 0);
    assert!(
        game.dynamic()
            .iter()
            .all(|o| !o.key.starts_with("range/chip/"))
    );
    step(
        &mut clock,
        &mut game,
        60,
        [Action::Look(Vec2::new(0.2, 0.1))],
    );
    assert_ne!(game.camera().direction(), start.direction());
    game.reset_view();
    assert_eq!(game.camera(), start);
    assert_eq!(game.overlay().ammo, Some(27));
}

#[test]
fn walking_is_blocked_by_the_same_cover_as_the_first_shot() {
    let mut clock = Clock::default();
    let mut game = RangeGame::default();
    clock.push(at(0), Action::Key(Button::Forward, true));
    for t in 0..90 {
        step(&mut clock, &mut game, t, []);
    }
    let distance = game.character().feet.z + 4.;
    assert!((RADIUS..=RADIUS + 0.003).contains(&distance));
    step(
        &mut clock,
        &mut game,
        90,
        [Action::Key(Button::Primary, true)],
    );
    assert_eq!(
        game.events().shot.unwrap().impact.unwrap().surface,
        Surface::Wall(0)
    );
}

#[test]
fn the_right_lane_has_a_walkable_step_and_a_jump_only_platform() {
    let mut clock = Clock::default();
    let mut game = RangeGame::default();
    for (t, button, down) in [
        (0, Button::Right, true),
        (95, Button::Right, false),
        (103, Button::Forward, true),
        (190, Button::Jump, true),
    ] {
        clock.push(at(t), Action::Key(button, down));
    }
    let mut on_step = false;
    let mut on_platform = false;
    for t in 0..245 {
        step(&mut clock, &mut game, t, []);
        let p = game.character();
        on_step |= p.grounded && (p.feet.y - 0.2).abs() < 0.0001;
        on_platform |= p.grounded && (p.feet.y - 0.8).abs() < 0.0001;
        if t == 189 {
            assert!(on_step && !on_platform);
            assert!(p.grounded && p.feet.z > -5. && p.feet.z < -4.6);
        }
    }
    assert!(on_platform);
}
