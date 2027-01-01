//! HUD input, painting and accessibility reports share a single layout.
pub(crate) mod font;
mod layout;
mod paint;
mod report;
#[cfg(test)]
mod tests;

use crate::{FrameRate, Overlay};
use glam::Vec2;
use peach_core::Button;

const INK: [u8; 3] = [24, 54, 58];
const CREAM: [u8; 3] = [255, 248, 227];
const PEACH: [u8; 3] = [255, 147, 111];
const SWATCHES: [[u8; 3]; 6] = [[0; 3], [32; 3], [128; 3], [255; 3], INK, PEACH];
const SCALES: [f32; 3] = [1., 1.125, 1.25];

#[derive(Debug, Clone, Copy)]
pub struct Hud {
    pub touch: bool,
    pub paused: bool,
    pub first_person: bool,
    pub cursor_free: bool,
    /// The host-provided interface owns pointer gestures instead of the world.
    pub pointer_ui: bool,
    pub overlay: Overlay,
    pub low_quality: bool,
    pub reduced_motion: bool,
    pub frame_rate: FrameRate,
    pub ui_scale: f32,
    /// Left, top, right and bottom display cutouts in logical units.
    pub safe_insets: [f32; 4],
    /// The calibration chart replaces all regular widgets.
    pub color_chart: bool,
    pub(crate) stick: Vec2,
    pub(crate) sensitivity: f32,
    pub(crate) focus: Option<Control>,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            touch: false,
            paused: false,
            first_person: false,
            cursor_free: false,
            pointer_ui: false,
            overlay: Overlay::default(),
            low_quality: false,
            reduced_motion: false,
            frame_rate: FrameRate::default(),
            ui_scale: 1.,
            safe_insets: [0.; 4],
            color_chart: false,
            stick: Vec2::ZERO,
            sensitivity: 1.,
            focus: None,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Control {
    Menu,
    Reset,
    Slider,
    Quality,
    Motion,
    Scale,
    FrameRate,
    Exit,
    Action(Button),
    Click(&'static str),
    Drag(&'static str),
    Stick,
    Look,
    Ignore,
}

impl Hud {
    pub(crate) fn shows_widgets(&self) -> bool {
        !self.paused && self.overlay.results.is_none() && !self.color_chart
    }

    fn focus_order(&self) -> &'static [Control] {
        use Control::*;
        if self.paused {
            &[Slider, Quality, Motion, Scale, FrameRate, Reset, Menu, Exit]
        } else if self.overlay.results.is_some() {
            &[Action(Button::Retry), Exit]
        } else {
            &[]
        }
    }

    pub(crate) fn reset_focus(&mut self) {
        self.focus = None;
    }

    pub(crate) fn select(&mut self, control: Control) {
        if self.focus_order().contains(&control) {
            self.focus = Some(control);
        }
    }

    pub(crate) fn focused(&self) -> Control {
        if self.shows_widgets()
            && let Some(control @ (Control::Click(_) | Control::Drag(_))) = self.focus
        {
            return control;
        }
        let order = self.focus_order();
        self.focus
            .filter(|c| order.contains(c))
            .or_else(|| order.first().copied())
            .unwrap_or(Control::Ignore)
    }

    pub(crate) fn navigate(&mut self, backward: bool) {
        let order = self.focus_order();
        if let Some(at) = order.iter().position(|&c| c == self.focused()) {
            let delta = if backward { order.len() - 1 } else { 1 };
            self.focus = Some(order[(at + delta) % order.len()]);
        }
    }

    pub(crate) fn adjust(&mut self, increase: bool) {
        match self.focused() {
            Control::Slider => {
                let delta = if increase { 0.05 } else { -0.05 };
                self.sensitivity = (self.sensitivity + delta).clamp(0.5, 1.5);
            }
            Control::Quality => self.low_quality = !increase,
            Control::Motion => self.reduced_motion = !increase,
            Control::FrameRate => {
                self.frame_rate = if increase {
                    FrameRate::Fps120
                } else {
                    FrameRate::Fps60
                };
            }
            Control::Scale => {
                let at = self.scale_index();
                let next = if increase {
                    (at + 1).min(SCALES.len() - 1)
                } else {
                    at.saturating_sub(1)
                };
                self.ui_scale = SCALES[next];
            }
            _ => {}
        }
    }

    fn scale_index(&self) -> usize {
        SCALES.iter().position(|&s| s == self.ui_scale).unwrap_or(0)
    }

    pub(crate) fn activate(&mut self, control: Control) {
        if !self.paused {
            return;
        }
        self.select(control);
        match control {
            Control::Quality => self.low_quality = !self.low_quality,
            Control::Motion => self.reduced_motion = !self.reduced_motion,
            Control::FrameRate => {
                self.frame_rate = match self.frame_rate {
                    FrameRate::Fps60 => FrameRate::Fps120,
                    FrameRate::Fps120 => FrameRate::Fps60,
                };
            }
            Control::Scale => self.ui_scale = SCALES[(self.scale_index() + 1) % SCALES.len()],
            _ => {}
        }
    }

    /// Only device preferences belong here, never an interaction or a game state.
    pub(crate) fn encode_settings(&self) -> String {
        format!(
            "peach.settings/2 {} {} {} {} {}\n",
            self.sensitivity,
            self.low_quality,
            self.reduced_motion,
            self.ui_scale,
            self.frame_rate.fps()
        )
    }

    /// Validate the complete record before applying any field.
    pub(crate) fn apply_settings(&mut self, text: &str) -> bool {
        let mut fields = text.split_ascii_whitespace();
        let (Some(schema), Some(s), Some(q), Some(m), Some(scale), fps, None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return false;
        };
        let frame_rate = match (schema, fps) {
            ("peach.settings/1", None) | ("peach.settings/2", Some("120")) => FrameRate::Fps120,
            ("peach.settings/2", Some("60")) => FrameRate::Fps60,
            _ => return false,
        };
        let (Ok(s), Ok(q), Ok(m), Ok(scale)) = (
            s.parse::<f32>(),
            q.parse::<bool>(),
            m.parse::<bool>(),
            scale.parse::<f32>(),
        ) else {
            return false;
        };
        if !(0.5..=1.5).contains(&s) || !SCALES.contains(&scale) {
            return false;
        }
        self.sensitivity = s;
        self.low_quality = q;
        self.reduced_motion = m;
        self.ui_scale = scale;
        self.frame_rate = frame_rate;
        true
    }
}
