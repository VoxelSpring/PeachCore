//! One embedded face for layout, missing-glyph diagnostics and coverage masks.
use ab_glyph::{Font, FontRef, GlyphId, VariableFont};
use glam::Vec2;
use std::{collections::HashMap, sync::LazyLock};

const DATA: &[u8] = include_bytes!("../../fonts/PeachSansCN.ttf");
const FALLBACK: char = '□';
pub(crate) const ATLAS_SIZE: u32 = 1024;
const CELL: u32 = 64;
const COLUMNS: u32 = ATLAS_SIZE / CELL;
const CAPACITY: usize = (COLUMNS * COLUMNS) as usize;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Weight {
    Body,
    Bold,
}

impl Weight {
    fn face(self) -> &'static FontRef<'static> {
        static FACES: LazyLock<[FontRef<'static>; 2]> = LazyLock::new(|| {
            [500., 660.].map(|weight| {
                let mut font = FontRef::try_from_slice(DATA).expect("embedded Peach Sans CN");
                assert!(font.set_variation(b"wght", weight));
                font
            })
        });
        &FACES[self as usize]
    }

    fn id(self, c: char) -> GlyphId {
        let font = self.face();
        let id = font.glyph_id(c);
        if id.0 == 0 {
            font.glyph_id(FALLBACK)
        } else {
            id
        }
    }

    // Advances in em. Both weights have tabular digits, including the decimal timer.
    pub(super) fn advance(self, c: char) -> f32 {
        let font = self.face();
        font.h_advance_unscaled(self.id(c)) / font.units_per_em().unwrap()
    }

    pub(super) fn width(self, text: &str) -> f32 {
        text.chars().map(|c| self.advance(c)).sum()
    }
}

pub(super) fn supports(c: char) -> bool {
    c == '\n' || Weight::Body.face().glyph_id(c).0 != 0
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
        width += Weight::Body.advance(c);
        if width > limit && index > 0 {
            let at = if boundary == 0 { index } else { boundary };
            return (text[..at].trim_end(), text[at..].trim_start());
        }
    }
    (text, "")
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    weight: Weight,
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

    pub(super) fn mask(&mut self, weight: Weight, c: char, pixels: u32) -> Option<Mask> {
        let key = Key {
            weight,
            glyph: weight.id(c),
            pixels,
        };
        if let Some((mask, stamp)) = self.entries.get_mut(&key) {
            *stamp = self.frame;
            return Some(*mask);
        }
        let font = weight.face();
        // ab_glyph scales by ascent minus descent, while our sizes are ems.
        let scale = pixels as f32 * font.height_unscaled() / font.units_per_em().unwrap();
        let outline = font.outline_glyph(key.glyph.with_scale(scale))?;
        let bounds = outline.px_bounds();
        let width = bounds.width() as u32;
        let height = bounds.height() as u32;
        if width > CELL || height > CELL {
            return None;
        }
        let origin = self.reserve()?;
        let mut coverage = vec![0; (width * height) as usize];
        outline.draw(|x, y, alpha| {
            coverage[(y * width + x) as usize] = (alpha * 255.).round() as u8;
        });
        self.uploads.push(Upload {
            origin,
            width,
            height,
            coverage,
        });
        let mask = Mask {
            origin,
            offset: Vec2::new(bounds.min.x, bounds.min.y),
            size: Vec2::new(width as f32, height as f32),
        };
        self.entries.insert(key, (mask, self.frame));
        Some(mask)
    }
}
