//! The title of the song as solid letters: the outlines of the display face on one, two or three lines, as a field of
//! distances the scene's rays walk through. The distance is exact, so the sides of the letters are smooth. Pure.

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use super::table::Board;

/// From one line to the next, in ems: the lines are stacked as tight as posters are.
const LEAD: f32 = 0.86;
/// The room the letters have on the table, in its units: they stand in its middle.
pub const ROOM: (f32, f32) = (10.6, 3.5);
/// Letters are never larger than this (a title of two letters would be a monument), in units an em.
const LARGEST: f32 = 4.4;
/// The longest side of the field, and how far from an edge distances are kept, in its pixels.
const SIDE: f32 = 1280.0;
const REACH: f32 = 26.0;
/// The longest piece of an outline, in pixels of the field.
const PIECE: f32 = 4.0;
/// Beyond this a title is a sentence: what stands on the table would be too small to read.
const LONGEST: usize = 64;

/// The letters, ready for the graphics card.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub width: u32,
    pub height: u32,
    /// Half floats: the distance from the nearest edge, positive inside, in widths of the field.
    pub data: Vec<u8>,
    /// How wide the field is on the table, in its units.
    pub units: f32,
}

impl Field {
    /// The board the letters are cut from, on the table.
    pub fn board(&self) -> Board {
        let unit = self.units / self.width as f32;
        Board { wide: self.units, tall: self.height as f32 * unit, foot: REACH * unit }
    }
}

type Point = (f32, f32);

/// Outlines as straight pieces, `y` downwards.
struct Pen {
    pieces: Vec<(Point, Point)>,
    at: Point,
    start: Point,
    shift: Point,
    scale: f32,
}

impl Pen {
    fn place(&self, x: f32, y: f32) -> Point {
        (self.shift.0 + x * self.scale, self.shift.1 - y * self.scale)
    }

    fn to(&mut self, next: Point) {
        // In short pieces: where two strokes overlap, only the part inside the other is not an edge.
        let (from, long) = (self.at, (next.0 - self.at.0).hypot(next.1 - self.at.1));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (long / PIECE).ceil().max(1.0) as u16;
        for i in 1..=steps {
            let t = f32::from(i) / f32::from(steps);
            let next = (from.0 + (next.0 - from.0) * t, from.1 + (next.1 - from.1) * t);
            self.pieces.push((self.at, next));
            self.at = next;
        }
    }

    fn curve(&mut self, steps: usize, at: impl Fn(f32) -> Point) {
        for i in 1..=steps {
            self.to(at(i as f32 / steps as f32));
        }
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.place(x, y);
        self.start = self.at;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let next = self.place(x, y);
        self.to(next);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, self.place(x1, y1), self.place(x, y));
        self.curve(8, |t| {
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32| u * u * a + 2.0 * u * t * b + t * t * c;
            (mix(a.0, b.0, c.0), mix(a.1, b.1, c.1))
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, self.place(x1, y1), self.place(x2, y2), self.place(x, y));
        self.curve(12, |t| {
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
        });
    }

    fn close(&mut self) {
        let start = self.start;
        if self.at != start {
            self.to(start);
        }
    }
}

/// The title without what is not its name: «(feat. …)», «[Live]», «- Remastered 2009».
fn name(title: &str) -> &str {
    let end =
        [" (", " [", " - ", " – "].iter().filter_map(|mark| title.find(mark)).min().unwrap_or(title.len());
    let short = title[..end].trim();
    if short.chars().count() >= 2 { short } else { title.trim() }
}

/// How the words fall on `lines` lines so that the widest is as narrow as it can be: where each line ends.
fn breaks(widths: &[f32], space: f32, lines: usize) -> Vec<usize> {
    let wide = |from: usize, to: usize| {
        widths[from..to].iter().sum::<f32>() + space * (to - from).saturating_sub(1) as f32
    };
    // Few words and three lines at most: every way of breaking them is tried.
    fn best(
        from: usize,
        lines: usize,
        count: usize,
        wide: &dyn Fn(usize, usize) -> f32,
    ) -> (f32, Vec<usize>) {
        if lines == 1 {
            return (wide(from, count), vec![count]);
        }
        (from + 1..=count + 1 - lines)
            .map(|end| {
                let (rest, mut ends) = best(end, lines - 1, count, wide);
                ends.insert(0, end);
                (rest.max(wide(from, end)), ends)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((f32::MAX, vec![count]))
    }
    best(0, lines, widths.len(), &wide).1
}

/// The winding of the outline round a point.
fn winding(pieces: &[(Point, Point)], at: Point) -> i32 {
    pieces
        .iter()
        .filter_map(|&(a, b)| crossing(a, b, at.1).filter(|(x, _)| *x > at.0))
        .map(|(_, turn)| turn)
        .sum()
}

/// Where a piece crosses the row `y`, and which way it goes.
fn crossing(a: Point, b: Point, y: f32) -> Option<(f32, i32)> {
    let down = a.1 <= y && b.1 > y;
    let up = b.1 <= y && a.1 > y;
    (down || up).then(|| (a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0), if down { 1 } else { -1 }))
}

fn from_piece(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let t = if long > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / long).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// A small number as a half float.
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let exponent = i32::try_from((bits >> 23) & 0xff).unwrap_or(0) - 112;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (sign, rest) = (((bits >> 16) & 0x8000) as u16, ((bits >> 13) & 0x3ff) as u16);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    if exponent <= 0 { sign } else { sign | ((exponent.min(30) as u16) << 10) | rest }
}

