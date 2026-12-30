//! Layout, diagnostics and rendering share the same bundled fonts and fallback order.
use glam::Vec2;
use std::{collections::HashMap, sync::LazyLock};
use swash::{
    Charmap, FontRef, GlyphId, GlyphMetrics,
    scale::{Render, ScaleContext, Source},
};

#[cfg(not(all(windows, feature = "shared-fonts")))]
fn font_data() -> [&'static [u8]; 2] {
    [
        include_bytes!("../../fonts/SourceHanSansSC-VF.ttf"),
        include_bytes!("../../fonts/NotoEmoji.ttf"),
    ]
}

#[cfg(all(windows, feature = "shared-fonts"))]
fn font_data() -> [&'static [u8]; 2] {
    static FILES: LazyLock<[Vec<u8>; 2]> = LazyLock::new(|| {
        let exe = std::env::current_exe().expect("Windows executable path");
        let dir = exe.parent().unwrap().join("fonts");
        ["SourceHanSansSC-VF.ttf", "NotoEmoji.ttf"].map(|name| {
            let path = dir.join(name);
            std::fs::read(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
        })
    });
    [&FILES[0], &FILES[1]]
}

const FALLBACK: char = '□';
pub(crate) const ATLAS_SIZE: u32 = 1024;
const CELL: u32 = 64;
const COLUMNS: u32 = ATLAS_SIZE / CELL;
const CAPACITY: usize = (COLUMNS * COLUMNS) as usize;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Face {
    Body,
    Bold,
    Emoji,
}

struct Instance {
    font: FontRef<'static>,
    coords: &'static [i16],
    charmap: Charmap<'static>,
    metrics: GlyphMetrics<'static>,
}

impl Face {
    fn instance(self) -> &'static Instance {
        // Keep the same variation coordinates for advance widths and outlines.
        static FONTS: LazyLock<[(FontRef<'static>, Vec<i16>); 3]> = LazyLock::new(|| {
            let [text, emoji] = font_data();
            [(text, 500.), (text, 660.), (emoji, 450.)].map(|(data, weight)| {
                let font = FontRef::from_index(data, 0).expect("bundled HUD font");
                let coords = font
                    .variations()
                    .normalized_coords([("wght", weight)])
                    .collect();
                (font, coords)
            })
        });
        static FACES: LazyLock<[Instance; 3]> = LazyLock::new(|| {
            FONTS.each_ref().map(|(font, coords)| Instance {
                font: *font,
                coords,
                charmap: font.charmap(),
                metrics: font.glyph_metrics(coords).scale(1.),
            })
        });
        &FACES[self as usize]
    }

    fn lookup(self, c: char) -> Option<(Self, GlyphId)> {
        [self, Self::Emoji].into_iter().find_map(|face| {
            let id = face.instance().charmap.map(c);
            (id != 0).then_some((face, id))
        })
    }

    fn resolve(self, c: char) -> (Self, GlyphId) {
        self.lookup(c)
            .unwrap_or_else(|| (self, self.instance().charmap.map(FALLBACK)))
    }

    fn em_scale(self) -> f32 {
        // Noto Emoji's 2600-unit advance is wider than its 2048-unit em.
        if self == Self::Emoji { 0.84 } else { 1. }
    }

    // Advances in em. Both weights have tabular digits, including the decimal timer.
    pub(super) fn advance(self, c: char) -> f32 {
        let (face, id) = self.resolve(c);
        face.em_scale() * face.instance().metrics.advance_width(id)
    }

    pub(super) fn width(self, text: &str) -> f32 {
        text.chars().map(|c| self.advance(c)).sum()
    }
}

pub(super) fn supports(c: char) -> bool {
    c == '\n' || Face::Body.lookup(c).is_some()
}

// Prefer a word boundary for Latin text and allow a break between ideographs.
pub(super) fn wrap(text: &str, limit: f32) -> (&str, &str) {
    let mut width = 0.;
    let mut boundary = 0;
    for (index, c) in text.char_indices() {
        if c == '\n' {
            return (&text[..index], text[index + 1..].trim_start());
        }
        if c.is_whitespace() || ('\u{4e00}'..='\u{9fff}').contains(&c) {
            boundary = index;
        }
        width += Face::Body.advance(c);
        if width > limit && index > 0 {
            let at = if boundary == 0 { index } else { boundary };
            return (text[..at].trim_end(), text[at..].trim_start());
        }
    }
    (text, "")
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    face: Face,
    glyph: GlyphId,
    pixels: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Mask {
    pub origin: [u32; 2],
    pub offset: Vec2,
    pub size: Vec2,
}

pub(crate) struct Upload {
    pub origin: [u32; 2],
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
}

/// Device-local. A resize can reuse any mask with a matching physical size.
#[derive(Default)]
pub(crate) struct GlyphAtlas {
    context: ScaleContext,
    entries: HashMap<Key, (Mask, u64)>,
    frame: u64,
    pub uploads: Vec<Upload>,
}

impl GlyphAtlas {
    pub(super) fn begin_frame(&mut self) {
        self.uploads.clear();
        self.frame += 1;
    }

    fn reserve(&mut self) -> Option<[u32; 2]> {
        if self.entries.len() < CAPACITY {
            let index = self.entries.len() as u32;
            return Some([index % COLUMNS * CELL, index / COLUMNS * CELL]);
        }
        // Never evict a mask already referenced by this frame's instances.
        let (&oldest, _) = self
            .entries
            .iter()
            .filter(|(_, (_, stamp))| *stamp != self.frame)
            .min_by_key(|(_, (_, stamp))| *stamp)?;
        self.entries.remove(&oldest).map(|(mask, _)| mask.origin)
    }

    pub(super) fn mask(&mut self, style: Face, c: char, pixels: u32) -> Option<Mask> {
        let (face, glyph) = style.resolve(c);
        let key = Key {
            face,
            glyph,
            pixels,
        };
        if let Some((mask, stamp)) = self.entries.get_mut(&key) {
            *stamp = self.frame;
            return Some(*mask);
        }
        let instance = face.instance();
        let mut scaler = self
            .context
            .builder(instance.font)
            .size(pixels as f32 * face.em_scale())
            .normalized_coords(instance.coords)
            .build();
        let image = Render::new(&[Source::Outline]).render(&mut scaler, glyph)?;
        let placement = image.placement;
        let (width, height) = (placement.width, placement.height);
        if width == 0 || height == 0 || width > CELL || height > CELL {
            return None;
        }
        let origin = self.reserve()?;
        self.uploads.push(Upload {
            origin,
            width,
            height,
            coverage: image.data,
        });
        let lift = if face == Face::Emoji {
            (pixels as f32 * 0.09).round()
        } else {
            0.
        };
        let mask = Mask {
            origin,
            offset: Vec2::new(placement.left as f32, -placement.top as f32 - lift),
            size: Vec2::new(width as f32, height as f32),
        };
        self.entries.insert(key, (mask, self.frame));
        Some(mask)
    }
}
