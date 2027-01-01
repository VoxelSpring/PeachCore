use super::{
    CREAM, Control, Hud, INK, PEACH, font,
    layout::{Kind, Node},
};
use crate::gpu::{InstanceData, linear};
use crate::ui::WidgetIcon;
use font::{
    Face,
    Face::{Body, Bold},
    GlyphAtlas,
};
use glam::Vec2;
use peach_core::Button;

const TILE: [u8; 3] = [54, 85, 86];
const MUTED: [u8; 3] = [186, 217, 205];

struct Paint<'a> {
    items: Vec<InstanceData>,
    atlas: &'a mut GlyphAtlas,
    density: f32,
}
impl Paint<'_> {
    fn rect(&mut self, center: Vec2, size: [f32; 2], radius: f32, color: [u8; 3], alpha: f32) {
        self.items.push(InstanceData {
            center: [center.x, center.y, 0., 3.],
            size: [size[0], size[1], radius, 0.],
            color: linear(color, alpha),
        });
    }

    fn label(
        &mut self,
        center: Vec2,
        text: &str,
        em: f32,
        width: f32,
        color: [u8; 3],
        weight: Face,
    ) {
        let density = self.density;
        let units = weight.width(text);
        if units <= 0. {
            return;
        }
        let pixels = (em * density)
            .round()
            .min((width * density / units).floor())
            .max(1.);
        let mut pen = center * density;
        pen.x -= units * pixels * 0.5;
        // The embedded face's ideographic box extends from -0.12 to +0.88 em.
        pen.y += 0.38 * pixels;
        let color = linear(color, 1.);
        for c in text.chars() {
            if !c.is_whitespace()
                && let Some(mask) = self.atlas.mask(weight, c, pixels as u32)
            {
                // Keep fractional advances but snap the quad to the physical pixel grid.
                let mid = (pen.round() + mask.offset + mask.size * 0.5) / density;
                let size = mask.size / density;
                let [x, y] = mask.origin;
                self.items.push(InstanceData {
                    center: [mid.x, mid.y, density, 11.],
                    size: [size.x, size.y, x as f32, y as f32],
                    color,
                });
            }
            pen.x += weight.advance(c) * pixels;
        }
    }

    fn status(&mut self, node: &Node, scale: f32) {
        let c = node.center;
        let width = node.size.x - 18.;
        let em = 16. * scale;
        if node.label.contains('\n') || Body.width(&node.label) * em > width {
            let line_em = (14. * scale).min(16.);
            let (first, second) = font::wrap(&node.label, width / line_em);
            if !second.is_empty() {
                for (line, y) in [(first, -8.5), (second, 8.5)] {
                    self.label(c + Vec2::Y * y, line, line_em, width, CREAM, Body);
                }
                return;
            }
        }
        self.label(c, &node.label, em, width, CREAM, Body);
    }

    fn reticle(&mut self, c: Vec2, hit: bool) {
        for axis in [Vec2::X, Vec2::Y] {
            for sign in [-1., 1.] {
                let p = c + axis * 4.5 * sign;
                self.rect(p, (axis * 3. + Vec2::splat(2.7)).to_array(), 1., INK, 0.8);
                self.rect(p, (axis * 3. + Vec2::splat(1.3)).to_array(), 0.6, CREAM, 1.);
                if hit {
                    let corner = c + Vec2::new(sign, if axis == Vec2::X { 1. } else { -1. }) * 11.;
                    self.rect(corner, [7.; 2], 1., INK, 0.8);
                    self.rect(corner, [5.; 2], 1., PEACH, 1.);
                }
            }
        }
    }

    fn button(&mut self, node: &Node, scale: f32, focused: bool) {
        if node.icon.is_some() || node.detail.is_some() || node.selected || node.muted {
            self.tile(node, scale, focused);
            return;
        }
        let primary = matches!(
            node.action,
            Some(
                Control::Menu | Control::Action(Button::Primary | Button::Interact | Button::Retry)
            )
        );
        let (bg, fg) = if primary { (PEACH, INK) } else { (TILE, CREAM) };
        let c = node.center;
        let size = node.size;
        if focused {
            self.rect(c, (size + Vec2::splat(5.)).to_array(), 11., CREAM, 1.);
        }
        self.rect(c, size.to_array(), 9., bg, 0.97);
        if let Some((name, value)) = node.label.split_once('\n') {
            self.label(
                c - Vec2::Y * 10.,
                name,
                13. * scale,
                size.x - 8.,
                MUTED,
                Body,
            );
            self.label(c + Vec2::Y * 9., value, 16. * scale, size.x - 8., fg, Bold);
        } else {
            self.label(
                c,
                &node.label,
                if size.x < 60. { 15. } else { 17. } * scale,
                size.x - 8.,
                fg,
                Bold,
            );
        }
    }

    fn cube_icon(&mut self, center: Vec2, radius: f32, icon: WidgetIcon, muted: bool) {
        let WidgetIcon::Cube { top, left, right } = icon;
        let color = |rgb: [u8; 3]| {
            if muted {
                std::array::from_fn(|i| ((rgb[i] as u16 + TILE[i] as u16) / 2) as u8)
            } else {
                rgb
            }
        };
        // Horizontal slices form three crisp isometric parallelograms using the
        // existing HUD geometry; no image asset, shader branch or world draw.
        let rows = (radius * 2.).ceil() as i32;
        for row in 0..rows {
            let y = -radius + row as f32 + 0.5;
            if y < 0. {
                let half = (radius - (2. * y + radius).abs()).max(0.);
                if half > 0. {
                    self.rect(
                        center + Vec2::Y * y,
                        [half * 2., 1.1],
                        0.,
                        color(top),
                        1.,
                    );
                }
            }
            let lo = (-radius).max(2. * (y - radius));
            let hi = 0_f32.min(2. * y);
            if hi > lo {
                let half = (lo + hi) * 0.5;
                self.rect(
                    center + Vec2::new(half, y),
                    [hi - lo, 1.1],
                    0.,
                    color(left),
                    1.,
                );
                self.rect(
                    center + Vec2::new(-half, y),
                    [hi - lo, 1.1],
                    0.,
                    color(right),
                    1.,
                );
            }
        }
    }

    fn tile(&mut self, node: &Node, scale: f32, focused: bool) {
        let c = node.center;
        let size = node.size;
        if focused {
            self.rect(c, (size + Vec2::splat(5.)).to_array(), 11., CREAM, 1.);
        }
        let surface = if node.selected { [41, 72, 70] } else { INK };
        if node.selected {
            self.rect(c, size.to_array(), 9., PEACH, 1.);
            self.rect(c, (size - Vec2::splat(4.)).to_array(), 7., surface, 1.);
        } else {
            self.rect(c, size.to_array(), 9., surface, 0.97);
        }
        let foreground = if node.muted { MUTED } else { CREAM };
        let Some(icon) = node.icon else {
            self.label(
                c - Vec2::Y * 9.,
                &node.label,
                16. * scale,
                size.x - 16.,
                foreground,
                Bold,
            );
            if let Some(detail) = &node.detail {
                self.label(
                    c + Vec2::Y * 11.,
                    detail,
                    13. * scale,
                    size.x - 16.,
                    MUTED,
                    Body,
                );
            }
            return;
        };
        let wide = size.x >= 150. && size.x >= size.y * 1.8;
        if wide {
            let radius = (size.y * 0.28).min(24.);
            let icon_center = c + Vec2::X * (-size.x * 0.5 + 12. + radius);
            self.cube_icon(icon_center, radius, icon, node.muted);
            let left = icon_center.x + radius + 12.;
            let right = c.x + size.x * 0.5 - 12.;
            let text_center = Vec2::new((left + right) * 0.5, c.y);
            let width = right - left;
            self.label(
                text_center - Vec2::Y * 10.,
                &node.label,
                16. * scale,
                width,
                foreground,
                Bold,
            );
            if let Some(detail) = &node.detail {
                self.label(
                    text_center + Vec2::Y * 11.,
                    detail,
                    14. * scale,
                    width,
                    MUTED,
                    Body,
                );
            }
        } else {
            let radius = ((size.y - 38.) * 0.4)
                .clamp(6., 22.)
                .min((size.x - 16.) * 0.5);
            self.cube_icon(
                c + Vec2::Y * (-size.y * 0.5 + radius + 8.),
                radius,
                icon,
                node.muted,
            );
            let (title_y, detail_y, title_em, detail_em) = if size.y < 64. {
                (size.y * 0.5 - 20., size.y * 0.5 - 7., 9., 9.)
            } else if size.y < 72. {
                (size.y * 0.5 - 25., size.y * 0.5 - 10., 11., 12.)
            } else {
                (size.y * 0.5 - 29., size.y * 0.5 - 11., 12., 16.)
            };
            self.label(
                c + Vec2::Y * title_y,
                &node.label,
                title_em * scale,
                size.x - 12.,
                foreground,
                Body,
            );
            if let Some(detail) = &node.detail {
                self.label(
                    c + Vec2::Y * detail_y,
                    detail,
                    detail_em * scale,
                    size.x - 12.,
                    foreground,
                    Bold,
                );
            }
        }
        if let Some(key) = node
            .shortcut
            .filter(|_| size.x >= 72. && size.y >= 64.)
        {
            let at = c - size * 0.5 + Vec2::splat(13.);
            self.rect(at, [18.; 2], 4., TILE, 1.);
            self.label(at, key, 10. * scale, 14., CREAM, Body);
        }
    }

    fn slider(&mut self, node: &Node, scale: f32, value: f32, focused: bool) {
        let c = node.center;
        self.label(
            c - Vec2::Y * 32.,
            &node.label,
            16. * scale,
            205.,
            CREAM,
            Body,
        );
        let x = 190. * (value - 1.);
        self.rect(c, [190., 5.], 2., [79, 109, 109], 1.);
        if x > -95. {
            self.rect(c + Vec2::X * (x - 95.) * 0.5, [x + 95., 5.], 0., PEACH, 1.);
        }
        if focused {
            self.rect(c + Vec2::X * x, [24.; 2], 12., PEACH, 1.);
            self.rect(c + Vec2::X * x, [21.; 2], 10.5, INK, 1.);
        }
        self.rect(c + Vec2::X * x, [17.; 2], 8.5, CREAM, 1.);
    }

    fn value(&mut self, node: &Node, scale: f32, value: f32, focused: bool) {
        let c = node.center;
        if focused {
            self.rect(c, (node.size + Vec2::splat(5.)).to_array(), 11., CREAM, 1.);
        }
        self.rect(c, node.size.to_array(), 9., INK, 0.97);
        self.label(
            c - Vec2::Y * 9.,
            &node.label,
            14. * scale,
            node.size.x - 12.,
            CREAM,
            Body,
        );
        let width = node.size.x - 2. * crate::ui::TRACK_PADDING;
        let track = c + Vec2::Y * 11.;
        self.rect(track, [width, 5.], 2., TILE, 1.);
        let pos = track + Vec2::X * width * (value - 0.5);
        if value > 0. {
            self.rect(
                pos - Vec2::X * width * value * 0.5,
                [width * value, 5.],
                2.,
                PEACH,
                1.,
            );
        }
        self.rect(pos, [15.; 2], 7.5, CREAM, 1.);
    }
}

