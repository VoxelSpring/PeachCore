use crate::{
    Game, Hud, Result,
    frame::FramePacer,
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
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

mod input;
mod settings;
#[cfg(test)]
mod tests;
mod widgets;

use input::{Pointer, Source};
use settings::Settings;

struct Display {
    performance: crate::performance::Performance,
    show_performance: bool,
    gpu_started: Instant,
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
        let capabilities = surface.get_capabilities(&adapter);
        if let Some(srgb) = capabilities
            .formats
            .into_iter()
            .find(|format| format.has_srgb_suffix())
        {
            config.format = srgb;
        }
        // Mailbox presents the latest completed frame without tearing. Platforms
        // without it keep FIFO synchronization with the display refresh rate.
        config.present_mode = if capabilities
            .present_modes
            .contains(&wgpu::PresentMode::Mailbox)
        {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };
        let gpu = Gpu::new(&adapter, config.format, config.width, config.height, game)?;
        if width > 0 && height > 0 {
            surface.configure(&gpu.device, &config);
        }
        Ok(Self {
            performance: crate::performance::Performance::default(),
            show_performance: false,
            gpu_started: Instant::now(),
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
    fn draw(&mut self, camera: Camera, hud: &Hud, game: &impl Game, time: f32) -> Result<bool> {
        let (frame, resize) = match self.surface.get_current_texture() {
            Frame::Success(frame) => (frame, false),
            Frame::Suboptimal(frame) => (frame, true),
            Frame::Lost => return Ok(false),
            Frame::Outdated => {
                self.resize(self.window.inner_size());
                self.window.request_redraw();
                return Ok(true);
            }
            Frame::Timeout | Frame::Occluded => return Ok(true),
            Frame::Validation => return Err("surface validation failed".into()),
        };
        self.gpu.draw(
            &frame.texture.create_view(&Default::default()),
            camera,
            hud,
            game,
            time,
        );
        self.window.pre_present_notify();
        self.gpu.queue.present(frame);
        if let Some((fps, p95)) = self.performance.presented(self.gpu_started.elapsed())
            && self.show_performance
        {
            let stats = self.gpu.stats();
            self.window.set_title(&format!(
                "{} | {:.0} FPS | p95 {:.2} ms | chunks {} | uploads {} ({:.1} KiB)",
                game.title(),
                fps,
                p95,
                stats.part_count,
                stats.part_uploads,
                stats.part_bytes as f64 / 1024.
            ));
        }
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

struct Host<G> {
    game: G,
    previous: Camera,
    previous_time: f32,
    pacer: FramePacer,
    display: Option<Display>,
    window: Option<Arc<Window>>,
    error: Option<Box<dyn std::error::Error>>,
    origin: Instant,
    clock: Clock,
    hud: Hud,
    settings: Settings,
    focused: bool,
    occluded: bool,
    minimized: bool,
    closing: bool,
    cursor: Vec2,
    captured: bool,
    pointer_ui: bool,
    shift: bool,
    touches: HashSet<u64>,
    last_touch: Option<Instant>,
    look: Option<(Pointer, Vec2)>,
    stick: Option<Pointer>,
    slider: Option<Pointer>,
    widgets: Vec<(Pointer, Control)>,
    buttons: Vec<(Source, Button)>,
    retry_owner: Option<Source>,
}

impl<G: Game> Host<G> {
    fn new(game: G) -> Self {
        Self {
            previous: game.camera(),
            previous_time: game.time(),
            pacer: FramePacer::default(),
            hud: Hud {
                touch: cfg!(target_os = "android"),
                first_person: game.first_person(),
                overlay: game.overlay(),
                ..Hud::default()
            },
            game,
            display: None,
            window: None,
            error: None,
            origin: Instant::now(),
            clock: Clock::default(),
            settings: Settings::default(),
            focused: false,
            occluded: false,
            minimized: false,
            closing: false,
            cursor: Vec2::ZERO,
            captured: false,
            pointer_ui: false,
            shift: false,
            touches: HashSet::new(),
            last_touch: None,
            look: None,
            stick: None,
            slider: None,
            widgets: Vec::new(),
            buttons: Vec::new(),
            retry_owner: None,
        }
    }

    fn active(&self) -> bool {
        self.focused && !self.occluded && !self.minimized && !self.closing
    }

    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        self.touches.clear();
        self.clear_input();
    }

    fn suspend(&mut self) {
        self.game.suspend();
        self.display = None;
        self.focus(false);
        self.settings.save(&self.hud);
    }

    fn sync_overlay(&mut self) {
        let showing_results = self.hud.overlay.results.is_some();
        self.hud.overlay = self.game.overlay();
        self.sync_widgets();
        if !self.active() || self.hud.paused {
            self.hud.overlay.interact = None;
        }
        if showing_results != self.hud.overlay.results.is_some() {
            // A retry teleports the player. Never interpolate from the old round,
            // and require the original retry gesture to finish before another shot.
            let retry = self.retry_owner;
            self.clear_input();
            self.retry_owner = retry;
            self.hud.reset_focus();
        }
        self.sync_pointer_ui();
        self.hud.pointer_ui = self.pointer_ui;
        self.hud.cursor_free = self.active()
            && self.hud.first_person
            && !self.captured
            && !self.pointer_ui
            && !self.hud.touch
            && !self.hud.paused
            && self.hud.overlay.results.is_none();
    }

    fn sample(&mut self, now: Duration) -> (Camera, f32) {
        let alpha = if self.active() && !self.hud.paused {
            let frame = self.clock.advance(now, |step| {
                self.previous = self.game.camera();
                self.previous_time = self.game.time();
                self.game.tick(step);
                crate::audio::play(self.game.sounds());
            });
            frame.alpha
        } else {
            1.
        };
        self.sync_overlay();
        let camera = self.previous.interpolate(self.game.camera(), alpha);
        let time = self.previous_time + (self.game.time() - self.previous_time) * alpha;
        (camera, time)
    }

    fn frame(&mut self) -> Result<()> {
        if self.display.is_none() || self.occluded || self.minimized {
            return Ok(());
        }
        let (camera, time) = self.sample(self.origin.elapsed());
        if let Some(display) = self.display.as_mut()
            && !display.draw(camera, &self.hud, &self.game, time)?
        {
            let win = display.window.clone();
            self.display = None;
            self.clear_input();
            let display = Display::new(win, &self.game)?;
            // Paused windows have no continuous redraw loop to replace a lost frame.
            display.window.request_redraw();
            self.display = Some(display);
            self.clock.reset(self.origin.elapsed());
        }
        Ok(())
    }
}

impl<G: Game> ApplicationHandler for Host<G> {
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.active()
            && !self.hud.paused
            && let Some(display) = &self.display
        {
            if self.pacer.ready(self.origin.elapsed()) {
                display.window.request_redraw();
            }
            event_loop
                .set_control_flow(ControlFlow::WaitUntil(self.origin + self.pacer.deadline()));
            return;
        }
        // Menus and unfocused windows redraw only in response to an event.
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.display.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title(self.game.title());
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
                let size = display.window.inner_size();
                self.minimized = size.width == 0 || size.height == 0;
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
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event {
            self.relative_motion(Vec2::new(x as f32, y as f32));
        }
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
            WindowEvent::CloseRequested => self.closing = true,
            WindowEvent::Resized(new_size) => {
                display.resize(new_size);
                self.minimized = new_size.width == 0 || new_size.height == 0;
                self.touches.clear();
                self.clear_input();
            }
            WindowEvent::Focused(f) => self.focus(f),
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                self.touches.clear();
                self.clear_input();
            }
            WindowEvent::CursorLeft { .. } => {
                if !self.captured {
                    self.cancel_mouse();
                }
            }
            WindowEvent::RedrawRequested => {
                let now = self.origin.elapsed();
                if self.active() && !self.hud.paused {
                    if !self.pacer.ready(now) {
                        return;
                    }
                    self.pacer.start(now, self.hud.frame_rate);
                }
                if let Err(e) = self.frame() {
                    self.error = Some(e);
                    event_loop.exit();
                    return;
                }
                if !self.active() || self.hud.paused {
                    return;
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.shift = modifiers.state().shift_key(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.key(code, event.state.is_pressed());
                }
            }
            WindowEvent::CursorMoved { position, .. } if self.focused => {
                self.cursor = point(position);
                self.pointer(Pointer::Mouse, TouchPhase::Moved, self.cursor, size);
            }
            WindowEvent::MouseInput { state, button, .. } if self.focused => {
                let id = match button {
                    MouseButton::Left => Pointer::Mouse,
                    MouseButton::Right => Pointer::RightMouse,
                    _ => return,
                };
                let phase = if state == ElementState::Pressed {
                    TouchPhase::Started
                } else {
                    TouchPhase::Ended
                };
                self.pointer(id, phase, self.cursor, size);
            }
            WindowEvent::Touch(t) if self.focused => {
                self.pointer(Pointer::Touch(t.id), t.phase, point(t.location), size)
            }
            _ => return,
        }
        if self.closing {
            self.clear_input();
            event_loop.exit();
        } else if let Some(d) = &self.display
            && (!self.active() || self.hud.paused)
        {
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
    let dir = {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        let dir = app.internal_data_path();
        builder.with_android_app(app);
        dir
    };
    #[cfg(not(target_os = "android"))]
    let dir =
        std::env::var_os("LOCALAPPDATA").map(|dir| std::path::PathBuf::from(dir).join("PeachCore"));
    let event_loop = builder.build()?;
    let mut host = Host::new(game);
    host.settings = Settings::load(dir, &mut host.hud);
    event_loop.run_app(&mut host)?;
    host.settings.save(&host.hud);
    if let Some(error) = host.error {
        return Err(error);
    }
    Ok(())
}
