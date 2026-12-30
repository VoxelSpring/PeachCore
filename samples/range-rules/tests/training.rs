use glam::Vec3;
use peach_core::{Action, Button, Camera, Clock, Input, character::Collider};
use range_rules::{FIXED_CENTER, Phase, Score, Sound, StepEvents, Surface, Training, Weapon};
use std::time::Duration;

fn start() -> Camera {
    Camera {
        eye: Vec3::new(0., 1.62, 0.),
        yaw: 0.,
        pitch: 0.,
        vertical_fov: 1.06,
    }
}

fn side(x: f32) -> Camera {
    let mut camera = start();
    camera.eye.x = 4.;
    camera.yaw = (x - camera.eye.x).atan2(-FIXED_CENTER.z);
    camera
}

fn tap(buttons: &[Button]) -> Input {
    let mut input = Input::default();
    for &button in buttons {
        input.edges.extend([(button, true), (button, false)]);
    }
    input
}

fn at(tick: u64) -> Duration {
    Duration::from_nanos((tick * 1_000_000_000).div_ceil(60))
}

#[test]
fn target_is_visible_but_the_barrel_is_blocked_on_either_segment() {
    for (min, max) in [
        (Vec3::new(0.05, 1., -0.2), Vec3::new(0.2, 2., -0.1)),
        (Vec3::new(0.1, 1., -1.1), Vec3::new(0.3, 2., -1.)),
    ] {
        let mut training = Training::new(vec![Collider::aabb(min, max)]);
        let aim = training.aim(start()).unwrap();
        assert!(aim.muzzle.distance(Vec3::new(0.18, 1.46, -0.36)) < 0.00001);
        assert_eq!(aim.crosshair.unwrap().surface, Surface::Target(0));
        assert_eq!(aim.impact.unwrap().surface, Surface::Wall(0));
        assert_eq!(
            training.aim(Camera {
                vertical_fov: 0.6,
                ..start()
            }),
            Some(aim)
        );
        let events = training.step(0, start(), &tap(&[Button::Primary]));
        assert_eq!(events.shot.unwrap().impact, aim.impact);
        assert_eq!(events.sounds[1].kind, Sound::Wall(0));
        assert_eq!(training.score().hits, 0);
        assert_eq!(training.phase(), Phase::Fixed);
    }
}

#[test]
fn miss_spends_a_round_but_an_invalid_query_does_not() {
    let mut training = Training::default();
    let mut camera = start();
    camera.eye.x = f32::NAN;
    let fire = tap(&[Button::Primary]);
    assert_eq!(training.step(0, camera, &fire), StepEvents::default());
    assert_eq!(training.score().accuracy_percent(), None);
    assert_eq!(training.rounds(), 30);
    let away = Camera {
        yaw: std::f32::consts::PI,
        ..start()
    };
    let result = training.step(1, away, &fire);
    assert!(result.shot.unwrap().impact.is_none());
    assert_eq!(result.sounds.len(), 1);
    assert_eq!(training.score().accuracy_percent(), Some(0));
    assert_eq!(training.rounds(), 29);
}

#[test]
fn wall_ties_use_the_actual_minimum_then_stable_solid_index() {
    let wall = |z| Collider::aabb(Vec3::new(-1., 0., -13.), Vec3::new(1., 3., z));
    let training = Training::new(vec![wall(-12.000016), wall(-12.000008), wall(-12.)]);
    let aim = training.aim(start()).unwrap();
    assert_eq!(aim.crosshair.unwrap().surface, Surface::Wall(1));
    assert_eq!(aim.impact.unwrap().surface, Surface::Wall(1));
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    events: StepEvents,
    phase: Phase,
    center: Option<Vec3>,
    left: u64,
    score: Score,
    rounds: u8,
}

fn calibration(fps: u64) -> (Training, Vec<Snapshot>) {
    let mut clock = Clock::default();
    for tick in [0, 60, 61, 181, 187, 193] {
        let button = if tick == 61 {
            Button::Reload
        } else {
            Button::Primary
        };
        clock.push(at(tick), Action::Key(button, true));
        clock.push(at(tick), Action::Key(button, false));
    }
    let mut training = Training::default();
    let mut frames = Vec::new();
    for frame in 1..=194 * fps / 60 {
        let now = Duration::from_nanos((frame * 1_000_000_000).div_ceil(fps));
        clock.advance(now, |step| {
            let camera = match step.number {
                0..60 => start(),
                187 => side(0.6),
                193 => side(1.2),
                _ => side(0.),
            };
            let events = training.step(step.number, camera, step.input);
            for (ordinal, sound) in events.sounds.iter().enumerate() {
                assert_eq!(sound.tick, step.number);
                assert_eq!(sound.ordinal as usize, ordinal);
            }
            frames.push(Snapshot {
                events,
                phase: training.phase(),
                center: training.target_center(),
                left: training.reload_left(),
                score: training.score(),
                rounds: training.rounds(),
            });
        });
    }
    (training, frames)
}

