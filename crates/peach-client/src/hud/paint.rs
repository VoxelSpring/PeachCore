use super::{
    CREAM, Control, Hud, INK, PEACH, font,
    layout::{Kind, Node},
};
use crate::gpu::{InstanceData, linear};
use glam::Vec2;
use peach_core::Button;

const TILE: [u8; 3] = [54, 85, 86];
const MUTED: [u8; 3] = [186, 217, 205];

struct Paint(Vec<InstanceData>);
impl Paint {
    fn rect(&mut self, center: Vec2, size: [f32; 2], radius: f32, color: [u8; 3], alpha: f32) {
        self.0.push(InstanceData {
            center: [center.x, center.y, 0., 3.],
            size: [size[0], size[1], radius, 0.],
            color: linear(color, alpha),
        });
    }

    fn label(&mut self, center: Vec2, text: &str, scale: f32, width: f32, color: [u8; 3]) {
        // Each contiguous run in the embedded bitmap uses just one instance.
        let units = text.chars().map(font::advance).sum::<f32>() - 2.;
        let scale = scale.min(width / units.max(1.));
        let mut left = center.x - units * scale * 0.5;
        let color = linear(color, 1.);
        for c in text.chars() {
            let advance = font::advance(c);
            let offset = left + (advance - 13.) * scale * 0.5;
            for (y, row) in font::glyph(c)
                .unwrap_or(font::MISSING)
                .into_iter()
                .enumerate()
            {
                let mut x = 0;
                while x < 11 {
                    if row & (1 << (10 - x)) == 0 {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    x += 1;
                    while x < 11 && row & (1 << (10 - x)) != 0 {
                        x += 1;
                    }
                    self.0.push(InstanceData {
                        center: [
                            offset + (start + x) as f32 * scale * 0.5,
                            center.y + (y as f32 - 5.) * scale,
                            0.,
                            3.,
                        ],
                        size: [(x - start) as f32 * scale, scale, 0., 0.],
                        color,
                    });
                }
            }
            left += advance * scale;
        }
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
            self.label(c - Vec2::Y * 10., name, 1.05 * scale, size.x - 8., MUTED);
            self.label(c + Vec2::Y * 9., value, 1.3 * scale, size.x - 8., fg);
        } else {
            self.label(
                c,
                &node.label,
                if size.x < 60. { 1.25 } else { 1.5 } * scale,
                size.x - 8.,
                fg,
            );
        }
    }

    fn slider(&mut self, node: &Node, scale: f32, value: f32, focused: bool) {
        let c = node.center;
        self.label(c - Vec2::Y * 32., &node.label, 1.3 * scale, 205., CREAM);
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
}

impl Hud {
    pub(crate) fn instances(&self, size: Vec2) -> Vec<InstanceData> {
        let mut paint = Paint(Vec::with_capacity(if self.paused || self.first_person {
            768
        } else {
            32
        }));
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
        for node in self.layout(size) {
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
                Kind::Title => paint.label(c, &node.label, 2. * scale, node.size.x, CREAM),
                Kind::Label => paint.label(c, &node.label, 1.4 * scale, node.size.x, CREAM),
                Kind::Status => {
                    paint.rect(c, node.size.to_array(), 10., INK, 0.94);
                    paint.label(c, &node.label, 1.45 * scale, node.size.x - 14., CREAM);
                    if node.id == "ammo"
                        && self.overlay.reload_left > 0
                        && self.overlay.reload_total > 0
                    {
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
        paint.0
    }
}
