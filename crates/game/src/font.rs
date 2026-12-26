//! Text, in the font pygame uses by default (FreeSansBold).

use std::cell::RefCell;
use std::collections::HashMap;

use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;
use swash::FontRef;

use crate::gfx::{blend, rgba, Rgb, Surface};

static TTF: &[u8] = include_bytes!("../assets/freesansbold.ttf");

struct Glyph {
    left: i32,
    top: i32, // above the baseline
    w: i32,
    h: i32,
    advance: i32,
    data: Vec<u8>, // coverage
}

pub struct Font {
    pub height: i32,
    ascent: i32,
    glyphs: RefCell<HashMap<char, Glyph>>,
}

impl Font {
    /// `size` is in pygame's units for its default font (about 1.45x the pixel size).
    pub fn new(size: i32) -> Self {
        let px = ((size as f64 * 0.6875) as i32).max(1);
        Font { height: px, ascent: (px as f64 * 0.8).ceil() as i32, glyphs: RefCell::default() }
    }

    fn rasterise(&self, c: char) -> Glyph {
        let font = FontRef::from_index(TTF, 0).expect("embedded font");
        let id = font.charmap().map(c);
        let px = self.height as f32;
        let advance = font.glyph_metrics(&[]).scale(px).advance_width(id).round() as i32;
        let mut ctx = ScaleContext::new();
        let mut scaler = ctx.builder(font).size(px).hint(true).build();
        let img = Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut scaler, id);
        let Some(img) = img else {
            return Glyph { left: 0, top: 0, w: 0, h: 0, advance, data: Vec::new() };
        };
        let p = img.placement;
        Glyph { left: p.left, top: p.top, w: p.width as i32, h: p.height as i32, advance, data: img.data }
    }

    fn each(&self, text: &str, mut f: impl FnMut(i32, &Glyph)) -> i32 {
        let mut glyphs = self.glyphs.borrow_mut();
        let mut x = 0;
        for c in text.chars() {
            let g = glyphs.entry(c).or_insert_with(|| self.rasterise(c));
            f(x, g);
            x += g.advance;
        }
        x
    }

    pub fn width(&self, text: &str) -> i32 {
        self.each(text, |_, _| ())
    }

    /// Draw with the top left at (x, y).
    pub fn draw(&self, dst: &mut Surface, text: &str, color: Rgb, x: i32, y: i32) {
        self.draw_alpha(dst, text, color, x, y, 255);
    }

    pub fn draw_alpha(&self, dst: &mut Surface, text: &str, color: Rgb, x: i32, y: i32, alpha: i32) {
        self.each(text, |gx, g| {
            for row in 0..g.h {
                let dy = y + self.ascent - g.top + row;
                if dy < 0 || dy >= dst.h {
                    continue;
                }
                for col in 0..g.w {
                    let dx = x + gx + g.left + col;
                    let a = g.data[(row * g.w + col) as usize] as i32 * alpha / 255;
                    if a > 0 && dx >= 0 && dx < dst.w {
                        let d = &mut dst.px[(dy * dst.w + dx) as usize];
                        *d = blend(*d, rgba(color, a as u8));
                    }
                }
            }
        });
    }

    /// Draw centred on (cx, cy).
    pub fn center(&self, dst: &mut Surface, text: &str, color: Rgb, cx: i32, cy: i32) {
        self.center_alpha(dst, text, color, cx, cy, 255);
    }

    pub fn center_alpha(&self, dst: &mut Surface, text: &str, color: Rgb, cx: i32, cy: i32, alpha: i32) {
        self.draw_alpha(dst, text, color, cx - self.width(text) / 2, cy - self.height / 2, alpha);
    }
}