#[test]
fn five_shot_calibration_replays_every_tick_and_scores_once() {
    let (mut training, frames) = calibration(60);
    assert_eq!(frames.len(), 194);
    assert_eq!(calibration(30).1, frames);
    assert_eq!(calibration(120).1, frames);
    let shots: Vec<_> = frames.iter().filter_map(|f| f.events.shot).collect();
    let ticks: Vec<_> = shots.iter().map(|s| s.tick).collect();
    assert_eq!(ticks, [0, 60, 181, 187, 193]);
    let wall = shots[0].impact.unwrap();
    assert_eq!(wall.surface, Surface::Wall(0));
    assert!((wall.hit.distance - 4.).abs() < 0.00001);
    assert!(
        shots[1..]
            .iter()
            .all(|s| s.impact.unwrap().surface == Surface::Target(0))
    );
    assert_eq!(frames[60].phase, Phase::AwaitReload);
    assert_eq!(frames[60].center, Some(FIXED_CENTER));
    assert_eq!(frames[61].center, None);
    assert_eq!(frames[61].left, 90);
    assert_eq!(frames[150].left, 1);
    assert_eq!(frames[151].left, 0);
    assert_eq!(frames[151].phase, Phase::Moving);
    assert_eq!(frames[151].center.unwrap().x, -3.);
    assert_eq!(frames[181].center, Some(FIXED_CENTER));
    assert_eq!(frames[193].phase, Phase::Finished);
    assert_eq!(frames[193].rounds, 27);
    assert_eq!(
        training.score(),
        Score {
            hits: 4,
            shots: 5,
            elapsed_ticks: 194
        }
    );
    assert_eq!(training.score().accuracy_percent(), Some(80));
    let sounds: Vec<_> = frames
        .iter()
        .flat_map(|f| &f.events.sounds)
        .map(|e| e.kind)
        .collect();
    let fire = Sound::Fire(Weapon::Auto);
    assert_eq!(
        sounds,
        [
            fire,
            Sound::Wall(0),
            fire,
            Sound::Target,
            Sound::Reload,
            Sound::Loaded,
            fire,
            Sound::Target,
            fire,
            Sound::Target,
            fire,
            Sound::Target,
            Sound::Finish,
        ]
    );
    for tick in [193, 192, 200, 400] {
        let events = training.step(tick, side(0.), &tap(&[Button::Primary]));
        assert_eq!(events, StepEvents::default());
        assert_eq!(training.score(), frames[193].score);
        assert_eq!(training.target_center(), frames[193].center);
    }
}

#[test]
fn retry_consumes_held_trigger_and_retains_room_geometry() {
    let (mut training, _) = calibration(60);
    let mut clock = Clock::default();
    for (tick, key, down) in [
        (0, Button::Primary, true),
        (0, Button::Retry, true),
        (1, Button::Retry, false),
        (2, Button::Primary, false),
        (3, Button::Primary, true),
    ] {
        clock.push(at(tick), Action::Key(key, down));
    }
    clock.advance(at(4), |step| {
        let events = training.step(194 + step.number, start(), step.input);
        assert_eq!(events.retried, step.number == 0);
        assert_eq!(training.phase(), Phase::Fixed);
        assert_eq!(training.target_center(), Some(FIXED_CENTER));
        assert_eq!(training.weapon(), Weapon::Auto);
        if step.number == 3 {
            assert_eq!(
                events.shot.unwrap().impact.unwrap().surface,
                Surface::Wall(0)
            );
            assert_eq!(training.score().elapsed_ticks, 1);
        } else {
            assert!(events.shot.is_none());
            assert_eq!(training.rounds(), 30);
            assert_eq!(training.score(), Score::default());
        }
    });
}

#[test]
fn only_a_reload_started_after_a_fixed_hit_starts_the_track() {
    let mut training = Training::default();
    let both = tap(&[Button::Reload, Button::Primary]);
    assert!(training.step(0, start(), &both).shot.is_some());
    assert!(training.step(6, start(), &both).shot.is_none());
    assert_eq!(training.reload_left(), 90);
    let loaded = training.step(96, side(0.), &both);
    assert_eq!(loaded.sounds[0].kind, Sound::Loaded);
    assert_eq!(loaded.sounds[2].kind, Sound::Target);
    assert_eq!(training.phase(), Phase::AwaitReload);
    let idle = Input::default();
    training.step(196, side(0.), &idle);
    assert_eq!(training.phase(), Phase::AwaitReload);
    assert_eq!(training.target_center(), None);
    training.step(197, side(0.), &both);
    for (elapsed, x) in [(0, -3.), (30, 0.), (60, 3.), (90, 0.), (120, -3.)] {
        training.step(287 + elapsed, side(0.), &idle);
        assert_eq!(training.phase(), Phase::Moving);
        assert_eq!(training.target_center().unwrap().x, x);
    }
}

