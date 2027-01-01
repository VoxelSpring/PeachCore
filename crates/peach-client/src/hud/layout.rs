use super::{Control, Hud, SWATCHES};
use crate::{Results, ui};
use glam::Vec2;
use peach_core::{Button, HZ};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Reticle,
    Pause,
    Stick,
    Button,
    Slider,
    Value(f32),
    Title,
    Label,
    Status,
    Prompt(&'static str),
    Ammo { weapon: &'static str, rounds: u8 },
    Swatch([u8; 3]),
}

pub(super) struct Node {
    pub id: Cow<'static, str>,
    pub label: Cow<'static, str>,
    pub center: Vec2,
    pub size: Vec2,
    pub kind: Kind,
    pub action: Option<Control>,
    pub icon: Option<ui::WidgetIcon>,
    pub detail: Option<Cow<'static, str>>,
    pub shortcut: Option<&'static str>,
    pub selected: bool,
    pub muted: bool,
}

impl Node {
    fn new(
        id: impl Into<Cow<'static, str>>,
        center: Vec2,
        size: [f32; 2],
        kind: Kind,
        label: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            id: id.into(),
            center,
            size: Vec2::from_array(size),
            kind,
            label: label.into(),
            action: None,
            icon: None,
            detail: None,
            shortcut: None,
            selected: false,
            muted: false,
        }
    }
    fn with(mut self, control: Control) -> Self {
        self.action = Some(control);
        self
    }
    fn contains(&self, p: Vec2) -> bool {
        let d = (p - self.center).abs();
        if self.kind == Kind::Stick {
            d.length() <= self.size.x * 0.5
        } else {
            d.cmple(self.size * 0.5).all()
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Area {
    pub min: Vec2,
    pub max: Vec2,
}

impl Area {
    pub fn center(self) -> Vec2 {
        (self.min + self.max) * 0.5
    }
    pub fn wide(self) -> bool {
        let span = self.max - self.min;
        span.x >= 840. && span.y >= 480.
    }
    fn slider(self) -> Vec2 {
        self.center() + Vec2::new(if self.wide() { 130. } else { 0. }, 2.)
    }
}

impl Hud {
    pub(crate) fn extent(w: u32, h: u32) -> Vec2 {
        let size = Vec2::new(w.max(1) as f32, h.max(1) as f32);
        size / (size.y / 360.).min(size.x / 340.).min(2.)
    }

    pub(super) fn area(&self, size: Vec2) -> Area {
        let [left, top, right, bottom] = self.safe_insets;
        let room = (size - Vec2::new(312., 332.)).max(Vec2::ZERO);
        let min = Vec2::new(left, top).clamp(Vec2::ZERO, room);
        let max = size - Vec2::new(right, bottom).clamp(Vec2::ZERO, room - min);
        Area { min, max }
    }

    pub(crate) fn stick_center(size: Vec2) -> Vec2 {
        Vec2::new(83., size.y - 83.)
    }
    pub(crate) fn stick_origin(&self, size: Vec2) -> Vec2 {
        let area = self.area(size);
        area.min + Self::stick_center(area.max - area.min)
    }
    pub(crate) fn control(&self, p: Vec2, size: Vec2, widgets: &[ui::Widget]) -> Control {
        if !p.is_finite() || self.color_chart {
            return Control::Ignore;
        }
        self.with_widgets(size, widgets)
            .into_iter()
            .rev()
            .find_map(|node| node.action.filter(|_| node.contains(p)))
            .unwrap_or(if self.paused || self.overlay.results.is_some() {
                Control::Ignore
            } else {
                Control::Look
            })
    }
    pub(crate) fn slider(&mut self, x: f32, size: Vec2) {
        self.sensitivity = 1. + ((x - self.area(size).slider().x) / 190.).clamp(-0.5, 0.5);
    }

    pub(crate) fn widget_value(&self, widget: &ui::Widget, x: f32, size: Vec2) -> f32 {
        let area = self.area(size);
        let (center, size) = widget.bounds(area.min, area.max);
        (0.5 + (x - center.x) / (size.x - 2. * ui::TRACK_PADDING)).clamp(0., 1.)
    }

    pub(super) fn with_widgets(&self, size: Vec2, widgets: &[ui::Widget]) -> Vec<Node> {
        if widgets.is_empty() || !self.shows_widgets() {
            return self.layout(size);
        }
        let area = self.area(size);
        let mut nodes = Vec::with_capacity(widgets.len() + 12);
        for widget in ui::unique(widgets) {
            let (center, size) = widget.bounds(area.min, area.max);
            let kind = match widget.kind {
                ui::Kind::Label => Kind::Status,
                ui::Kind::Button => Kind::Button,
                ui::Kind::Slider(value) => Kind::Value(value),
            };
            let mut node = Node::new(
                format!("ui/{}", widget.id),
                center,
                size.to_array(),
                kind,
                match (self.touch, widget.shortcut, widget.icon) {
                    (false, Some(key), None) => format!("{key}  {}", widget.text).into(),
                    _ => widget.text.clone(),
                },
            );
            node.action = widget.control();
            node.icon = widget.icon;
            node.detail = widget.detail.clone();
            node.shortcut = if self.touch {
                None
            } else {
                widget.shortcut
            };
            node.selected = widget.selected;
            node.muted = widget.muted;
            nodes.push(node);
        }
        // System controls remain visible and own the topmost hit region.
        nodes.extend(self.layout(size));
        nodes
    }

    pub(super) fn layout(&self, size: Vec2) -> Vec<Node> {
        let area = self.area(size);
        if self.color_chart {
            let w = size.x / SWATCHES.len() as f32;
            return SWATCHES
                .into_iter()
                .zip(["black", "shadow", "gray", "white", "ink", "peach"])
                .enumerate()
                .map(|(i, (color, id))| {
                    Node::new(
                        id,
                        Vec2::new((i as f32 + 0.5) * w, size.y * 0.5),
                        [w, size.y],
                        Kind::Swatch(color),
                        "",
                    )
                })
                .collect();
        }
        if self.paused {
            return self.settings(area);
        }
        if let Some(results) = self.overlay.results {
            return Self::results(area.center(), results);
        }
        let mut nodes = Vec::with_capacity(12);
        if !self.pointer_ui {
            nodes.push(Node::new(
                "reticle",
                size * 0.5,
                [16.; 2],
                Kind::Reticle,
                "准星",
            ));
        }
        let menu = Vec2::new(area.max.x - 43., area.min.y + 39.);
        nodes.push(Node::new("menu", menu, [48.; 2], Kind::Pause, "暂停").with(Control::Menu));
        if self.touch && !self.pointer_ui {
            nodes.push(
                Node::new(
                    "stick",
                    self.stick_origin(size),
                    [124.; 2],
                    Kind::Stick,
                    "移动",
                )
                .with(Control::Stick),
            );
            let buttons: &[(&str, &str, Button, f32, f32)] = if self.first_person {
                &[
                    ("primary", "开火", Button::Primary, 44., 98.),
                    ("secondary", "瞄准", Button::Secondary, 100., 98.),
                    ("jump", "跳跃", Button::Jump, 44., 42.),
                    ("reload", "换弹", Button::Reload, 100., 42.),
                    ("switch", "切枪", Button::SwitchWeapon, 44., 154.),
                ]
            } else {
                &[
                    ("up", "上升", Button::Up, 44., 180.),
                    ("down", "下降", Button::Down, 44., 126.),
                ]
            };
            for &(id, label, key, x, y) in buttons {
                let label = self
                    .overlay
                    .action_labels
                    .iter()
                    .find(|(button, _)| *button == key)
                    .map_or(label, |&(_, name)| name);
                nodes.push(
                    Node::new(
                        id,
                        area.max - Vec2::new(x, y),
                        [48.; 2],
                        Kind::Button,
                        label,
                    )
                    .with(Control::Action(key)),
                );
            }
        }
        if let Some(verb) = self.overlay.interact.filter(|_| !self.pointer_ui) {
            if self.touch {
                let center = area.max
                    - if self.first_person {
                        Vec2::new(100., 154.)
                    } else {
                        Vec2::new(80., 66.)
                    };
                nodes.push(
                    Node::new(
                        "interact",
                        center,
                        [if self.first_person { 48. } else { 100. }, 48.],
                        Kind::Button,
                        verb,
                    )
                    .with(Control::Action(Button::Interact)),
                );
            } else {
                nodes.push(Node::new(
                    "interact",
                    size * 0.5 + Vec2::Y * 51.,
                    [102., 32.],
                    Kind::Prompt(verb),
                    format!("F  {verb}"),
                ));
            }
        }
        if self.first_person {
            self.training(&mut nodes, area);
        }
        nodes
    }

    fn training(&self, nodes: &mut Vec<Node>, area: Area) {
        let display = self.overlay;
        let width = (area.max.x - area.min.x - 106.).min(254.);
        let caption = if self.touch {
            display.touch_objective.unwrap_or(display.objective)
        } else {
            display.objective
        };
        let objective = match display.progress {
            Some((count, total)) => format!("{caption}  {count}/{total}").into(),
            None => Cow::Borrowed(caption),
        };
        nodes.push(Node::new(
            "objective",
            area.min + Vec2::new(16. + width * 0.5, 39.),
            [width, 40.],
            Kind::Status,
            objective,
        ));
        if let Some(ammo) = display.ammo {
            let position = if self.touch {
                Vec2::new(area.max.x - 95., area.min.y + 91.)
            } else {
                area.max - Vec2::new(95., 40.)
            };
            let weapon = if display.reload_left > 0 || ammo == 0 {
                "换弹"
            } else {
                display.weapon
            };
            nodes.push(Node::new(
                "ammo",
                position,
                [158., 46.],
                Kind::Ammo {
                    weapon,
                    rounds: ammo,
                },
                format!("{weapon}  {ammo:02} / 30"),
            ));
        }
        if self.cursor_free && !self.touch && !self.pointer_ui {
            nodes.push(Node::new(
                "capture",
                area.center() + Vec2::Y * 78.,
                [140., 34.],
                Kind::Status,
                "点击开始",
            ));
        }
    }

    fn settings(&self, area: Area) -> Vec<Node> {
        let c = area.center();
        let mut nodes = vec![
            Node::new(
                "settings",
                c - Vec2::Y * 125.,
                [200., 30.],
                Kind::Title,
                "设置",
            ),
            Node::new(
                "sensitivity",
                area.slider(),
                [214., 48.],
                Kind::Slider,
                format!("灵敏度  {:.0}%", self.sensitivity * 100.),
            )
            .with(Control::Slider),
        ];
        for (i, (id, action, label)) in [
            (
                "quality",
                Control::Quality,
                Cow::Borrowed(if self.low_quality {
                    "画质\n低"
                } else {
                    "画质\n高"
                }),
            ),
            (
                "motion",
                Control::Motion,
                Cow::Borrowed(if self.reduced_motion {
                    "动态\n减弱"
                } else {
                    "动态\n标准"
                }),
            ),
            (
                "scale",
                Control::Scale,
                Cow::Owned(format!("字号\n{:.0}%", self.ui_scale * 100.)),
            ),
            (
                "frame-rate",
                Control::FrameRate,
                Cow::Owned(format!("帧率\n{}", self.frame_rate.fps())),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let offset = i as f32 - 1.5;
            let (pos, width) = if area.wide() {
                (Vec2::new(-130., 2. + offset * 56.), 210.)
            } else {
                (Vec2::new(offset * 70., -75.), 62.)
            };
            nodes.push(Node::new(id, c + pos, [width, 48.], Kind::Button, label).with(action));
        }
        let base = c + Vec2::X * if area.wide() { 130. } else { 0. };
        nodes.extend([
            Node::new(
                "reset",
                base + Vec2::new(-56., 59.),
                [104., 48.],
                Kind::Button,
                "重置",
            )
            .with(Control::Reset),
            Node::new(
                "resume",
                base + Vec2::new(56., 59.),
                [104., 48.],
                Kind::Button,
                "返回",
            )
            .with(Control::Menu),
            Node::new(
                "exit",
                base + Vec2::Y * 115.,
                [216., 48.],
                Kind::Button,
                "退出",
            )
            .with(Control::Exit),
        ]);
        nodes
    }

    fn results(c: Vec2, score: Results) -> Vec<Node> {
        let accuracy = if score.shots == 0 {
            "未射击".to_owned()
        } else {
            format!(
                "{:.0}%",
                100. * f64::from(score.hits) / f64::from(score.shots)
            )
        };
        let seconds = score.elapsed_ticks as f64 / f64::from(HZ);
        vec![
            Node::new(
                "results",
                c - Vec2::Y * 74.,
                [232., 28.],
                Kind::Title,
                "训练完成",
            ),
            Node::new(
                "hits",
                c - Vec2::Y * 32.,
                [264., 24.],
                Kind::Label,
                format!("命中 {}   发射 {}", score.hits, score.shots),
            ),
            Node::new(
                "accuracy",
                c,
                [264., 24.],
                Kind::Label,
                format!("命中率 {accuracy}    用时 {seconds:.2} 秒"),
            ),
            Node::new(
                "retry",
                c + Vec2::new(56., 59.),
                [104., 48.],
                Kind::Button,
                "重试",
            )
            .with(Control::Action(Button::Retry)),
            Node::new(
                "exit",
                c + Vec2::new(-56., 59.),
                [104., 48.],
                Kind::Button,
                "退出",
            )
            .with(Control::Exit),
        ]
    }
}
