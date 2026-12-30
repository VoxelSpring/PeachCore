use glam::{Vec2, Vec3};
use peach_client::{Cue, Game, Material};
use peach_core::{Action, Button, Clock, HZ, Input, Tick};
use sprout::{Valley, preset};
use std::time::Duration;

const WEST: &str = "taoxi/lamp/west";

fn at_lamp() -> Valley {
    let mut game = Valley::default();
    game.set_view(preset('B').unwrap());
    game
}

fn press(game: &mut Valley, number: u64) {
    let mut input = Input::default();
    input.edges.push((Button::Interact, true));
    game.tick(Tick {
        number,
        input: &input,
    });
}

fn boundary(tick: u64) -> Duration {
    Duration::from_nanos((tick * 1_000_000_000).div_ceil(u64::from(HZ)))
}

#[test]
fn fly_from_the_start_and_interact_only_on_a_fresh_press_in_reach() {
    let mut game = Valley::default();
    let mut clock = Clock::default();
    clock.push(Duration::ZERO, Action::Look(Vec2::new(0., -0.12)));
    for (tick, key, down) in [
        (0, Button::Left, true),
        (39, Button::Left, false),
        (39, Button::Down, true),
        (47, Button::Down, false),
        (47, Button::Forward, true),
        (145, Button::Interact, true),
        (153, Button::Forward, false),
        (153, Button::Interact, false),
        (154, Button::Interact, true),
    ] {
        clock.push(boundary(tick), Action::Key(key, down));
    }
    for n in 1..=155 {
        clock.advance(boundary(n), |step| game.tick(step));
        if n == 146 {
            assert_eq!(game.overlay().interact, None);
            assert!(game.lamp().action_received);
        }
        if n == 153 {
            assert_eq!(game.overlay().interact, Some("熄灭"));
            assert!(game.lamp().lit);
        }
    }
    assert_eq!(game.lamp().command_count, 2);
    assert_eq!(game.lamp().toggle_count, 1);
    assert_eq!(game.lamp().last_toggle_tick, Some(154));
    assert_eq!(game.overlay().interact, Some("点亮"));
}

#[test]
fn reach_is_measured_to_the_surface_and_rejected_presses_do_not_latch() {
    let mut game = at_lamp();
    assert_eq!(game.lamp().key, WEST);
    assert!((game.lamp().hit_m.unwrap() - 2.33).abs() < 1e-5);
    let mut camera = game.camera();
    camera.eye.z = -0.96;
    game.set_view(camera);
    assert_eq!(game.overlay().interact, None);
    press(&mut game, 0);
    assert!(game.lamp().lit && game.lamp().action_received);
    assert_eq!(
        (game.lamp().command_count, game.lamp().toggle_count),
        (1, 0)
    );
    camera.eye.z = -0.97;
    game.set_view(camera);
    assert!((game.lamp().hit_m.unwrap() - 3.).abs() < 1e-5);
    assert_eq!(game.overlay().interact, Some("熄灭"));
    press(&mut game, 1);
    assert_eq!(
        (game.lamp().command_count, game.lamp().toggle_count),
        (2, 1)
    );
    assert_eq!(game.overlay().interact, Some("点亮"));
    camera.yaw = std::f32::consts::PI;
    game.set_view(camera);
    press(&mut game, 2);
    assert_eq!(game.overlay().interact, None);
    assert_eq!(game.lamp().last_toggle_tick, Some(1));
}

#[test]
fn modeled_railing_blocks_the_west_wick_and_east_is_only_a_reference() {
    let mut game = at_lamp();
    let mut side = game.camera();
    side.eye = Vec3::new(-1.55, 2.3, -4.14);
    side.yaw = -std::f32::consts::FRAC_PI_2;
    side.pitch = 0.34_f32.atan2(2.32);
    game.set_view(side);
    assert!(game.lamp().blocked_m.is_some_and(|d| d > 0. && d < 2.));
    assert_eq!(game.overlay().interact, None);
    press(&mut game, 0);
    assert!(game.sounds().is_empty());
    let mut east = preset('B').unwrap();
    east.eye.x = 3.87;
    game.set_view(east);
    assert_eq!(game.overlay().interact, None);
    press(&mut game, 1);
    assert_eq!(game.lamp().command_count, 2);
    assert_eq!(game.lamp().toggle_count, 0);
    assert!(game.lamp().lit && game.sounds().is_empty());
}

