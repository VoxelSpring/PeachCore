use super::*;
use crate::Cuboid;
use crate::ui::{UiEvent, Widget};
use glam::Vec3;
use peach_core::{Input, Tick};

#[derive(Default)]
struct TestGame {
    resets: usize,
    fps: bool,
    pointer_ui: bool,
    view: u8,
    steps: u32,
    suspends: Vec<u32>,
    travel: f32,
    overlay: crate::Overlay,
    widgets: Vec<Widget>,
    events: Vec<UiEvent>,
}
impl Game for TestGame {
    fn widgets(&self) -> &[Widget] {
        &self.widgets
    }
    fn ui_event(&mut self, event: UiEvent) {
        self.events.push(event);
        if let UiEvent::Change(id, value) = event {
            self.widgets
                .iter_mut()
                .find(|w| w.id == id)
                .unwrap()
                .set_value(value);
        }
    }
    fn first_person(&self) -> bool {
        self.fps
    }
    fn pointer_ui(&self) -> bool {
        self.pointer_ui
    }
    fn select_view(&mut self, index: u8) -> bool {
        if self.fps {
            return false;
        }
        self.view = index;
        true
    }
    fn overlay(&self) -> crate::Overlay {
        self.overlay
    }
    fn scenery(&self) -> &[Cuboid] {
        &[]
    }
    fn tick(&mut self, step: Tick<'_>) {
        self.steps += 1;
        self.travel += step.input.movement().y * Tick::SECONDS;
    }
    fn time(&self) -> f32 {
        self.steps as f32 * Tick::SECONDS
    }
    fn camera(&self) -> Camera {
        Camera {
            eye: Vec3::X * (self.view as f32 + self.travel),
            yaw: 0.,
            pitch: 0.,
            vertical_fov: 1.,
        }
    }
    fn reset_view(&mut self) {
        self.resets += 1;
    }
    fn suspend(&mut self) {
        self.suspends.push(self.steps);
    }
}
fn host() -> Host<TestGame> {
    let mut host = Host::new(TestGame::default());
    host.focus(true);
    host
}
fn fps() -> Host<TestGame> {
    let mut host = Host::new(TestGame {
        fps: true,
        ..TestGame::default()
    });
    host.focus(true);
    host.sync_overlay();
    host
}
fn input(host: &mut Host<TestGame>, milliseconds: u64) -> Input {
    let mut input = Input::default();
    host.clock.advance(
        host.origin.elapsed() + Duration::from_millis(milliseconds),
        |step| {
            let look = input.look;
            let mut edges = std::mem::take(&mut input.edges);
            input = step.input.clone();
            input.look += look;
            edges.append(&mut input.edges);
            input.edges = edges;
        },
    );
    input
}
const SIZE: Vec2 = Vec2::new(640., 360.);

#[test]
fn platform_suspension_flushes_current_game_state_before_becoming_inactive() {
    let mut host = fps();
    host.captured = true;
    host.clock.reset(Duration::ZERO);
    host.key(KeyCode::KeyW, true);
    host.sample(Duration::from_millis(50));
    let steps = host.game.steps;
    assert!(steps > 0);
    assert!(host.game.suspends.is_empty());

    host.suspend();
    assert_eq!(host.game.suspends, [steps]);
    assert!(!host.active());
    assert!(!host.captured);
    assert!(host.display.is_none());
    assert!(host.buttons.is_empty());
    host.sample(Duration::from_secs(1));
    assert_eq!(host.game.steps, steps);
    assert_eq!(input(&mut host, 20), Input::default());
}

