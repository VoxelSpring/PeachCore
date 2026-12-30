use super::*;
use crate::ui::{self, Kind, UiEvent, Widget};

fn lookup(widgets: &[Widget], control: Control) -> Option<&Widget> {
    let (Control::Click(id) | Control::Drag(id)) = control else {
        return None;
    };
    widgets
        .iter()
        .find(|w| w.id == id)
        .filter(|w| w.control() == Some(control))
}

impl<G: Game> Host<G> {
    pub(super) fn sync_widgets(&mut self) {
        let widgets = if self.hud.shows_widgets() {
            self.game.widgets()
        } else {
            &[]
        };
        self.widgets.retain(|&(_, c)| lookup(widgets, c).is_some());
        if let Some(c @ (Control::Click(_) | Control::Drag(_))) = self.hud.focus
            && lookup(widgets, c).is_none()
        {
            self.hud.reset_focus();
        }
    }

    fn dispatch(&mut self, event: UiEvent) {
        self.game.ui_event(event);
        self.sync_overlay();
    }

    pub(super) fn widget_key(&mut self, key: KeyCode) -> bool {
        use KeyCode::*;
        let widgets = self.game.widgets();
        if widgets.is_empty() || !self.hud.shows_widgets() {
            return false;
        }
        if key == Tab {
            let order: Vec<_> = ui::unique(widgets).filter_map(Widget::control).collect();
            if order.is_empty() {
                return false;
            }
            let current = order.iter().position(|c| Some(*c) == self.hud.focus);
            let n = order.len();
            let next = match (current, self.shift) {
                (Some(i), true) => (i + n - 1) % n,
                (Some(i), false) => (i + 1) % n,
                (None, true) => n - 1,
                (None, false) => 0,
            };
            if self.captured {
                self.clear_input();
            }
            self.hud.focus = Some(order[next]);
            return true;
        }
        let Some(widget) = lookup(widgets, self.hud.focused()) else {
            return false;
        };
        match (widget.kind, key) {
            (Kind::Button, Enter | NumpadEnter) => self.dispatch(UiEvent::Click(widget.id)),
            (Kind::Slider(value), ArrowLeft | ArrowRight) => {
                let delta = if key == ArrowRight { 0.05 } else { -0.05 };
                let new = (value + delta).clamp(0., 1.);
                if value != new {
                    self.dispatch(UiEvent::Change(widget.id, new));
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn widget_pointer(
        &mut self,
        id: Pointer,
        phase: TouchPhase,
        p: Vec2,
        size: Vec2,
    ) -> bool {
        let Some(index) = self.widgets.iter().position(|&(owner, _)| owner == id) else {
            return false;
        };
        let control = self.widgets[index].1;
        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.widgets.swap_remove(index);
        }
        if phase == TouchPhase::Cancelled || !p.is_finite() || !self.hud.shows_widgets() {
            return true;
        }
        let widgets = self.game.widgets();
        let Some(widget) = lookup(widgets, control) else {
            return true;
        };
        match widget.kind {
            Kind::Button
                if phase == TouchPhase::Ended && self.hud.control(p, size, widgets) == control =>
            {
                self.dispatch(UiEvent::Click(widget.id));
            }
            Kind::Slider(value) => {
                let new = self.hud.widget_value(widget, p.x, size);
                if value != new {
                    self.dispatch(UiEvent::Change(widget.id, new));
                }
            }
            _ => {}
        }
        true
    }
}
