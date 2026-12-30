use crate::{
    Game, Hud, Result,
    gpu::{Gpu, adapter},
    hud::Control,
};
use glam::Vec2;
use peach_core::{Action, Button, Camera, Clock};
use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

struct Display {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    window: Arc<Window>,
    first_frame: bool,
}

impl Display {
    fn new(window: Arc<Window>, game: &impl Game) -> Result<Self> {
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone())?;
        let adapter = adapter(&instance, Some(&surface))?;
        let PhysicalSize { width, height } = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or("no compatible surface")?;
        if let Some(srgb) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|format| format.has_srgb_suffix())
        {
            config.format = srgb;
        }
        let gpu = Gpu::new(
            &adapter,
            config.format,
            config.width,
            config.height,
            game.scenery(),
        )?;
        if width > 0 && height > 0 {
            surface.configure(&gpu.device, &config);
        }
        Ok(Self {
            surface,
            config,
            gpu,
            window,
            first_frame: true,
        })
    }
    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width > 0 && size.height > 0 {
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(&self.gpu.device, &self.config);
            self.gpu.resize(size.width, size.height);
        }
    }
    fn draw(&mut self, camera: Camera, hud: &Hud) -> Result<bool> {
        let (frame, resize) = match self.surface.get_current_texture() {
            Frame::Success(frame) => (frame, false),
            Frame::Suboptimal(frame) => (frame, true),
            Frame::Lost => return Ok(false),
            Frame::Outdated => {
                self.resize(self.window.inner_size());
                return Ok(true);
            }
            Frame::Timeout | Frame::Occluded => return Ok(true),
            Frame::Validation => return Err("surface validation failed".into()),
        };
        self.gpu
            .draw(&frame.texture.create_view(&Default::default()), camera, hud);
        self.window.pre_present_notify();
        self.gpu.queue.present(frame);
        if self.first_frame {
            self.first_frame = false;
            eprintln!(
                "PeachCore first frame presented: {}x{} {:?}",
                self.config.width, self.config.height, self.config.format
            );
        }
        if resize {
            self.resize(self.window.inner_size());
        }
        Ok(true)
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Pointer {
    Mouse,
    Touch(u64),
}
struct Host<G> {
    game: G,
    previous: Camera,
    display: Option<Display>,
    window: Option<Arc<Window>>,
    occluded: bool,
    touches: HashSet<u64>,
    last_touch: Option<Instant>,
    error: Option<Box<dyn std::error::Error>>,
    origin: Instant,
    clock: Clock,
    hud: Hud,
    focused: bool,
    cursor: Vec2,
    look: Option<(Pointer, Vec2)>,
    stick: Option<Pointer>,
    slider: Option<Pointer>,
}

impl<G: Game> Host<G> {
    fn clear_input(&mut self) {
        self.clock.reset(self.origin.elapsed());
        self.previous = self.game.camera();
        self.look = None;
        self.stick = None;
        self.slider = None;
        self.hud.stick = Vec2::ZERO;
    }
    fn toggle_menu(&mut self) {
        self.hud.paused = !self.hud.paused;
        self.clear_input();
    }
    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        self.touches.clear();
        self.clear_input();
    }
    fn suspend(&mut self) {
        self.display = None;
        self.focus(false);
    }
    fn key(&mut self, key: KeyCode, down: bool) {
        use KeyCode::*;
        if !self.focused || self.occluded {
            return;
        }
        if matches!(key, Escape | BrowserBack) {
            if down {
                self.toggle_menu();
            }
            return;
        }
        if self.hud.paused {
            return;
        }
        let button = match key {
            KeyW => Button::Forward,
            KeyA => Button::Left,
            KeyS => Button::Back,
            KeyD => Button::Right,
            KeyE => Button::Up,
            KeyQ => Button::Down,
            KeyR if down => {
                self.game.reset_view();
                self.clear_input();
                return;
            }
            _ => return,
        };
        if down && self.stick.is_none() && self.look.is_none() {
            self.hud.touch = false;
        }
        self.clock
            .push(self.origin.elapsed(), Action::Key(button, down));
    }
    fn pointer(&mut self, id: Pointer, phase: TouchPhase, p: Vec2, size: Vec2) {
        // winit 0.30 has no synthetic flag for mouse events. Some platforms
        // emulate a click shortly after the final touch ends.
        if let Pointer::Touch(touch) = id {
            self.last_touch = Some(Instant::now());
            if phase == TouchPhase::Started {
                if self.stick == Some(Pointer::Mouse)
                    || self.slider == Some(Pointer::Mouse)
                    || matches!(self.look, Some((Pointer::Mouse, _)))
                {
                    self.clear_input();
                }
                self.touches.insert(touch);
            } else if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                self.touches.remove(&touch);
            }
        } else if !self.touches.is_empty()
            || self
                .last_touch
                .is_some_and(|at| at.elapsed() < Duration::from_millis(250))
        {
            return;
        }
        if !self.focused || self.occluded || !p.is_finite() {
            return;
        }
        if phase == TouchPhase::Started {
            self.hud.touch = matches!(id, Pointer::Touch(_)) || self.stick.is_some();
            match self.hud.control(p, size) {
                Control::Menu => {
                    self.toggle_menu();
                    return;
                }
                Control::Reset => {
                    self.game.reset_view();
                    self.hud.sensitivity = 1.;
                    self.clear_input();
                }
                Control::Look if self.look.is_none() => self.look = Some((id, p)),
                Control::Stick if self.stick.is_none() => self.stick = Some(id),
                Control::Slider if self.slider.is_none() => self.slider = Some(id),
                _ => {}
            }
        }
        let end = matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
        if self.slider == Some(id) {
            if end {
                self.slider = None;
            } else {
                self.hud.slider(p.x, size);
            }
        }
        if self.stick == Some(id) {
            self.hud.stick = if end {
                self.stick = None;
                Vec2::ZERO
            } else {
                let delta = p - Hud::stick_center(size);
                (Vec2::new(delta.x, -delta.y) / 36.).clamp_length_max(1.)
            };
            self.clock
                .push(self.origin.elapsed(), Action::Stick(self.hud.stick));
        }
        if let Some((owner, last)) = self.look
            && owner == id
        {
            if end {
                self.look = None;
            } else {
                self.look = Some((id, p));
                self.clock.push(
                    self.origin.elapsed(),
                    Action::Look((p - last) * 0.005 * self.hud.sensitivity),
                );
            }
        }
    }
    fn frame(&mut self) -> Result<()> {
        let Some(display) = self.display.as_mut() else {
            return Ok(());
        };
        let sz = display.window.inner_size();
        if self.occluded || sz.width == 0 || sz.height == 0 {
            return Ok(());
        }
        let camera = if self.focused && !self.hud.paused {
            let frame = self.clock.advance(self.origin.elapsed(), |step| {
                self.previous = self.game.camera();
                self.game.tick(step);
            });
            self.previous.interpolate(self.game.camera(), frame.alpha)
        } else {
            self.game.camera()
        };
        if !display.draw(camera, &self.hud)? {
            let win = display.window.clone();
            self.display = None;
            self.display = Some(Display::new(win, &self.game)?);
            self.clear_input();
        }
        Ok(())
    }
}