#[test]
fn high_refresh_samples_smooth_camera_and_effects_without_extra_ticks() {
    let mut baseline = None;
    for fps in [60, 120, 144] {
        let mut host = host();
        host.clock.reset(Duration::ZERO);
        host.clock
            .push(Duration::ZERO, Action::Key(Button::Forward, true));
        let mut samples = Vec::new();
        for frame in 1..=fps {
            let now = Duration::from_nanos((frame * 1_000_000_000_u64).div_ceil(fps));
            samples.push(host.sample(now));
        }
        assert_eq!(host.game.steps, 60);
        let final_position = host.game.camera().eye;
        assert!((final_position.x - 1.).abs() < 0.00001);
        if let Some(expected) = baseline {
            assert_eq!(final_position, expected);
        } else {
            baseline = Some(final_position);
        }
        if fps == 120 {
            for pair in samples[1..].windows(2) {
                assert!(pair[1].0.eye.x > pair[0].0.eye.x);
                assert!(pair[1].1 > pair[0].1);
            }
            assert!((samples[2].0.eye.x - Tick::SECONDS * 0.5).abs() < 0.00001);
        }
        host.hud.paused = true;
        let paused = host.sample(Duration::from_secs(2));
        assert_eq!(host.sample(Duration::from_secs(3)), paused);
        assert_eq!(host.game.steps, 60);
    }
}

#[test]
fn game_buttons_require_release_on_the_same_id_without_leaking_shots() {
    use TouchPhase::*;
    let mut host = fps();
    let at = Vec2::new(88., 96.);
    host.game.widgets.push(Widget::button("bag", "背包"));
    host.pointer(Pointer::Mouse, Started, at, SIZE);
    host.pointer(Pointer::Mouse, Ended, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Mouse, Started, at, SIZE);
    host.game.widgets[0].id = "shop";
    host.sync_overlay();
    host.pointer(Pointer::Mouse, Ended, at, SIZE);
    assert!(host.game.events.is_empty());
    host.pointer(Pointer::Mouse, Started, at, SIZE);
    host.pointer(Pointer::Mouse, Ended, at, SIZE);
    assert_eq!(host.game.events, [UiEvent::Click("shop")]);
    assert_eq!(input(&mut host, 20), Input::default());
    host.captured = true;
    host.pointer(Pointer::Mouse, Started, at, SIZE);
    assert!(input(&mut host, 40).pressed(Button::Primary));
    host.key(KeyCode::Tab, true);
    assert!(!host.captured);
    host.key(KeyCode::Enter, true);
    assert_eq!(host.game.events.len(), 2);
    host.pointer(Pointer::Touch(1), Started, at, SIZE);
    host.pointer(Pointer::Touch(1), Cancelled, at, SIZE);
    host.pointer(Pointer::Touch(2), Started, at, SIZE);
    host.pointer(Pointer::Touch(2), Ended, at, SIZE);
    assert_eq!(host.game.events.len(), 3);
    assert_eq!(input(&mut host, 20), Input::default());
}

#[test]
fn game_slider_follows_its_finger_and_releases_on_pause() {
    use TouchPhase::*;
    let mut host = host();
    host.game.widgets = vec![
        Widget::label("title", "背包"),
        Widget::slider("gain", "音量", 0.5).place([0.; 2], [180., 72.], [144., 48.]),
    ];
    let at = Vec2::new(252., 96.);
    let owner = Pointer::Touch(1);
    host.pointer(owner, Started, at, SIZE);
    host.pointer(Pointer::Touch(2), Started, at + Vec2::X * 60., SIZE);
    host.pointer(Pointer::Touch(2), Ended, Vec2::ZERO, SIZE);
    assert!(host.game.events.is_empty());
    host.pointer(owner, Moved, at + Vec2::X * 200., SIZE);
    host.pointer(owner, Moved, at - Vec2::X * 200., SIZE);
    assert_eq!(
        host.game.events,
        [UiEvent::Change("gain", 1.), UiEvent::Change("gain", 0.)]
    );
    host.toggle_menu();
    host.toggle_menu();
    host.pointer(owner, Ended, at, SIZE);
    assert_eq!(host.game.events.len(), 2);
    assert_eq!(input(&mut host, 20), Input::default());
    host.key(KeyCode::Tab, true);
    host.key(KeyCode::ArrowRight, true);
    assert_eq!(
        host.game.events.last(),
        Some(&UiEvent::Change("gain", 0.05))
    );
    host.game.overlay.results = Some(crate::Results::default());
    host.sync_overlay();
    host.key(KeyCode::ArrowRight, true);
    assert_eq!(host.game.events.len(), 3);
}

