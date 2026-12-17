//! Larp-Vannum's way to draw the settings menu and the shader progress: smooth letters of
//! their own widths (Archivo, as in the launcher; `sans.bin`, made by
//! `scripts/overlay_font.py`) on the same grid of rows and columns as the other panels, so
//! what a row means and where a click lands stays as it was ([`super::slider_column`]).
//!
//! One loud thing, as in the launcher: the mark's coral to violet, on the mark, on the line
//! over the panel and on what is filled. A row or tab that is selected is raised.

use std::sync::OnceLock;

use super::{Band, CELL_W, Look, OverlayPalette, Panel, Picture, Tone, palette, row_height, size, tone, top};

const DATA: &[u8] = include_bytes!("sans.bin");

/// Letters' sizes before scaling: a row's, the panel's name.
const TEXT: f32 = 16.5;
const NAME: f32 = 21.0;

/// In a row's last column: the line a list scrolls along, and the part of it in view.
pub const TRACK: char = '\u{1}';
pub const THUMB: char = '\u{2}';

#[derive(Clone, Copy)]
struct Glyph {
    advance: f32,
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    at: usize,
}

struct Face {
    em: f32,
    /// Both weights' glyphs, by character; the data's start in [`DATA`].
    glyphs: [Vec<(u32, Glyph)>; 2],
    data: usize,
}

fn u16_at(at: usize) -> u16 {
    u16::from_le_bytes([DATA[at], DATA[at + 1]])
}

fn u32_at(at: usize) -> u32 {
    u32::from_le_bytes([DATA[at], DATA[at + 1], DATA[at + 2], DATA[at + 3]])
}

fn face() -> &'static Face {
    static FACE: OnceLock<Face> = OnceLock::new();
    FACE.get_or_init(|| {
        const HEAD: usize = 18;
        assert_eq!(&DATA[..4], b"VSF1");
        let count = usize::from(u16_at(4));
        let one = |n: usize| {
            let at = 8 + n * HEAD;
            let signed = |at| i32::from(u16_at(at) as i16);
            (u32_at(at), Glyph {
                advance: f32::from(u16_at(at + 4)) / 16.0,
                left: signed(at + 6),
                top: signed(at + 8),
                width: usize::from(u16_at(at + 10)),
                height: usize::from(u16_at(at + 12)),
                at: u32_at(at + 14) as usize,
            })
        };
        Face {
            em: f32::from(u16_at(6)),
            glyphs: std::array::from_fn(|w| (0..count).map(|i| one(w * count + i)).collect()),
            data: 8 + 2 * count * HEAD,
        }
    })
}

impl Face {
    fn glyph(&self, strong: bool, c: char) -> Glyph {
        let glyphs = &self.glyphs[usize::from(strong)];
        let find = |c: char| glyphs.iter().find(|g| g.0 == c as u32).map(|g| g.1);
        find(c).or_else(|| find('?')).expect("the font has a question mark")
    }

    /// The coverage of a pixel of `g`, 0 to 15.
    fn cover(&self, g: &Glyph, x: usize, y: usize) -> u8 {
        let byte = DATA[self.data + g.at + y * g.width.div_ceil(2) + x / 2];
        if x % 2 == 0 { byte & 15 } else { byte >> 4 }
    }
}

/// The length of `text` at `px` pixels an em.
fn length(text: &str, px: f32, strong: bool) -> f32 {
    let f = face();
    text.chars().map(|c| f.glyph(strong, c).advance).sum::<f32>() * px / f.em
}

struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 3]>,
}

impl Canvas {
    fn lay(&mut self, x: i32, y: i32, colour: [u8; 3], cover: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || cover <= 0.0 {
            return;
        }
        let under = &mut self.pixels[(y as u32 * self.width + x as u32) as usize];
        *under = super::blend(*under, colour, cover.min(1.0));
    }

    /// A box with round corners, filled with `at`'s colour along its width (0 to 1).
    fn round(&mut self, [x0, y0, x1, y1]: [f32; 4], radius: f32, at: impl Fn(f32) -> [u8; 3]) {
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let radius = radius.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        for y in y0.floor() as i32..y1.ceil() as i32 {
            for x in x0.floor() as i32..x1.ceil() as i32 {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                // The distance to the box shrunk by the radius: the edge is smooth over a pixel.
                let dx = (x0 + radius - cx).max(cx - (x1 - radius)).max(0.0);
                let dy = (y0 + radius - cy).max(cy - (y1 - radius)).max(0.0);
                let out = if radius > 0.0 { dx.hypot(dy) - radius } else { dx.max(dy) - 0.5 };
                self.lay(x, y, at(((cx - x0) / (x1 - x0)).clamp(0.0, 1.0)), (0.5 - out).clamp(0.0, 1.0));
            }
        }
    }

