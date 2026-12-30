use crate::gpu::{InstanceData, linear};
use glam::Vec2;

const INK: [u8; 3] = [24, 54, 58];
const CREAM: [u8; 3] = [255, 248, 227];
const PEACH: [u8; 3] = [255, 147, 111];

#[derive(Debug, Clone, Copy)]
pub struct Hud {
    pub touch: bool,
    pub paused: bool,
    pub(crate) stick: Vec2,
    pub(crate) sensitivity: f32,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            touch: false,
            paused: false,
            stick: Vec2::ZERO,
            sensitivity: 1.,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Control {
    Menu,
    Reset,
    Slider,
    Stick,
    Look,
    Ignore,
}

struct Paint(Vec<InstanceData>);
impl Paint {
    fn rect(&mut self, center: Vec2, size: [f32; 2], radius: f32, color: [u8; 3], alpha: f32) {
        self.0.push(InstanceData {
            center: [center.x, center.y, 0., 3.],
            size: [size[0], size[1], radius, 0.],
            color: linear(color, alpha),
        });
    }

    // Bitmap glyphs keep the menu independent of system fonts.
    fn label(&mut self, center: Vec2, text: &str, scale: f32, color: [u8; 3]) {
        let mut left = center.x - (text.chars().count() as f32 * 13. - 2.) * scale / 2.;
        for c in text.chars() {
            let glyph: [u16; 11] = match c {
                '设' => [
                    0x43c, 0x124, 0x024, 0x043, 0x600, 0x27e, 0x222, 0x214, 0x308, 0x214, 0x063,
                ],
                '置' => [
                    0x7ff, 0x489, 0x7ff, 0x020, 0x7ff, 0x020, 0x1fc, 0x104, 0x1fc, 0x104, 0x7ff,
                ],
                '视' => [
                    0x43f, 0x121, 0x021, 0x729, 0x129, 0x229, 0x329, 0x629, 0x214, 0x225, 0x247,
                ],
                '角' => [
                    0x100, 0x1f8, 0x208, 0x7fe, 0x222, 0x3fe, 0x222, 0x3fe, 0x222, 0x222, 0x406,
                ],
                '灵' => [
                    0x3fe, 0x002, 0x1fe, 0x002, 0x3fe, 0x020, 0x222, 0x124, 0x070, 0x188, 0x607,
                ],
                '敏' => [
                    0x208, 0x3c8, 0x410, 0x3de, 0x254, 0x7d4, 0x254, 0x3c8, 0x248, 0x3d4, 0x42b,
                ],
                '度' => [
                    0x020, 0x7ff, 0x400, 0x5fc, 0x488, 0x4f8, 0x400, 0x5fc, 0x488, 0x470, 0x78f,
                ],
                '重' => [
                    0x00c, 0x3f0, 0x020, 0x7ff, 0x020, 0x3fe, 0x222, 0x3fe, 0x020, 0x1fc, 0x7ff,
                ],
                '返' => [
                    0x403, 0x17c, 0x040, 0x07e, 0x652, 0x24a, 0x244, 0x29a, 0x221, 0x500, 0x0ff,
                ],
                '回' => [
                    0x7ff, 0x401, 0x401, 0x4f9, 0x489, 0x489, 0x489, 0x4f9, 0x401, 0x401, 0x7ff,
                ],
                _ => [0; 11],
            };
            for (y, row) in glyph.iter().enumerate() {
                for x in 0..11 {
                    if row & (1 << (10 - x)) != 0 {
                        self.rect(
                            Vec2::new(
                                left + (x as f32 + 0.5) * scale,
                                center.y + (y as f32 - 5.) * scale,
                            ),
                            [scale; 2],
                            0.,
                            color,
                            1.,
                        );
                    }
                }
            }
            left += 13. * scale;
        }
    }
}

impl Hud {
    pub(crate) fn extent(w: u32, h: u32) -> Vec2 {
        let size = Vec2::new(w.max(1) as f32, h.max(1) as f32);
        size / (size.y / 360.).min(size.x / 340.)
    }
    pub(crate) fn stick_center(size: Vec2) -> Vec2 {
        Vec2::new(83., size.y - 83.)
    }
    pub(crate) fn control(&self, p: Vec2, size: Vec2) -> Control {
        let local = p - size * 0.5;
        if self.paused {
            if local.x.abs() <= 107. && (local.y - 2.).abs() <= 24. {
                return Control::Slider;
            }
            if (local.y - 59.).abs() <= 24. && local.x.abs() <= 108. && local.x.abs() >= 4. {
                return if local.x < 0. {
                    Control::Reset
                } else {
                    Control::Menu
                };
            }
            return Control::Ignore;
        }
        if (p - Vec2::new(size.x - 43., 39.)).abs().max_element() <= 24. {
            return Control::Menu;
        }
        if self.touch && p.distance(Self::stick_center(size)) <= 62. {
            return Control::Stick;
        }
        Control::Look
    }
    pub(crate) fn slider(&mut self, x: f32, size: Vec2) {
        self.sensitivity = 1. + ((x - size.x * 0.5) / 190.).clamp(-0.5, 0.5);
    }
    pub(crate) fn instances(&self, size: Vec2) -> Vec<InstanceData> {
        let mut paint = Paint(Vec::with_capacity(if self.paused { 512 } else { 24 }));
        let c = size * 0.5;
        if self.paused {
            paint.rect(c, size.to_array(), 0., INK, 0.32);
            paint.rect(c, [252., 206.], 16., INK, 1.);
            paint.label(c - Vec2::Y * 67., "设置", 2., CREAM);
            paint.label(c - Vec2::Y * 28., "灵敏度", 1.5, CREAM);
            paint.rect(c + Vec2::Y * 2., [190., 5.], 2., [79, 109, 109], 1.);
            let x = 190. * (self.sensitivity - 1.);
            paint.rect(
                c + Vec2::new((x - 95.) / 2., 2.),
                [x + 95., 5.],
                0.,
                PEACH,
                1.,
            );
            paint.rect(c + Vec2::new(x, 2.), [17., 17.], 8.5, CREAM, 1.);
            for (x, label, fill, text) in [
                (-56., "重置", [54, 85, 86], CREAM),
                (56., "返回", PEACH, INK),
            ] {
                let center = c + Vec2::new(x, 59.);
                paint.rect(center, [104., 48.], 9., fill, 1.);
                paint.label(center, label, 2., text);
            }
        } else {
            for axis in [Vec2::X, Vec2::Y] {
                for sign in [-1., 1.] {
                    let p = c + axis * 4.5 * sign;
                    paint.rect(p, (axis * 3. + Vec2::splat(2.7)).to_array(), 1., INK, 0.8);
                    paint.rect(p, (axis * 3. + Vec2::splat(1.3)).to_array(), 0.6, CREAM, 1.);
                }
            }
            let menu = Vec2::new(size.x - 43., 39.);
            paint.rect(menu, [36., 36.], 11., INK, 0.94);
            for dx in [-3.5, 3.5] {
                paint.rect(menu + Vec2::X * dx, [3., 14.], 1., CREAM, 1.);
            }
            if self.touch {
                let origin = Self::stick_center(size);
                paint.rect(origin, [98.; 2], 49., CREAM, 0.73);
                paint.rect(origin, [95.; 2], 47.5, INK, 0.62);
                paint.rect(
                    origin + Vec2::new(self.stick.x, -self.stick.y) * 30.,
                    [37.; 2],
                    18.5,
                    CREAM,
                    0.95,
                );
            }
        }
        paint.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_capture_taps_and_slider_stays_in_bounds() {
        for (w, h) in [(1280, 720), (1600, 720), (320, 640)] {
            let extent = Hud::extent(w, h);
            let mut ui = Hud {
                paused: true,
                ..Hud::default()
            };
            assert_eq!(ui.control(Vec2::ZERO, extent), Control::Ignore);
            assert_eq!(
                ui.control(extent * 0.5 + Vec2::new(56., 59.), extent),
                Control::Menu
            );
            ui.slider(-10., extent);
            assert_eq!(ui.sensitivity, 0.5);
            ui.slider(extent.x + 10., extent);
            assert_eq!(ui.sensitivity, 1.5);
            assert!(ui.instances(extent).len() <= 2048);
        }
    }
}