#[test]
fn held_keys_release_and_focus_discards_stale_input() {
    let mut host = host();
    host.key(KeyCode::KeyW, true);
    assert!(input(&mut host, 20).held(Button::Forward));
    assert!(input(&mut host, 40).held(Button::Forward));
    host.key(KeyCode::KeyW, false);
    assert!(!input(&mut host, 60).held(Button::Forward));
    host.key(KeyCode::KeyW, true);
    host.focus(false);
    host.key(KeyCode::KeyD, true);
    host.focus(true);
    assert_eq!(input(&mut host, 20).movement(), Vec2::ZERO);
}

#[test]
fn two_fingers_keep_independent_stick_and_look_ownership() {
    let mut host = host();
    let center = Hud::stick_center(SIZE);
    let look = Vec2::new(450., 170.);
    host.pointer(
        Pointer::Touch(1),
        TouchPhase::Started,
        center + Vec2::X * 20.,
        SIZE,
    );
    host.pointer(Pointer::Touch(2), TouchPhase::Started, look, SIZE);
    host.pointer(
        Pointer::Touch(2),
        TouchPhase::Moved,
        look + Vec2::X * 10.,
        SIZE,
    );
    let state = input(&mut host, 20);
    assert!(state.movement().x > 0.);
    assert!(state.look.x > 0.);
    host.pointer(Pointer::Touch(2), TouchPhase::Ended, look, SIZE);
    assert!(input(&mut host, 40).movement().x > 0.);
    host.pointer(Pointer::Touch(1), TouchPhase::Cancelled, center, SIZE);
    assert_eq!(input(&mut host, 60).movement(), Vec2::ZERO);
    assert!(host.look.is_none());
    assert!(host.touches.is_empty());
}

#[test]
fn closing_menu_consumes_touch_and_emulated_mouse() {
    let mut host = host();
    host.key(KeyCode::Escape, true);
    host.pointer(
        Pointer::Touch(1),
        TouchPhase::Started,
        SIZE * 0.5 + Vec2::new(56., 59.),
        SIZE,
    );
    assert!(!host.hud.paused);
    host.pointer(Pointer::Touch(1), TouchPhase::Moved, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Touch(1), TouchPhase::Ended, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Mouse, TouchPhase::Started, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Mouse, TouchPhase::Moved, Vec2::splat(20.), SIZE);
    assert!(host.look.is_none());
    assert_eq!(input(&mut host, 20).look, Vec2::ZERO);
}

#[test]
fn pause_and_resume_clear_held_keys_pending_motion_and_time() {
    let mut host = host();
    host.key(KeyCode::KeyW, true);
    host.pointer(Pointer::Mouse, TouchPhase::Started, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Mouse, TouchPhase::Moved, Vec2::splat(20.), SIZE);
    host.key(KeyCode::Escape, true);
    host.key(KeyCode::KeyD, true);
    host.key(KeyCode::Escape, true);
    let state = input(&mut host, 20);
    assert_eq!(state.movement(), Vec2::ZERO);
    assert_eq!(state.look, Vec2::ZERO);
    host.key(KeyCode::KeyW, true);
    assert!(input(&mut host, 40).held(Button::Forward));
    host.suspend();
    host.focus(true);
    assert_eq!(input(&mut host, 20).movement(), Vec2::ZERO);
}