    fn fill(&mut self, [x0, y0, x1, y1]: [u32; 4], colour: [u8; 3]) {
        for y in y0..y1.min(self.height) {
            for x in x0..x1.min(self.width) {
                self.pixels[(y * self.width + x) as usize] = colour;
            }
        }
    }

    /// `text` from `x` on the line `baseline`, nothing past `right`. What does not fit ends
    /// in three dots.
    fn text(&mut self, text: &str, mut x: f32, baseline: f32, px: f32, strong: bool, colour: [u8; 3], right: f32) {
        let f = face();
        let k = px / f.em;
        let cut = x + length(text, px, strong) > right + 0.5;
        let dots = if cut { length("…", px, strong) } else { 0.0 };
        for c in text.chars().map(Some).chain([None]) {
            let g = f.glyph(strong, c.unwrap_or('…'));
            let last = cut && (c.is_none() || x + g.advance * k + dots > right);
            let g = if last { f.glyph(strong, '…') } else { g };
            if c.is_none() && !cut {
                return;
            }
            self.letter(f, &g, x, baseline, k, colour);
            if last {
                return;
            }
            x += g.advance * k;
        }
    }

    /// Each pixel gets what the letter's pixels under it cover, so it stays smooth at any size.
    fn letter(&mut self, f: &Face, g: &Glyph, x: f32, baseline: f32, k: f32, colour: [u8; 3]) {
        if g.width == 0 || g.height == 0 {
            return;
        }
        let (left, top) = (x + g.left as f32 * k, baseline - g.top as f32 * k);
        let (right, bottom) = (left + g.width as f32 * k, top + g.height as f32 * k);
        for py in top.floor() as i32..bottom.ceil() as i32 {
            let v0 = ((py as f32 - top) / k).max(0.0);
            let v1 = ((py as f32 + 1.0 - top) / k).min(g.height as f32);
            for px in left.floor() as i32..right.ceil() as i32 {
                let u0 = ((px as f32 - left) / k).max(0.0);
                let u1 = ((px as f32 + 1.0 - left) / k).min(g.width as f32);
                let mut sum = 0.0;
                for gy in v0 as usize..(v1.ceil() as usize).min(g.height) {
                    let tall = v1.min(gy as f32 + 1.0) - v0.max(gy as f32);
                    for gx in u0 as usize..(u1.ceil() as usize).min(g.width) {
                        let wide = u1.min(gx as f32 + 1.0) - u0.max(gx as f32);
                        sum += tall.max(0.0) * wide.max(0.0) * f32::from(f.cover(g, gx, gy));
                    }
                }
                // Light letters on a dark panel look thin at their true coverage.
                let cover = (sum * k * k / 15.0).clamp(0.0, 1.0);
                self.lay(px, py, colour, cover.powf(0.82));
            }
        }
    }

    /// Vannum's mark, `width` wide: the V cut by two speed lines (`launcher/src/brand.ts`).
    fn mark(&mut self, x: f32, y: f32, width: f32, p: &OverlayPalette) -> f32 {
        const V: [[f32; 2]; 7] = [[190., 250.], [350., 250.], [512., 640.], [674., 250.], [834., 250.], [585., 800.], [439., 800.]];
        const CUTS: [[[f32; 2]; 4]; 2] = [
            [[150., 418.], [880., 372.], [880., 396.], [150., 442.]],
            [[150., 546.], [880., 500.], [880., 524.], [150., 570.]],
        ];
        fn inside(shape: &[[f32; 2]], [px, py]: [f32; 2]) -> bool {
            let mut within = false;
            for (i, a) in shape.iter().enumerate() {
                let b = shape[(i + 1) % shape.len()];
                if (a[1] > py) != (b[1] > py) && px < (b[0] - a[0]) * (py - a[1]) / (b[1] - a[1]) + a[0] {
                    within = !within;
                }
            }
            within
        }
        const N: i32 = 5;
        let k = 644.0 / width;
        let tall = 550.0 / k;
        for py in 0..tall.ceil() as i32 {
            for px in 0..width.ceil() as i32 {
                let mut hits = 0;
                for s in 0..N * N {
                    let at = |v: i32, sub: i32| (v as f32 + (sub as f32 + 0.5) / N as f32) * k;
                    let spot = [190.0 + at(px, s % N), 250.0 + at(py, s / N)];
                    hits += i32::from(inside(&V, spot) && !CUTS.iter().any(|c| inside(c, spot)));
                }
                let colour = super::blend(p.dusk, p.accent, py as f32 / tall);
                self.lay(x as i32 + px, y as i32 + py, colour, hits as f32 / (N * N) as f32);
            }
        }
        tall
    }
}

