use super::{Hud, font, layout::Kind};
use std::{collections::BTreeSet, fmt::Write};

// Game-provided text can contain quotes, line breaks or control characters.
fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\0'..='\u{1f}' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Hud {
    /// Snapshot of the actual layout in logical units. Bounds are [left, top, width, height].
    pub fn layout_json(&self, width: u32, height: u32) -> String {
        self.layout_with_widgets_json(width, height, &[])
    }

    /// Includes the widgets from Game::widgets using the same input and paint layout.
    pub fn layout_with_widgets_json(
        &self,
        width: u32,
        height: u32,
        widgets: &[crate::ui::Widget],
    ) -> String {
        let size = Self::extent(width, height);
        let area = self.area(size);
        let nodes = self.with_widgets(size, widgets);
        let mut widget_index = 0;
        let mut missing = BTreeSet::new();
        let mut overlaps = Vec::new();
        let mut controls = Vec::new();
        for (i, node) in nodes.iter().enumerate() {
            let role = match node.kind {
                Kind::Button | Kind::Pause => "button",
                Kind::Slider | Kind::Value(_) => "slider",
                Kind::Stick => "joystick",
                Kind::Status | Kind::Prompt(_) | Kind::Ammo { .. } => "status",
                Kind::Reticle => "reticle",
                Kind::Title => "heading",
                Kind::Label => "label",
                Kind::Swatch(_) => "swatch",
            };
            if node.action.is_some() {
                for other in &nodes[..i] {
                    let distance = (node.center - other.center).abs();
                    if other.action.is_some()
                        && distance.cmplt((node.size + other.size) * 0.5).all()
                    {
                        overlaps.push(format!("[{},{}]", quoted(&other.id), quoted(&node.id)));
                    }
                }
            }
            missing.extend(node.label.chars().filter(|&c| !font::supports(c)));
            if let Some(detail) = &node.detail {
                missing.extend(detail.chars().filter(|&c| !font::supports(c)));
            }
            if let Some(shortcut) = node.shortcut {
                missing.extend(shortcut.chars().filter(|&c| !font::supports(c)));
            }
            let p = node.center - node.size * 0.5;
            let focus_index = if node.id.starts_with("ui/") && node.action.is_some() {
                widget_index += 1;
                Some(widget_index - 1)
            } else {
                self.focus_order()
                    .iter()
                    .position(|&c| Some(c) == node.action)
            };
            let mut extra = match node.kind {
                Kind::Value(v) => format!(r#","value":{v}"#),
                _ => String::new(),
            };
            write!(
                extra,
                r#","selected":{},"muted":{},"icon":{},"detail":{}"#,
                node.selected,
                node.muted,
                if node.icon.is_some() {
                    "\"cube\""
                } else {
                    "null"
                },
                node.detail
                    .as_ref()
                    .map_or_else(|| "null".to_owned(), |s| quoted(s))
            )
            .unwrap();
            controls.push(format!(
                r#"{{"id":{},"role":"{role}","label":{},"bounds":[{},{},{},{}],"interactive":{},"focused":{},"focus_index":{}{extra}}}"#,
                quoted(&node.id), quoted(&node.label), p.x, p.y, node.size.x, node.size.y,
                node.action.is_some(), node.action == Some(self.focused()),
                focus_index.map_or_else(|| "null".to_owned(), |i| i.to_string())
            ));
        }
        let glyphs = missing
            .into_iter()
            .map(|c| quoted(&c.to_string()))
            .collect::<Vec<_>>();
        format!(
            r#"{{"schema":"peach.hud/1","font":"source-han-sans-sc/2.005","fallback":"noto-emoji/3.002","width":{width},"height":{height},"logical":[{},{}],"safe":[{},{},{},{}],"touch":{},"paused":{},"first_person":{},"low_quality":{},"frame_rate_fps":{},"controls":[{}],"missing_glyphs":[{}],"overlaps":[{}]}}"#,
            size.x,
            size.y,
            area.min.x,
            area.min.y,
            area.max.x,
            area.max.y,
            self.touch,
            self.paused,
            self.first_person,
            self.low_quality,
            self.frame_rate.fps(),
            controls.join(","),
            glyphs.join(","),
            overlaps.join(",")
        )
    }
}