#[test]
fn paused_overlay_slider_and_reset_never_move_the_game() {
    let mut host = host();
    host.toggle_menu();
    host.pointer(Pointer::Touch(1), TouchPhase::Started, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Touch(1), TouchPhase::Moved, Vec2::splat(40.), SIZE);
    assert!(host.look.is_none());
    assert!(host.stick.is_none());
    let slider = SIZE * 0.5 + Vec2::Y * 2.;
    host.pointer(Pointer::Touch(2), TouchPhase::Started, slider, SIZE);
    host.pointer(
        Pointer::Touch(2),
        TouchPhase::Moved,
        slider + Vec2::X * 200.,
        SIZE,
    );
    assert_eq!(host.hud.sensitivity, 1.5);
    host.pointer(Pointer::Touch(2), TouchPhase::Ended, slider, SIZE);
    assert!(host.slider.is_none());
    host.pointer(
        Pointer::Touch(3),
        TouchPhase::Started,
        SIZE * 0.5 + Vec2::new(-56., 59.),
        SIZE,
    );
    assert_eq!(host.game.resets, 1);
    // Reset affects the view, not the device preferences.
    assert_eq!(host.hud.sensitivity, 1.5);
    assert!(host.hud.paused);
    let state = input(&mut host, 20);
    assert_eq!(state.look, Vec2::ZERO);
    assert_eq!(state.movement(), Vec2::ZERO);
}

#[test]
fn keyboard_interaction_is_edge_driven_and_ignores_paused_or_stale_actions() {
    let mut host = host();
    host.game.overlay.interact = Some("熄灭");
    host.sync_overlay();
    assert_eq!(host.hud.overlay.interact, Some("熄灭"));
    host.key(KeyCode::KeyF, true);
    assert_eq!(input(&mut host, 20).edges, [(Button::Interact, true)]);
    for i in 2..=30 {
        host.key(KeyCode::KeyF, true);
        let held = input(&mut host, i * 20);
        assert!(held.held(Button::Interact));
        assert!(held.edges.is_empty());
    }
    host.key(KeyCode::KeyF, false);
    host.key(KeyCode::KeyF, true);
    assert_eq!(
        input(&mut host, 640).edges,
        [(Button::Interact, false), (Button::Interact, true)]
    );
    host.key(KeyCode::Escape, true);
    assert_eq!(host.hud.overlay.interact, None);
    host.key(KeyCode::KeyF, true);
    host.key(KeyCode::Escape, true);
    assert_eq!(input(&mut host, 20), Input::default());
    host.key(KeyCode::KeyF, true);
    host.focus(false);
    host.sync_overlay();
    assert_eq!(host.hud.overlay.interact, None);
    host.key(KeyCode::KeyF, true);
    host.focus(true);
    assert_eq!(input(&mut host, 20), Input::default());
}

#[test]
fn interaction_button_releases_even_when_the_prompt_disappears() {
    let mut host = host();
    let action = SIZE - Vec2::new(80., 66.);
    host.game.overlay.interact = Some("点亮");
    host.sync_overlay();
    host.pointer(Pointer::Touch(1), TouchPhase::Started, action, SIZE);
    host.key(KeyCode::KeyF, true);
    host.key(KeyCode::KeyF, false);
    let held = input(&mut host, 20);
    assert_eq!(held.edges, [(Button::Interact, true)]);
    assert!(held.held(Button::Interact));
    host.game.overlay.interact = None;
    host.sync_overlay();
    host.pointer(Pointer::Touch(1), TouchPhase::Ended, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Mouse, TouchPhase::Started, action, SIZE);
    assert_eq!(input(&mut host, 40).edges, [(Button::Interact, false)]);
    assert!(host.look.is_none());
}

#[test]
fn camera_presets_are_discrete_and_suppressed_by_menus() {
    let mut host = host();
    for (i, key) in [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4]
        .into_iter()
        .enumerate()
    {
        host.key(KeyCode::KeyW, true);
        host.key(key, true);
        assert_eq!(host.game.view, i as u8 + 1);
        assert_eq!(host.previous, host.game.camera());
        assert_eq!(input(&mut host, 20), Input::default());
    }
    host.toggle_menu();
    host.key(KeyCode::F2, true);
    assert_eq!(host.game.view, 4);
}