/// [`super::raster`] for a look with smooth letters.
pub(super) fn raster(panel: &Panel, look: Look) -> Picture {
    let p = palette();
    let (w, h) = size(panel, &look);
    let px = |v: u32| look.px(v);
    let s = look.scale;
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut c = Canvas { width, height, pixels: vec![p.bg; (width * height) as usize] };
    let dusk = |t: f32| super::blend(p.dusk, p.accent, t);
    c.fill([0, 0, width, one], p.border_strong);
    c.fill([0, height - one, width, height], p.border_strong);
    c.fill([0, 0, one, height], p.border_strong);
    c.fill([width - one, 0, width, height], p.border_strong);
    let (left, right) = (px(look.margin) as f32, (width - px(look.margin)) as f32);
    let edge = |column: u32| px(look.margin + column * CELL_W);
    let mut y = top(panel, &look);
    for (n, row) in panel.rows.iter().enumerate() {
        let rh = row_height(&row.band, &look);
        let (y0, y1) = (px(y), px(y + rh));
        let mid = (y0 + y1) as f32 / 2.0;
        // Capitals stand in the middle of the row.
        let line = |size: f32| mid + size * s * 0.343;
        y += rh;
        match &row.band {
            Band::Title => {
                c.fill([one, y0, width - one, y1], p.bg_elevated);
                c.fill([one, y1.saturating_sub(one), width - one, y1], p.border);
                let mark = 27.0 * s;
                c.mark(left, (mid - mark * 0.427).round(), mark, p);
                let Some((name, tabs)) = row.spans.split_first() else { continue };
                c.text(&name.text, left + mark + 11.0 * s, line(NAME), NAME * s, true, p.fg, right);
                // The tabs stand against the right side, the open one raised.
                let pad = 14.0 * s;
                let mut x = right;
                for tab in tabs.iter().rev() {
                    let open = tab.tone == Tone::Value;
                    let long = length(&tab.text, TEXT * s, open);
                    let from = x - long - 2.0 * pad;
                    if open {
                        c.round([from, mid - 16.0 * s, x, mid + 16.0 * s], 8.0 * s, |_| p.surface_hover);
                    }
                    let colour = if open { p.fg } else { p.fg_muted };
                    c.text(&tab.text, from + pad, line(TEXT), TEXT * s, open, colour, right);
                    x = from - 2.0 * s;
                }
                continue;
            }
            // (the name's row has its own line below it)
            Band::Rule if n > 0 && panel.rows[n - 1].band == Band::Title => continue,
            Band::Rule => {
                let line = px(y - rh / 2);
                c.fill([px(look.margin), line, width - px(look.margin), line + one], p.border);
                continue;
            }
            Band::Meter { parts, mark, thick } => {
                let thick = f32::from(*thick) * s;
                let (t, b) = (y0 as f32 + s, y0 as f32 + s + thick);
                c.round([left, t, right, b], thick / 2.0, |_| p.surface_hover);
                let along = |v: u64| left + (right - left) * v as f32 / f32::from(u16::MAX);
                let mut at = 0u64;
                for &(len, colour) in parts {
                    let next = (at + u64::from(len)).min(u64::from(u16::MAX));
                    let (x0, x1) = (along(at), along(next));
                    // The accent runs from coral to violet over the whole track, so what is
                    // filled shows its colour at that place.
                    let shade = |t: f32| if colour == p.accent { dusk((x0 + (x1 - x0) * t - left) / (right - left)) } else { colour };
                    c.round([x0, t, x1, b], thick / 2.0, shade);
                    at = next;
                }
                if let Some(mark) = mark {
                    let x = along(u64::from(*mark));
                    c.fill([x as u32, y0, x as u32 + one, y1], p.fg);
                }
                continue;
            }
            Band::Selected | Band::Slider { selected: true, .. } => {
                let side = (px(look.margin) / 2) as f32;
                c.round([side, y0 as f32 + s, width as f32 - side, y1 as f32 - s], 7.0 * s, |_| p.surface);
                let bar = [side, y0 as f32 + 6.0 * s, side + 3.0 * s, y1 as f32 - 6.0 * s];
                for (n, part) in (bar[1] as i32..bar[3] as i32).enumerate() {
                    let colour = dusk(n as f32 / (bar[3] - bar[1]));
                    c.fill([bar[0] as u32, part as u32, bar[2].round() as u32, part as u32 + 1], colour);
                }
            }
            Band::Plain | Band::Head | Band::Bars(_) | Band::Slider { selected: false, .. } => {}
        }
        if let Band::Slider { start, end, mark, .. } = row.band {
            let (x0, x1) = (edge(u32::from(start)) as f32, edge(u32::from(end)) as f32);
            let x = x0 + (x1 - x0) * f32::from(mark) / f32::from(u16::MAX);
            c.round([x0, mid - 2.5 * s, x1, mid + 2.5 * s], 2.5 * s, |_| p.border_strong);
            c.round([x0, mid - 2.5 * s, x, mid + 2.5 * s], 2.5 * s, |t| dusk(t * (x - x0) / (x1 - x0)));
            c.round([x - 7.0 * s, mid - 7.0 * s, x + 7.0 * s, mid + 7.0 * s], 7.0 * s, |_| p.fg);
        }
        for span in &row.spans {
            if let Some(sign @ (TRACK | THUMB)) = span.text.chars().next() {
                let (x0, x1) = (right + 5.0 * s, right + 8.0 * s);
                let colour = if sign == THUMB { p.border_strong } else { p.surface };
                c.fill([x0 as u32, y0, x1 as u32, y1], colour);
                continue;
            }
            let strong = span.tone == Tone::Heading;
            // What ends at the last column stands against the right side.
            let ends = u32::from(span.column) + span.text.chars().count() as u32 == u32::from(panel.columns);
            let x = if ends { right - length(&span.text, TEXT * s, strong) } else { edge(u32::from(span.column)) as f32 };
            c.text(&span.text, x, line(TEXT), TEXT * s, strong, tone(span.tone), right);
        }
    }
    let stripe = px(2).max(1);
    for x in one..width.saturating_sub(one) {
        c.fill([x, one, x + 1, (one + stripe).min(height)], dusk(x as f32 / width as f32));
    }
    Picture { width, height, pixels: c.pixels }
}