#[test]
fn pause_freezes_reloading_and_discards_pending_fire() {
    let mut training = Training::default();
    let mut clock = Clock::default();
    clock.push(at(0), Action::Key(Button::Primary, true));
    clock.push(at(1), Action::Key(Button::Reload, true));
    for tick in 1..=31 {
        clock.advance(at(tick), |step| {
            training.step(step.number, start(), step.input);
        });
    }
    assert_eq!(training.reload_left(), 61);
    let resume = Duration::from_secs(30);
    clock.reset(resume);
    for tick in 1..=61 {
        clock.advance(resume + at(tick), |step| {
            let events = training.step(step.number, start(), step.input);
            assert!(events.shot.is_none());
            if step.number == 91 {
                assert_eq!(events.sounds[0].kind, Sound::Loaded);
            }
        });
    }
    assert_eq!(training.reload_left(), 0);
    assert_eq!(training.rounds(), 30);
    assert_eq!(training.score().elapsed_ticks, 92);
    assert_eq!(training.score().shots, 1);
}

fn held_trigger(fps: u64, burst: bool) -> (Vec<StepEvents>, u8) {
    let mut training = Training::default();
    let mut clock = Clock::default();
    if burst {
        clock.push(at(0), Action::Key(Button::SwitchWeapon, true));
    }
    clock.push(at(0), Action::Key(Button::Primary, true));
    let mut trace = Vec::new();
    for frame in 1..=fps {
        let now = Duration::from_nanos(frame * 1_000_000_000 / fps);
        clock.advance(now, |step| {
            trace.push(training.step(step.number, start(), step.input));
        });
    }
    (trace, training.rounds())
}

#[test]
fn one_second_held_fires_ten_auto_or_one_burst_at_each_cadence() {
    for (burst, count, weapon) in [(false, 10, Weapon::Auto), (true, 3, Weapon::Burst)] {
        let reference = held_trigger(60, burst);
        assert_eq!(held_trigger(30, burst), reference);
        assert_eq!(held_trigger(120, burst), reference);
        let (events, left) = reference;
        assert_eq!(events.len(), 60);
        assert_eq!(left, 30 - count);
        let shots: Vec<_> = events
            .iter()
            .filter_map(|e| e.shot)
            .map(|s| s.tick)
            .collect();
        assert_eq!(
            shots,
            (0..u64::from(count)).map(|i| i * 6).collect::<Vec<_>>()
        );
        let fires = events
            .iter()
            .flat_map(|e| &e.sounds)
            .filter(|e| e.kind == Sound::Fire(weapon));
        assert_eq!(fires.count(), usize::from(count));
    }
}

#[test]
fn last_two_rounds_limit_a_burst_and_empty_clicks_do_not_score() {
    let mut training = Training::default();
    let fire = tap(&[Button::Primary]);
    for shot in 0..28 {
        training.step(shot * 6, start(), &fire);
    }
    assert_eq!(training.rounds(), 2);
    let switch = tap(&[Button::SwitchWeapon, Button::Primary]);
    assert!(training.step(168, start(), &switch).shot.is_some());
    assert_eq!(training.weapon(), Weapon::Burst);
    let idle = Input::default();
    assert!(training.step(174, start(), &idle).shot.is_some());
    assert!(training.step(180, start(), &idle).shot.is_none());
    assert_eq!(training.step(186, start(), &fire), StepEvents::default());
    assert_eq!(training.rounds(), 0);
    assert_eq!(training.score().shots, 30);
    training.step(187, start(), &tap(&[Button::Reload]));
    assert!(training.step(277, start(), &idle).shot.is_none());
    assert_eq!(training.rounds(), 30);
}

#[test]
fn switching_does_not_skip_cooldown_or_leave_a_delayed_burst() {
    let mut training = Training::default();
    let switch = tap(&[Button::SwitchWeapon, Button::Primary]);
    assert!(training.step(0, start(), &switch).shot.is_some());
    assert!(training.step(1, start(), &switch).shot.is_none());
    assert_eq!(training.weapon(), Weapon::Auto);
    assert!(training.step(6, start(), &Input::default()).shot.is_none());
    assert_eq!(training.rounds(), 29);
}

#[test]
fn reload_interrupts_burst_and_stale_commands_never_repeat_feedback() {
    let mut training = Training::default();
    let switch = tap(&[Button::SwitchWeapon, Button::Primary]);
    let first = training.step(10, start(), &switch);
    assert_eq!(first.sounds[0].kind, Sound::Switch(Weapon::Burst));
    assert_eq!(first.sounds[1].kind, Sound::Fire(Weapon::Burst));
    for tick in [10, 9] {
        assert_eq!(training.step(tick, start(), &switch), StepEvents::default());
    }
    assert_eq!(training.weapon(), Weapon::Burst);
    let reload = training.step(16, start(), &tap(&[Button::Reload]));
    assert_eq!(reload.sounds.len(), 1);
    assert_eq!(reload.sounds[0].kind, Sound::Reload);
    assert!(reload.shot.is_none());
    let loaded = training.step(106, start(), &Input::default());
    assert_eq!(loaded.sounds.len(), 1);
    assert_eq!(loaded.sounds[0].kind, Sound::Loaded);
    assert!(loaded.shot.is_none());
    assert_eq!(training.rounds(), 30);
    assert_eq!(training.score().shots, 1);
}