#[test]
fn menu_focus_and_drag_survive_input_changes_but_release_on_focus_loss() {
    let mut host = host();
    host.toggle_menu();
    host.key(KeyCode::ArrowRight, true);
    assert!(host.hud.sensitivity > 1.);
    host.key(KeyCode::Tab, true);
    assert_eq!(host.hud.focused(), Control::Quality);
    host.key(KeyCode::Enter, true);
    assert!(host.hud.low_quality);
    host.key(KeyCode::ArrowDown, true);
    host.key(KeyCode::Enter, true);
    assert!(host.hud.reduced_motion);
    host.key(KeyCode::Tab, true);
    host.key(KeyCode::ArrowRight, true);
    assert!(host.hud.ui_scale > 1.);
    let slider = SIZE * 0.5 + Vec2::Y * 2.;
    host.pointer(Pointer::Mouse, TouchPhase::Started, slider, SIZE);
    host.pointer(
        Pointer::Mouse,
        TouchPhase::Moved,
        slider - Vec2::X * 190.,
        SIZE,
    );
    assert_eq!(host.hud.sensitivity, 0.5);
    host.focus(false);
    host.focus(true);
    host.pointer(Pointer::Mouse, TouchPhase::Moved, slider, SIZE * 1.5);
    assert_eq!(host.hud.sensitivity, 0.5);
    assert_eq!(host.hud.focused(), Control::Slider);
    host.toggle_menu();
    assert_eq!(input(&mut host, 20), Input::default());
}

#[test]
fn first_person_bindings_replace_flight_and_look_only_while_captured() {
    let mut host = fps();
    assert!(host.hud.cursor_free);
    host.relative_motion(Vec2::splat(100.));
    // No actual window: the capture attempt fails and cannot deliver a shot.
    host.pointer(Pointer::Mouse, TouchPhase::Started, SIZE * 0.5, SIZE);
    assert_eq!(input(&mut host, 20), Input::default());
    host.captured = true;
    host.relative_motion(Vec2::new(20., -30.));
    host.pointer(Pointer::Mouse, TouchPhase::Started, SIZE * 0.5, SIZE);
    host.pointer(Pointer::RightMouse, TouchPhase::Started, SIZE * 0.5, SIZE);
    host.key(KeyCode::KeyR, true);
    host.key(KeyCode::KeyQ, true);
    host.key(KeyCode::Space, true);
    let state = input(&mut host, 40);
    assert!(state.look.x > 0. && state.look.y < 0.);
    for button in [
        Button::Primary,
        Button::Secondary,
        Button::Reload,
        Button::SwitchWeapon,
        Button::Jump,
    ] {
        assert!(state.pressed(button));
    }
    assert!(!state.held(Button::Down));
    assert_eq!(host.game.resets, 0);
    host.toggle_menu();
    assert!(!host.captured);
    host.relative_motion(Vec2::splat(500.));
    host.pointer(
        Pointer::Mouse,
        TouchPhase::Started,
        SIZE * 0.5 + Vec2::new(56., 59.),
        SIZE,
    );
    assert!(!host.hud.paused);
    assert_eq!(input(&mut host, 20), Input::default());
}

#[test]
fn touch_fire_and_jump_have_independent_owners_and_cancel_safely() {
    let mut host = fps();
    let fire = SIZE - Vec2::new(44., 98.);
    let jump = SIZE - Vec2::new(44., 42.);
    host.pointer(Pointer::Touch(1), TouchPhase::Started, fire, SIZE);
    host.pointer(Pointer::Touch(2), TouchPhase::Started, jump, SIZE);
    host.pointer(Pointer::Touch(2), TouchPhase::Ended, fire, SIZE);
    let state = input(&mut host, 20);
    assert!(state.held(Button::Primary));
    assert!(state.pressed(Button::Jump));
    assert!(!state.held(Button::Jump));
    host.pointer(
        Pointer::Touch(1),
        TouchPhase::Cancelled,
        Vec2::splat(f32::NAN),
        SIZE,
    );
    assert!(!input(&mut host, 40).held(Button::Primary));
}