/// Whether the face can write the title, and it is short enough to stand on the table.
pub fn writes(title: &str, font: &[u8]) -> bool {
    let name = name(title);
    let Ok(face) = FontRef::new(font) else { return false };
    let charmap = face.charmap();
    let letters = || name.chars().filter(|letter| !letter.is_whitespace());
    letters().count() > 0
        && name.chars().count() <= LONGEST
        && letters().all(|letter| charmap.map(letter).is_some())
}

/// The letters of `title` in the face `font`; `None` when the face cannot write them (another script) or they are too
/// many to stand on a table: the title is then printed flat.
pub fn field(title: &str, font: &[u8]) -> Option<Field> {
    if !writes(title, font) {
        return None;
    }
    let name = name(title);
    let face = FontRef::new(font).ok()?;
    let em = f32::from(face.metrics(Size::unscaled(), LocationRef::default()).units_per_em);
    let metrics = face.glyph_metrics(Size::unscaled(), LocationRef::default());
    let (charmap, outlines) = (face.charmap(), face.outline_glyphs());
    let advance = |glyph: GlyphId| metrics.advance_width(glyph).unwrap_or(0.0) / em;
    let words: Vec<Vec<GlyphId>> = name
        .split_whitespace()
        .map(|word| word.chars().map(|letter| charmap.map(letter)).collect::<Option<Vec<_>>>())
        .collect::<Option<_>>()?;
    let widths: Vec<f32> = words.iter().map(|word| word.iter().map(|glyph| advance(*glyph)).sum()).collect();
    let space = charmap.map(' ').map_or(0.25, advance);

    // As large as they can be in the room there is, on one line or more.
    let (scale, ends) = (1..=words.len().min(3))
        .map(|lines| {
            let ends = breaks(&widths, space, lines);
            let mut from = 0;
            let widest = ends
                .iter()
                .map(|&end| {
                    let wide = widths[from..end].iter().sum::<f32>() + space * (end - from - 1) as f32;
                    from = end;
                    wide
                })
                .fold(0.0, f32::max);
            let tall = LEAD * lines as f32;
            ((ROOM.0 / widest.max(0.01)).min(ROOM.1 / tall).min(LARGEST), ends)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;

    // Drawn once at a scale of one em, to know how large the ink is.
    let draw = |scale: f32, shift: Point| {
        let mut pen = Pen { pieces: Vec::new(), at: shift, start: shift, shift, scale: scale / em };
        let mut from = 0;
        for (line, &end) in ends.iter().enumerate() {
            pen.shift = (shift.0, shift.1 + line as f32 * LEAD * scale);
            for (ix, word) in words[from..end].iter().enumerate() {
                if ix > 0 {
                    pen.shift.0 += space * scale;
                }
                for glyph in word {
                    if let Some(outline) = outlines.get(*glyph) {
                        // A glyph that does not draw leaves its room empty, as a space does.
                        let _ = outline
                            .draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen);
                    }
                    pen.shift.0 += advance(*glyph) * scale;
                }
            }
            from = end;
        }
        pen.pieces
    };
    let ink = |pieces: &[(Point, Point)]| {
        pieces
            .iter()
            .flat_map(|(a, b)| [*a, *b])
            .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(x0, y0, x1, y1), (x, y)| {
                (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
            })
    };
    let (x0, y0, x1, y1) = ink(&draw(1.0, (0.0, 0.0)));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let pixels = ((SIDE - 2.0 * REACH) / (x1 - x0)).min((SIDE * 0.5 - 2.0 * REACH) / (y1 - y0));
    let pieces = draw(pixels, (REACH - x0 * pixels, REACH - y0 * pixels));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (width, height) = (
        ((x1 - x0) * pixels + 2.0 * REACH).ceil() as usize,
        ((y1 - y0) * pixels + 2.0 * REACH).ceil() as usize,
    );

    // The distance from the nearest piece, only near each of them. A piece with ink on both sides is where two strokes
    // of a letter overlap, not an edge.
    let mut far = vec![REACH; width * height];
    for &(a, b) in &pieces {
        let (middle, long) = (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), (b.0 - a.0).hypot(b.1 - a.1).max(1e-6));
        let aside = ((b.1 - a.1) / long * 0.3, (a.0 - b.0) / long * 0.3);
        let ink = |s: f32| winding(&pieces, (middle.0 + aside.0 * s, middle.1 + aside.1 * s)) != 0;
        if ink(1.0) && ink(-1.0) {
            continue;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let span = |lo: f32, hi: f32, end: usize| {
            ((lo - REACH).floor().max(0.0) as usize)..((hi + REACH).ceil().max(0.0) as usize).min(end)
        };
        for y in span(a.1.min(b.1), a.1.max(b.1), height) {
            for x in span(a.0.min(b.0), a.0.max(b.0), width) {
                let here = &mut far[y * width + x];
                *here = here.min(from_piece((x as f32 + 0.5, y as f32 + 0.5), a, b));
            }
        }
    }
    let mut data = Vec::with_capacity(width * height * 2);
    for y in 0..height {
        let row = y as f32 + 0.5;
        let mut turns: Vec<(f32, i32)> = pieces.iter().filter_map(|&(a, b)| crossing(a, b, row)).collect();
        turns.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut next, mut inside) = (0, 0);
        for x in 0..width {
            while let Some((_, turn)) = turns.get(next).filter(|(at, _)| *at <= x as f32 + 0.5) {
                inside += turn;
                next += 1;
            }
            let distance = far[y * width + x] / width as f32;
            data.extend_from_slice(&half(if inside == 0 { -distance } else { distance }).to_le_bytes());
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    Some(Field { width: width as u32, height: height as u32, data, units: width as f32 / pixels * scale })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: &[u8] = crate::theme::GABARITO_BLACK;

    fn at(field: &Field, x: u32, y: u32) -> f32 {
        let ix = (y * field.width + x) as usize * 2;
        let bits = u16::from_le_bytes([field.data[ix], field.data[ix + 1]]);
        let exponent = i32::from((bits >> 10) & 0x1f);
        let value = if exponent == 0 {
            0.0
        } else {
            (1.0 + f32::from(bits & 0x3ff) / 1024.0) * 2.0_f32.powi(exponent - 15)
        };
        if bits & 0x8000 == 0 { value } else { -value }
    }

    #[test]
    fn a_letter_is_ink_in_its_strokes_and_air_round_them() {
        let field =
            field("I", FONT).unwrap_or_else(|| Field { width: 0, height: 0, data: vec![], units: 0.0 });
        assert!(field.width > 0 && field.data.len() == (field.width * field.height * 2) as usize);
        assert!(at(&field, field.width / 2, field.height / 2) > 0.0, "the stem");
        assert!(at(&field, 2, 2) < 0.0, "the corner");
        // The distance is that from the edge: the ink starts `REACH` pixels in.
        let edge = at(&field, field.width / 2, 0) * field.width as f32;
        assert!((edge + REACH - 0.5).abs() < 1.0, "{edge}");
    }

    #[test]
    fn a_ring_has_a_hole() {
        let Some(field) = field("O", FONT) else { unreachable!("the face writes an O") };
        assert!(at(&field, field.width / 2, field.height / 2) < 0.0);
    }

    #[test]
    fn long_titles_break_into_balanced_lines_and_stay_in_their_room() {
        for title in
            ["Mina", "Around the World", "Everything In Its Right Place", "La canzone dell'amore perduto"]
        {
            let Some(field) = field(title, FONT) else { unreachable!("{title} can be written") };
            let tall = field.units * field.height as f32 / field.width as f32;
            assert!(field.units <= ROOM.0 + 0.6 && tall <= ROOM.1 + 0.8, "{title}: {} x {tall}", field.units);
        }
        assert_eq!(breaks(&[1.0, 1.0, 2.0], 0.2, 2), [2, 3]);
        assert_eq!(breaks(&[3.0, 1.0, 1.0, 1.0], 0.2, 3)[0], 1, "the long word has a line of its own");
    }

    #[test]
    fn what_the_face_cannot_write_is_left_to_the_page() {
        assert_eq!(field("ビッケブランカ", FONT), None);
        assert_eq!(field("", FONT), None);
        assert_eq!(field(&"parola ".repeat(20), FONT), None);
    }

    #[test]
    fn only_the_name_stands_on_the_table() {
        assert_eq!(name("Get Lucky (feat. Pharrell Williams)"), "Get Lucky");
        assert_eq!(name("Blackbird - Remastered 2009"), "Blackbird");
        assert_eq!(name("(I Can't Get No) Satisfaction"), "(I Can't Get No) Satisfaction");
        assert_eq!(name("Song [Live]"), "Song");
    }

    #[test]
    fn halves_keep_small_distances() {
        for value in [0.02_f32, -0.0004, 0.5, 0.0] {
            let bits = half(value);
            let exponent = i32::from((bits >> 10) & 0x1f);
            let back = if exponent == 0 {
                0.0
            } else {
                (1.0 + f32::from(bits & 0x3ff) / 1024.0) * 2.0_f32.powi(exponent - 15)
            };
            assert!((back - value.abs()).abs() <= value.abs() / 500.0 + 1e-7, "{value}: {back}");
        }
    }
}
