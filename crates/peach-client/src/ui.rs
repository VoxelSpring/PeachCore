//! Game-owned HUD widgets. Stable IDs, not array positions, own focus and drags.
use crate::hud::Control;
use glam::Vec2;
use std::{borrow::Cow, collections::HashSet};

pub(crate) const TRACK_PADDING: f32 = 12.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UiEvent {
    /// The same button was pressed and released, or activated from the keyboard.
    Click(&'static str),
    /// Normalized slider position. The game chooses whether to accept this change.
    Change(&'static str, f32),
}

/// A small, geometry-only HUD illustration. Colors are sRGB face colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetIcon {
    Cube {
        top: [u8; 3],
        left: [u8; 3],
        right: [u8; 3],
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Label,
    Button,
    Slider(f32),
}

#[derive(Debug, Clone)]
pub struct Widget {
    pub id: &'static str,
    pub text: Cow<'static, str>,
    pub(crate) shortcut: Option<&'static str>,
    pub(crate) kind: Kind,
    pub(crate) icon: Option<WidgetIcon>,
    pub(crate) detail: Option<Cow<'static, str>>,
    pub(crate) selected: bool,
    pub(crate) muted: bool,
    anchor: Vec2,
    offset: Vec2,
    size: Vec2,
}

impl Widget {
    pub fn label(id: &'static str, text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            id,
            text: text.into(),
            shortcut: None,
            kind: Kind::Label,
            icon: None,
            detail: None,
            selected: false,
            muted: false,
            anchor: Vec2::ZERO,
            offset: Vec2::new(16., 72.),
            size: Vec2::new(144., 48.),
        }
    }

    pub fn button(id: &'static str, text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            kind: Kind::Button,
            ..Self::label(id, text)
        }
    }

    pub fn slider(id: &'static str, text: impl Into<Cow<'static, str>>, value: f32) -> Self {
        let mut slider = Self {
            kind: Kind::Slider(0.),
            ..Self::label(id, text)
        };
        slider.set_value(value);
        slider
    }

    pub fn set_value(&mut self, value: f32) {
        if let Kind::Slider(current) = &mut self.kind
            && value.is_finite()
        {
            *current = value.clamp(0., 1.);
        }
    }

    /// Add an illustration without changing the control's hit region or action.
    #[must_use]
    pub fn icon(mut self, icon: WidgetIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A secondary line, painted separately from the main label.
    #[must_use]
    pub fn detail(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.detail = Some(text.into());
        self
    }

    /// Persistent selection is distinct from the transient keyboard focus ring.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// De-emphasize content while keeping the control selectable and focusable.
    #[must_use]
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Show the game's existing keyboard shortcut on desktop only.
    #[must_use]
    pub fn shortcut(mut self, key: &'static str) -> Self {
        self.shortcut = Some(key);
        self
    }

    /// Pin the same fraction of the widget to that point in the safe area,
    /// then move by a logical offset. [1, 0] pins the top right corner.
    #[must_use]
    pub fn place(mut self, anchor: [f32; 2], offset: [f32; 2], size: [f32; 2]) -> Self {
        let [anchor, offset, size] = [anchor, offset, size].map(Vec2::from_array);
        if anchor.is_finite() && offset.is_finite() && size.is_finite() {
            self.anchor = anchor.clamp(Vec2::ZERO, Vec2::ONE);
            self.offset = offset;
            self.size = size.max(Vec2::splat(48.));
        }
        self
    }

    pub(crate) fn bounds(&self, min: Vec2, max: Vec2) -> (Vec2, Vec2) {
        let span = max - min;
        let size = self.size.min(span);
        let room = span - size;
        let origin = min + (room * self.anchor + self.offset).clamp(Vec2::ZERO, room);
        (origin + size * 0.5, size)
    }

    pub(crate) fn control(&self) -> Option<Control> {
        match self.kind {
            Kind::Label => None,
            Kind::Button => Some(Control::Click(self.id)),
            Kind::Slider(_) => Some(Control::Drag(self.id)),
        }
    }
}

/// The first widget with each nonempty ID defines its paint and input behavior.
pub(crate) fn unique(widgets: &[Widget]) -> impl Iterator<Item = &Widget> {
    let mut seen = HashSet::new();
    widgets
        .iter()
        .filter(move |w| !w.id.is_empty() && seen.insert(w.id))
}