#[test]
fn results_consume_retry_and_require_release_before_the_next_shot() {
    let mut host = fps();
    host.captured = true;
    host.pointer(Pointer::Mouse, TouchPhase::Started, Vec2::ZERO, SIZE);
    host.game.overlay.results = Some(crate::Results::default());
    host.sync_overlay();
    assert!(!host.captured);
    host.key(KeyCode::Enter, true);
    assert_eq!(input(&mut host, 20).edges, [(Button::Retry, true)]);
    host.game.overlay.results = None;
    host.sync_overlay();
    host.captured = true;
    host.pointer(Pointer::Mouse, TouchPhase::Started, Vec2::ZERO, SIZE);
    assert_eq!(input(&mut host, 20), Input::default());
    host.key(KeyCode::Enter, false);
    host.pointer(Pointer::Mouse, TouchPhase::Ended, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Mouse, TouchPhase::Started, Vec2::ZERO, SIZE);
    assert!(input(&mut host, 40).pressed(Button::Primary));
}

#[test]
fn switching_from_drag_to_touch_keeps_the_keyboard_owner() {
    let mut host = host();
    host.game.overlay.interact = Some("熄灭");
    host.sync_overlay();
    host.key(KeyCode::KeyF, true);
    host.pointer(Pointer::Mouse, TouchPhase::Started, SIZE * 0.5, SIZE);
    assert!(input(&mut host, 20).pressed(Button::Interact));
    assert!(host.look.is_some());
    let action = SIZE - Vec2::new(80., 66.);
    host.pointer(Pointer::Touch(2), TouchPhase::Started, action, SIZE);
    assert!(host.look.is_none());
    host.pointer(Pointer::Touch(2), TouchPhase::Ended, action, SIZE);
    let state = input(&mut host, 40);
    assert!(state.edges.is_empty());
    assert!(state.held(Button::Interact));
    host.key(KeyCode::KeyF, false);
    assert_eq!(input(&mut host, 60).edges, [(Button::Interact, false)]);
}

#[test]
fn pointer_ui_releases_captured_buttons_without_repeating_its_opening_key() {
    let mut host = fps();
    host.captured = true;
    host.pointer(Pointer::Mouse, TouchPhase::Started, SIZE * 0.5, SIZE);
    host.pointer(Pointer::RightMouse, TouchPhase::Started, SIZE * 0.5, SIZE);
    host.key(KeyCode::KeyR, true);
    let state = input(&mut host, 20);
    assert!(state.held(Button::Primary));
    assert!(state.held(Button::Secondary));
    assert!(state.pressed(Button::Reload));

    host.game.pointer_ui = true;
    host.sync_overlay();
    assert!(!host.captured);
    assert!(host.hud.pointer_ui);
    assert!(!host.hud.cursor_free);
    assert_eq!(host.buttons, [(Source::Key(KeyCode::KeyR), Button::Reload)]);
    host.relative_motion(Vec2::splat(100.));
    let state = input(&mut host, 40);
    assert!(!state.held(Button::Primary));
    assert!(!state.held(Button::Secondary));
    assert!(state.held(Button::Reload));
    assert!(!state.pressed(Button::Reload));
    assert_eq!(state.look, Vec2::ZERO);
    host.sync_overlay();
    assert!(input(&mut host, 60).edges.is_empty());
    host.key(KeyCode::KeyR, false);
    assert!(!input(&mut host, 80).held(Button::Reload));
}

