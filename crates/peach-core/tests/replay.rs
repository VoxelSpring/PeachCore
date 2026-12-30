use glam::{Vec2, Vec3};
use peach_core::{Action, Button, Camera, Clock, Input, Ray};
use std::time::Duration;

fn replay(fps: u64) -> Vec<(u64, Input)> {
    let mut clock = Clock::default();
    let mut log = vec![];
    let events = [
        (0, Action::Key(Button::Primary, true)),
        (10, Action::Key(Button::Forward, true)),
        (50, Action::Look(Vec2::new(0.5, 0.2))),
        (140, Action::Stick(Vec2::X)),
        (315, Action::Key(Button::Forward, false)),
        (401, Action::Key(Button::Secondary, true)),
        (401, Action::Key(Button::Secondary, false)),
        (930, Action::Stick(Vec2::ZERO)),
    ];
    let mut feed = events.into_iter().peekable();
    for frame in 1..=fps {
        let now = Duration::from_nanos(frame * 1_000_000_000 / fps);
        while feed
            .peek()
            .is_some_and(|(ms, _)| Duration::from_millis(*ms) <= now)
        {
            let (ms, event) = feed.next().unwrap();
            clock.push(Duration::from_millis(ms), event);
        }
        clock.advance(now, |step| log.push((step.number, step.input.clone())));
    }
    log
}

#[test]
fn replay_is_independent_of_render_rate() {
    let baseline = replay(60);
    for fps in [30, 59, 120, 144] {
        assert_eq!(replay(fps), baseline);
    }
    assert_eq!(baseline.len(), 60);
    assert_eq!(baseline[3].1.look, Vec2::new(0.5, 0.2));
    assert_eq!(
        baseline
            .iter()
            .filter(|(_, i)| i.look != Vec2::ZERO)
            .count(),
        1
    );
    assert_eq!(
        baseline[24].1.edges,
        [(Button::Secondary, true), (Button::Secondary, false)]
    );
    assert_eq!(
        baseline
            .iter()
            .filter(|(n, i)| n % 6 == 0 && i.held(Button::Primary))
            .count(),
        10
    );
}

#[test]
fn overload_retains_edges_and_reset_clears_pending_and_held_controls() {
    let mut clock = Clock::default();
    clock.push(Duration::from_millis(12), Action::Key(Button::Up, true));
    clock.push(Duration::ZERO, Action::Key(Button::Primary, true));
    clock.push(Duration::from_secs(2), Action::Key(Button::Forward, true));
    let f = clock.advance(Duration::from_secs(1), |s| {
        assert_eq!(s.input.edges.len(), if s.number == 0 { 2 } else { 0 });
        assert!(s.input.held(Button::Primary));
    });
    assert_eq!((f.steps, f.skipped), (4, 56));
    clock.reset(Duration::from_secs(10));
    let f = clock.advance(Duration::from_millis(10017), |s| {
        assert_eq!(s.number, 4);
        assert_eq!(s.input, &Input::default());
    });
    assert_eq!(f.steps, 1);
}

#[test]
fn aim_stays_centered_at_different_aspect_ratios() {
    let camera = Camera {
        eye: Vec3::new(2., 3., 4.),
        yaw: 0.53,
        pitch: -0.2,
        vertical_fov: 1.0,
    };
    for aspect in [16. / 9., 20. / 9., 4. / 3.] {
        let clip = camera
            .view_projection(aspect)
            .project_point3(camera.eye + camera.direction() * 12.);
        assert!(clip.truncate().length() < 0.00001 && (0.0..1.0).contains(&clip.z));
    }
}

#[test]
fn rays_use_metric_distance_and_handle_parallel_axes() {
    let ray = Ray::new(Vec3::ZERO, -Vec3::Z * 2., 12.).unwrap();
    let box_at = |z: f32| ray.hit_box(Vec3::new(-1., -1., -z - 1.), Vec3::new(1., 1., -z));
    assert_eq!(box_at(4.).unwrap().normal, Vec3::Z);
    assert_eq!(box_at(12.).unwrap().distance, 12.);
    assert!(box_at(12.1).is_none());
    assert!(ray.hit_box(Vec3::ONE, Vec3::splat(3.)).is_none());
    assert!(Ray::new(Vec3::ZERO, Vec3::ZERO, 4.).is_none());
    assert_eq!(ray.hit_box(-Vec3::ONE, Vec3::ONE).unwrap().distance, 0.);
}