impl Hud {
    pub(crate) fn instances(
        &self,
        size: Vec2,
        density: f32,
        atlas: &mut GlyphAtlas,
        widgets: &[crate::ui::Widget],
    ) -> Vec<InstanceData> {
        atlas.begin_frame();
        let mut paint = Paint {
            items: Vec::with_capacity(64),
            atlas,
            density,
        };
        let area = self.area(size);
        let scale = self.ui_scale.clamp(1., 1.25);
        if !self.color_chart && (self.paused || self.overlay.results.is_some()) {
            let panel = if self.paused {
                [if area.wide() { 552. } else { 304. }, 312.]
            } else {
                [300., 212.]
            };
            paint.rect(size * 0.5, size.to_array(), 0., INK, 0.36);
            paint.rect(area.center(), panel, 16., INK, 1.);
        }
        for node in self.with_widgets(size, widgets) {
            let c = node.center;
            let focused = node.action == Some(self.focused());
            match node.kind {
                Kind::Reticle => paint.reticle(c, self.overlay.hit_marker),
                Kind::Pause => {
                    paint.rect(c, [36.; 2], 11., INK, 0.94);
                    for dx in [-3.5, 3.5] {
                        paint.rect(c + Vec2::X * dx, [3., 14.], 1., CREAM, 1.);
                    }
                }
                Kind::Stick => {
                    paint.rect(c, [98.; 2], 49., CREAM, 0.73);
                    paint.rect(c, [95.; 2], 47.5, INK, 0.62);
                    paint.rect(
                        c + Vec2::new(self.stick.x, -self.stick.y) * 30.,
                        [37.; 2],
                        18.5,
                        CREAM,
                        0.95,
                    );
                }
                Kind::Button => paint.button(&node, scale, focused),
                Kind::Slider => paint.slider(&node, scale, self.sensitivity, focused),
                Kind::Value(value) => paint.value(&node, scale, value, focused),
                Kind::Title => paint.label(c, &node.label, 22. * scale, node.size.x, CREAM, Bold),
                Kind::Label => paint.label(c, &node.label, 16. * scale, node.size.x, CREAM, Body),
                Kind::Status => {
                    if node.icon.is_some() || node.detail.is_some() || node.selected || node.muted {
                        paint.tile(&node, scale, false);
                    } else {
                        paint.rect(c, node.size.to_array(), 10., INK, 0.94);
                        paint.status(&node, scale);
                    }
                }
                Kind::Prompt(verb) => {
                    paint.rect(c, node.size.to_array(), 10., INK, 0.94);
                    let key = c - Vec2::X * 28.;
                    paint.rect(key, [21.; 2], 5., PEACH, 1.);
                    paint.label(key, "F", 14. * scale, 18., INK, Bold);
                    paint.label(c + Vec2::X * 13., verb, 16. * scale, 56., CREAM, Body);
                }
                Kind::Ammo { weapon, rounds } => {
                    paint.rect(c, node.size.to_array(), 10., INK, 0.94);
                    paint.label(c - Vec2::X * 44., weapon, 15. * scale, 54., MUTED, Body);
                    paint.label(
                        c + Vec2::X * 10.,
                        &format!("{rounds:02}"),
                        24. * scale,
                        40.,
                        CREAM,
                        Bold,
                    );
                    paint.label(c + Vec2::X * 51., "/ 30", 15. * scale, 37., MUTED, Body);
                    if self.overlay.reload_left > 0 && self.overlay.reload_total > 0 {
                        let fraction =
                            1. - self.overlay.reload_left as f32 / self.overlay.reload_total as f32;
                        let width = node.size.x - 20.;
                        let start = c + Vec2::Y * 16.;
                        paint.rect(start, [width, 3.], 1., TILE, 1.);
                        if fraction > 0. {
                            paint.rect(
                                start - Vec2::X * width * (1. - fraction) * 0.5,
                                [fraction * width, 3.],
                                1.,
                                PEACH,
                                1.,
                            );
                        }
                    }
                }
                Kind::Swatch(rgb) => paint.rect(c, node.size.to_array(), 0., rgb, 1.),
            }
        }
        paint.items
    }
}