#[test]
fn pointer_ui_cancels_touch_world_owners_until_their_physical_release() {
    let mut host = fps();
    let center = Hud::stick_center(SIZE);
    let fire = SIZE - Vec2::new(44., 98.);
    host.pointer(Pointer::Touch(1), TouchPhase::Started, center, SIZE);
    host.pointer(
        Pointer::Touch(1),
        TouchPhase::Moved,
        center + Vec2::X * 30.,
        SIZE,
    );
    host.pointer(Pointer::Touch(2), TouchPhase::Started, fire, SIZE);
    let state = input(&mut host, 20);
    assert!(state.movement().x > 0.);
    assert!(state.held(Button::Primary));

    host.game.pointer_ui = true;
    host.sync_overlay();
    assert!(host.stick.is_none());
    assert!(host.look.is_none());
    assert_eq!(host.hud.stick, Vec2::ZERO);
    assert_eq!(host.touches.len(), 2);
    let state = input(&mut host, 40);
    assert_eq!(state.movement(), Vec2::ZERO);
    assert!(!state.held(Button::Primary));
    host.pointer(Pointer::Touch(1), TouchPhase::Moved, Vec2::ZERO, SIZE);
    host.pointer(Pointer::Touch(2), TouchPhase::Ended, fire, SIZE);
    host.pointer(Pointer::Touch(1), TouchPhase::Cancelled, center, SIZE);
    assert!(host.touches.is_empty());
    assert_eq!(input(&mut host, 60), Input::default());
}

#[test]
fn pointer_ui_ignores_world_gestures_but_keeps_widgets_keyboard_and_system_menu() {
    let mut host = fps();
    host.game.pointer_ui = true;
    host.game.widgets = vec![Widget::button("material", "木材")];
    host.sync_overlay();
    let blank = SIZE * 0.5;
    for owner in [Pointer::Mouse, Pointer::RightMouse, Pointer::Touch(1)] {
        host.pointer(owner, TouchPhase::Started, blank, SIZE);
        host.pointer(owner, TouchPhase::Moved, blank + Vec2::splat(30.), SIZE);
        host.pointer(owner, TouchPhase::Ended, blank, SIZE);
    }
    assert!(!host.captured);
    assert!(host.look.is_none());
    assert!(host.stick.is_none());
    assert_eq!(input(&mut host, 20), Input::default());

    let material = Vec2::new(88., 96.);
    host.pointer(Pointer::Touch(2), TouchPhase::Started, material, SIZE);
    host.pointer(Pointer::Touch(2), TouchPhase::Ended, material, SIZE);
    assert_eq!(host.game.events, [UiEvent::Click("material")]);
    host.key(KeyCode::Tab, true);
    host.key(KeyCode::Enter, true);
    assert_eq!(host.game.events.len(), 2);
    host.key(KeyCode::Escape, true);
    assert!(host.hud.paused);
    host.key(KeyCode::Escape, true);
    assert!(!host.hud.paused);
    assert!(host.game.pointer_ui);
    assert!(!host.captured);
    assert_eq!(input(&mut host, 40), Input::default());
}

#[test]
fn closing_pointer_ui_leaves_the_first_resume_click_without_a_world_action() {
    let mut host = fps();
    host.game.pointer_ui = true;
    host.sync_overlay();
    host.game.pointer_ui = false;
    host.sync_overlay();
    assert!(!host.hud.pointer_ui);
    assert!(!host.captured);
    assert!(host.hud.cursor_free);
    let at = SIZE * 0.5;
    host.pointer(Pointer::Mouse, TouchPhase::Started, at, SIZE);
    // There is no native window in this unit test, so capture cannot succeed.
    // This gesture must still be consumed before any world button is queued.
    assert_eq!(input(&mut host, 20), Input::default());
    host.pointer(Pointer::Mouse, TouchPhase::Ended, at, SIZE);
    host.captured = true;
    host.pointer(Pointer::Mouse, TouchPhase::Started, at, SIZE);
    assert!(input(&mut host, 40).pressed(Button::Primary));
    host.focus(false);
    assert!(!host.captured);
    host.pointer(Pointer::Mouse, TouchPhase::Started, at, SIZE);
    assert_eq!(input(&mut host, 60), Input::default());
}