#[cfg(test)]
mod sans_tests {
    use super::*;
    use super::super::{Row, Span};

    #[test]
    fn every_letter_is_whole_and_figures_are_of_one_width() {
        let f = face();
        for strong in [false, true] {
            for c in (' '..='~').chain("·…‹›•–".chars()) {
                let g = f.glyph(strong, c);
                assert!(g.advance > 0.0 && (c == ' ' || g.width * g.height > 0), "{c}");
                let ink = (0..g.height).any(|y| (0..g.width).any(|x| f.cover(&g, x, y) > 8));
                assert!(c == ' ' || ink, "{c} has no ink");
            }
            let wide = f.glyph(strong, '0').advance;
            assert!(('1'..='9').all(|c| f.glyph(strong, c).advance == wide));
        }
        assert_eq!(length("a\u{4e2d}", 64.0, false), length("a?", 64.0, false));
    }

    #[test]
    fn text_stays_inside_the_panel_at_every_scale() {
        let spans = vec![
            Span { column: 0, text: "W".repeat(90), tone: Tone::Text },
            Span { column: 30, text: "0123456789".into(), tone: Tone::Value },
        ];
        let panel = Panel {
            columns: 40,
            rows: vec![
                Row { band: Band::Title, spans: vec![Span { column: 1, text: "Settings".into(), tone: Tone::Heading }] },
                Row { band: Band::Selected, spans: spans.clone() },
                Row { band: Band::Plain, spans },
                Row { band: Band::Meter { parts: vec![(u16::MAX, palette().accent)], mark: Some(1), thick: 6 }, spans: vec![] },
            ],
        };
        for look in [Look::menu(1), Look::menu(2), Look::banner(0.5), Look::banner(0.75), Look::banner(1.5)] {
            let image = raster(&panel, look);
            assert_eq!(image.pixels.len(), (image.width * image.height) as usize);
            let one = look.px(1).max(1);
            for y in look.px(60)..image.height {
                assert_eq!(image.pixels[(y * image.width + image.width - one) as usize], palette().border_strong);
            }
        }
    }
}