impl<G: Game> ApplicationHandler for Host<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.display.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("PeachCore · 桃溪");
        #[cfg(not(target_os = "android"))]
        let attrs = attrs.with_inner_size(PhysicalSize::new(1280, 720));
        let window = match self.window.clone() {
            Some(window) => Ok(window),
            None => event_loop
                .create_window(attrs)
                .map(Arc::new)
                .map_err(Into::into),
        };
        let result = window.and_then(|window| {
            self.window = Some(window.clone());
            Display::new(window, &self.game)
        });
        match result {
            Ok(display) => {
                display.window.request_redraw();
                self.display = Some(display);
                self.focused = self
                    .window
                    .as_ref()
                    .is_some_and(|window| window.has_focus());
                self.occluded = false;
                self.clear_input();
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.suspend();
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(display) = self.display.as_mut() else {
            return;
        };
        if display.window.id() != id {
            return;
        }
        let sz = display.window.inner_size();
        let size = Hud::extent(sz.width, sz.height);
        let point = |p: PhysicalPosition<f64>| {
            Vec2::new(p.x as f32, p.y as f32) * (size.y / sz.height.max(1) as f32)
        };
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(new_size) => {
                display.resize(new_size);
                self.clear_input();
            }
            WindowEvent::Focused(f) => {
                self.focus(f);
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                self.clear_input();
            }
            WindowEvent::CursorLeft { .. } => {
                if self.look.is_some_and(|(owner, _)| owner == Pointer::Mouse)
                    || self.stick == Some(Pointer::Mouse)
                    || self.slider == Some(Pointer::Mouse)
                {
                    self.clear_input();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.frame() {
                    self.error = Some(e);
                    event_loop.exit();
                    return;
                }
                if !self.focused
                    || self.occluded
                    || self.hud.paused
                    || sz.width == 0
                    || sz.height == 0
                {
                    return;
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if self.focused && !self.occluded && !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.key(code, event.state.is_pressed());
                }
            }
            WindowEvent::CursorMoved { position, .. } if self.focused => {
                self.cursor = point(position);
                self.pointer(Pointer::Mouse, TouchPhase::Moved, self.cursor, size);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.focused => {
                let phase = if state == ElementState::Pressed {
                    TouchPhase::Started
                } else {
                    TouchPhase::Ended
                };
                self.pointer(Pointer::Mouse, phase, self.cursor, size);
            }
            WindowEvent::Touch(t) if self.focused => {
                self.pointer(Pointer::Touch(t.id), t.phase, point(t.location), size)
            }
            _ => return,
        }
        if let Some(d) = &self.display {
            d.window.request_redraw();
        }
    }
}

pub fn run(
    game: impl Game,
    #[cfg(target_os = "android")] app: winit::platform::android::activity::AndroidApp,
) -> Result<()> {
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "android")]
    {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        builder.with_android_app(app);
    }
    let event_loop = builder.build()?;
    let mut host = Host {
        previous: game.camera(),
        game,
        display: None,
        window: None,
        occluded: false,
        touches: HashSet::new(),
        last_touch: None,
        error: None,
        origin: Instant::now(),
        clock: Clock::default(),
        hud: Hud {
            touch: cfg!(target_os = "android"),
            ..Hud::default()
        },
        focused: false,
        cursor: Vec2::ZERO,
        look: None,
        stick: None,
        slider: None,
    };
    event_loop.run_app(&mut host)?;
    if let Some(error) = host.error {
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cuboid;
    use glam::Vec3;
    use peach_core::{Input, Tick};

    #[derive(Default)]
    struct TestGame {
        resets: usize,
    }
    impl Game for TestGame {
        fn scenery(&self) -> &[Cuboid] {
            &[]
        }
        fn tick(&mut self, _: Tick<'_>) {}
        fn camera(&self) -> Camera {
            Camera {
                eye: Vec3::ZERO,
                yaw: 0.,
                pitch: 0.,
                vertical_fov: 1.,
            }
        }
        fn reset_view(&mut self) {
            self.resets += 1;
        }
    }
    fn host() -> Host<TestGame> {
        let game = TestGame::default();
        Host {
            previous: game.camera(),
            game,
            display: None,
            window: None,
            occluded: false,
            touches: HashSet::new(),
            last_touch: None,
            error: None,
            origin: Instant::now(),
            clock: Clock::default(),
            hud: Hud::default(),
            focused: true,
            cursor: Vec2::ZERO,
            look: None,
            stick: None,
            slider: None,
        }
    }
    fn input(host: &mut Host<TestGame>, milliseconds: u64) -> Input {
        let mut input = Input::default();
        host.clock.advance(
            host.origin.elapsed() + Duration::from_millis(milliseconds),
            |step| {
                let look = input.look;
                input = step.input.clone();
                input.look += look;
            },
        );
        input
    }
    const SIZE: Vec2 = Vec2::new(640., 360.);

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
        assert_eq!(host.hud.sensitivity, 1.);
        assert!(host.hud.paused);
        let state = input(&mut host, 20);
        assert_eq!(state.look, Vec2::ZERO);
        assert_eq!(state.movement(), Vec2::ZERO);
    }
}