#[test]
fn hold_for_thirty_ticks_then_release_and_press_again() {
    let mut game = at_lamp();
    let mut clock = Clock::default();
    for (ms, down) in [
        (0, true),
        (17, true),
        (500, false),
        (517, true),
        (518, false),
    ] {
        clock.push(
            Duration::from_millis(ms),
            Action::Key(Button::Interact, down),
        );
    }
    for n in 1..=32_u64 {
        let frame = clock.advance(boundary(n), |step| game.tick(step));
        assert_eq!(frame.steps, 1);
        let lamp = game.lamp();
        assert_eq!(lamp.lit, n == 32);
        assert_eq!(lamp.command_count, if n == 32 { 2 } else { 1 });
        assert_eq!(lamp.command_count, lamp.toggle_count);
        assert_eq!(lamp.action_received, n == 1 || n == 32);
        match n {
            1 => assert!(matches!(game.sounds(), [Cue::Off])),
            32 => assert!(matches!(game.sounds(), [Cue::On])),
            _ => assert!(game.sounds().is_empty()),
        }
    }
    assert_eq!(game.lamp().last_toggle_tick, Some(31));
}

#[test]
fn one_dynamic_wick_drives_light_prompt_and_revision_without_editing_static_data() {
    let mut game = at_lamp();
    let scenery = game.scenery().to_vec();
    let original = game.dynamic()[0];
    assert_eq!(original.key, WEST);
    assert!(original.body.center.distance(Vec3::new(-3.87, 2.64, -4.14)) < 1e-5);
    assert_eq!(original.body.size, Vec3::new(0.34, 0.55, 0.34));
    assert_eq!(original.body.material, Material::Unlit);
    assert_eq!(game.lights()[0].key, WEST);
    assert_eq!(game.lights()[0].radius, 3.5);
    let before = game.lights().to_vec();
    assert!(before.iter().any(|light| light.key == "taoxi/lamp/east"));
    game.freeze_time(true);
    press(&mut game, 0);
    assert_eq!(game.dynamic()[0].revision, 1);
    assert_eq!(game.dynamic()[0].body.material, Material::Matte);
    assert!(!game.lights().iter().any(|light| light.key == WEST));
    assert_eq!(game.lights(), &before[1..]);
    assert!(matches!(game.sounds(), [Cue::Off]));
    game.reset_view();
    assert_eq!(game.overlay().interact, None);
    assert!(!game.lamp().lit);
    assert!(game.sounds().is_empty());
    game.set_view(preset('B').unwrap());
    assert_eq!(game.overlay().interact, Some("点亮"));
    press(&mut game, 1);
    assert_eq!(game.dynamic()[0].revision, 2);
    assert_eq!(game.dynamic()[0].body, original.body);
    assert_eq!(game.lights(), before);
    assert_eq!(game.scenery(), scenery);
    assert_eq!(game.time(), 0.);
    assert_eq!(Valley::default().lamp().toggle_count, 0);
}

#[test]
fn reference_cameras_and_environment_clock_are_reproducible() {
    let mut game = Valley::default();
    assert_eq!(preset('A'), Some(game.camera()));
    assert_eq!(preset('Z'), None);
    assert!(!game.select_view(0));
    assert!(!game.select_view(5));
    assert!(game.select_view(1));
    assert_eq!(preset('A'), Some(game.camera()));
    for (index, id, target) in [
        (2, 'B', Vec3::new(-3.87, 2.64, -4.14)),
        (3, 'C', Vec3::new(0., 0.55, -5.3)),
        (4, 'D', Vec3::new(1., 1.6, -5.5)),
    ] {
        let camera = preset(id).unwrap();
        assert!(game.select_view(index));
        assert_eq!(game.camera(), camera);
        assert_eq!(camera.vertical_fov, 1.06);
        assert!(
            camera
                .direction()
                .distance((target - camera.eye).normalize())
                < 1e-5
        );
        assert!(game.lights().len() <= 4);
    }
    game.set_view(preset('C').unwrap());
    let input = Input::default();
    for number in 0..60 {
        if number == 30 {
            assert_eq!(game.time(), 0.5);
        }
        game.tick(Tick {
            number,
            input: &input,
        });
    }
    assert_eq!(game.time(), 1.);
    assert_eq!(game.camera(), preset('C').unwrap());
    game.freeze_time(true);
    game.tick(Tick {
        number: 60,
        input: &input,
    });
    assert_eq!(game.time(), 1.);
    game.freeze_time(false);
    game.tick(Tick {
        number: 61,
        input: &input,
    });
    assert_eq!(game.time(), 61. / 60.);
}
