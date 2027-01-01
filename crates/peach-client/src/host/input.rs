//! One physical gesture owns one control until release, even if the HUD changes.
use super::*;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Pointer {
    Mouse,
    RightMouse,
    Touch(u64),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Source {
    Key(KeyCode),
    Pointer(Pointer),
}

impl<G: Game> Host<G> {
    pub(super) fn sync_pointer_ui(&mut self) {
        let pointer_ui = self.game.pointer_ui();
        if self.pointer_ui == pointer_ui {
            return;
        }
        self.pointer_ui = pointer_ui;
        self.widgets.clear();
        if !pointer_ui {
            return;
        }
        self.release_cursor();
        // Preserve held keyboard owners, especially the key that opened the UI.
        // Resetting the clock here would turn its next repeat into a fresh press.
        let owners: Vec<_> = self
            .buttons
            .iter()
            .filter_map(|(owner, _)| matches!(owner, Source::Pointer(_)).then_some(*owner))
            .collect();
        for owner in owners {
            self.release(owner);
        }
        self.look = None;
        if self.stick.take().is_some() || self.hud.stick != Vec2::ZERO {
            self.hud.stick = Vec2::ZERO;
            self.push(Action::Stick(Vec2::ZERO));
        }
    }

    fn release_cursor(&mut self) {
        if self.captured {
            if let Some(window) = &self.window {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
            }
            self.captured = false;
        }
    }

    fn capture_cursor(&mut self) {
        let Some(window) = &self.window else { return };
        // Windows supports confining the pointer with raw DeviceEvent motion.
        match window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
        {
            Ok(()) => {
                window.set_cursor_visible(false);
                self.captured = true;
            }
            Err(error) => {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
                eprintln!("Could not capture pointer: {error}");
            }
        }
    }

    pub(super) fn clear_input(&mut self) {
        if let Some(display) = &mut self.display {
            display.performance.reset();
        }
        self.release_cursor();
        if self.slider.is_some() {
            self.settings.save(&self.hud);
        }
        self.look = None;
        self.stick = None;
        self.slider = None;
        self.widgets.clear();
        if matches!(self.hud.focus, Some(Control::Click(_) | Control::Drag(_))) {
            self.hud.reset_focus();
        }
        self.hud.stick = Vec2::ZERO;
        self.buttons.clear();
        self.retry_owner = None;
        self.shift = false;
        self.previous = self.game.camera();
        self.previous_time = self.game.time();
        self.clock.reset(self.origin.elapsed());
        self.pacer.reset(self.origin.elapsed(), self.hud.frame_rate);
    }

    pub(super) fn toggle_menu(&mut self) {
        self.hud.paused = !self.hud.paused;
        self.hud.reset_focus();
        self.clear_input();
        self.sync_overlay();
        if !self.hud.paused {
            self.settings.save(&self.hud);
        }
    }

    fn push(&mut self, action: Action) {
        self.clock.push(self.origin.elapsed(), action);
    }

    fn press(&mut self, source: Source, button: Button) {
        if self.buttons.iter().any(|(owner, _)| *owner == source) || self.retry_owner.is_some() {
            return;
        }
        if button == Button::Retry {
            self.retry_owner = Some(source);
        }
        // A simultaneous key and touch only produce a single press and release.
        if !self.buttons.iter().any(|(_, b)| *b == button) {
            self.push(Action::Key(button, true));
        }
        self.buttons.push((source, button));
    }

    fn release(&mut self, source: Source) {
        if self.retry_owner == Some(source) {
            self.retry_owner = None;
        }
        if let Some(index) = self.buttons.iter().position(|(owner, _)| *owner == source) {
            let (_, button) = self.buttons.swap_remove(index);
            if !self.buttons.iter().any(|(_, b)| *b == button) {
                self.push(Action::Key(button, false));
            }
        }
    }

    fn activate(&mut self, source: Source, control: Control) {
        self.hud.select(control);
        match control {
            Control::Menu => self.toggle_menu(),
            Control::Reset => {
                self.game.reset_view();
                self.clear_input();
                self.sync_overlay();
            }
            Control::Exit => self.closing = true,
            Control::Quality | Control::Motion | Control::Scale | Control::FrameRate => {
                self.hud.activate(control);
                self.settings.save(&self.hud);
            }
            Control::Action(button) => self.press(source, button),
            _ => {}
        }
    }

    pub(super) fn key(&mut self, key: KeyCode, down: bool) {
        use KeyCode::*;
        if !self.active() {
            return;
        }
        if key == F8 && down {
            if let Some(display) = &mut self.display {
                display.show_performance = !display.show_performance;
                display.performance.reset();
                if !display.show_performance {
                    display.window.set_title(self.game.title());
                }
            }
            return;
        }
        let source = Source::Key(key);
        if !down {
            self.release(source);
            return;
        }
        if self.touches.is_empty() {
            self.hud.touch = false;
        }
        if matches!(key, Escape | BrowserBack) {
            self.toggle_menu();
            return;
        }
        if self.hud.paused || self.hud.overlay.results.is_some() {
            match key {
                Tab => self.hud.navigate(self.shift),
                ArrowUp => self.hud.navigate(true),
                ArrowDown => self.hud.navigate(false),
                ArrowLeft | ArrowRight => {
                    if self.hud.paused {
                        self.hud.adjust(key == ArrowRight);
                        self.settings.save(&self.hud);
                    } else {
                        self.hud.navigate(key == ArrowLeft);
                    }
                }
                Enter | NumpadEnter => self.activate(source, self.hud.focused()),
                _ => {}
            }
            return;
        }
        if self.widget_key(key) {
            return;
        }
        if let Some(position) = [F1, F2, F3, F4].iter().position(|&k| k == key) {
            if self.game.select_view(position as u8 + 1) {
                self.clear_input();
                self.sync_overlay();
            }
            return;
        }
        let button = match key {
            KeyW => Button::Forward,
            KeyA => Button::Left,
            KeyS => Button::Back,
            KeyD => Button::Right,
            KeyF => Button::Interact,
            Space if self.hud.first_person => Button::Jump,
            KeyQ if self.hud.first_person => Button::SwitchWeapon,
            KeyR if self.hud.first_person => Button::Reload,
            KeyE if !self.hud.first_person => Button::Up,
            KeyQ => Button::Down,
            KeyR => {
                self.activate(source, Control::Reset);
                return;
            }
            _ => return,
        };
        self.press(source, button);
    }

    pub(super) fn relative_motion(&mut self, delta: Vec2) {
        if self.active()
            && self.captured
            && !self.game.pointer_ui()
            && !self.hud.paused
            && self.hud.overlay.results.is_none()
        {
            self.push(Action::Look(delta * 0.0025 * self.hud.sensitivity));
        }
    }

    pub(super) fn cancel_mouse(&mut self) {
        self.release_cursor();
        self.widgets.retain(|(owner, _)| *owner != Pointer::Mouse);
        self.release(Source::Pointer(Pointer::Mouse));
        self.release(Source::Pointer(Pointer::RightMouse));
        if matches!(self.look, Some((Pointer::Mouse, _))) {
            self.look = None;
        }
        if self.slider == Some(Pointer::Mouse) {
            self.slider = None;
            self.settings.save(&self.hud);
        }
    }

    fn begin_gesture(&mut self, id: Pointer, p: Vec2, size: Vec2) {
        let source = Source::Pointer(id);
        self.hud.touch = matches!(id, Pointer::Touch(_));
        let control = if !self.captured && id != Pointer::RightMouse {
            self.hud.control(p, size, self.game.widgets())
        } else {
            Control::Ignore
        };
        if matches!(control, Control::Click(_) | Control::Drag(_)) {
            if !self
                .widgets
                .iter()
                .any(|&(owner, c)| owner == id || c == control)
            {
                self.hud.focus = Some(control);
                self.widgets.push((id, control));
            }
            return;
        }
        if self.game.pointer_ui() && !self.hud.paused && self.hud.overlay.results.is_none() {
            if control == Control::Menu {
                self.toggle_menu();
            }
            return;
        }
        if !self.hud.touch
            && self.hud.first_person
            && !self.hud.paused
            && self.hud.overlay.results.is_none()
        {
            if self.captured {
                let button = if id == Pointer::Mouse {
                    Button::Primary
                } else {
                    Button::Secondary
                };
                self.press(source, button);
            } else if control == Control::Menu {
                self.toggle_menu();
            } else if id == Pointer::Mouse {
                // A click to resume or retry capture never fires the weapon.
                self.hud.reset_focus();
                self.capture_cursor();
            }
            return;
        }
        if id == Pointer::RightMouse {
            return;
        }
        match control {
            Control::Look if self.look.is_none() => self.look = Some((id, p)),
            Control::Stick if self.stick.is_none() => self.stick = Some(id),
            Control::Slider if self.slider.is_none() => {
                self.hud.select(control);
                self.slider = Some(id);
            }
            _ => self.activate(source, control),
        }
    }

    pub(super) fn pointer(&mut self, id: Pointer, phase: TouchPhase, p: Vec2, size: Vec2) {
        if !self.active() {
            return;
        }
        let end = matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
        // winit 0.30 cannot mark touch-emulated mouse clicks. Ignore these even
        // if the final touch just closed a menu and exposed the game beneath it.
        if let Pointer::Touch(touch) = id {
            self.last_touch = Some(Instant::now());
            if end {
                self.touches.remove(&touch);
            } else if phase == TouchPhase::Started {
                if !p.is_finite() || !self.touches.insert(touch) {
                    return;
                }
                // Retain simultaneous keyboard and other touch owners.
                self.cancel_mouse();
            }
        } else if !self.touches.is_empty()
            || self
                .last_touch
                .is_some_and(|at| at.elapsed() < Duration::from_millis(250))
        {
            return;
        }
        if end {
            self.release(Source::Pointer(id));
        } else if !p.is_finite() {
            return;
        } else if phase == TouchPhase::Started {
            self.begin_gesture(id, p, size);
        }
        if self.widget_pointer(id, phase, p, size) {
            return;
        }
        if self.slider == Some(id) {
            if end {
                self.slider = None;
                self.settings.save(&self.hud);
            } else {
                self.hud.slider(p.x, size);
            }
        }
        if self.stick == Some(id) {
            self.hud.stick = if end {
                self.stick = None;
                Vec2::ZERO
            } else {
                let delta = p - self.hud.stick_origin(size);
                (Vec2::new(delta.x, -delta.y) / 36.).clamp_length_max(1.)
            };
            self.push(Action::Stick(self.hud.stick));
        }
        if let Some((owner, last)) = self.look
            && owner == id
        {
            if end {
                self.look = None;
            } else {
                self.look = Some((id, p));
                self.push(Action::Look((p - last) * 0.005 * self.hud.sensitivity));
            }
        }
    }
}
