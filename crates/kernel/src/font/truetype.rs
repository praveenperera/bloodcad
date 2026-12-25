//! Glyphs of points on and off the curve, as TrueType stores them

use super::data::{Data, Span};
use super::outline::{Contour, MOST_GLYPH_POINTS, Stroke};
use super::{FontError, GlyphId, Glyphs};
use crate::affine::Affine2;
use crate::vector::{V2, v2};

/// Most glyphs that one glyph may be made of
const MOST_GLYPH_PARTS: usize = 256;
/// How deep glyphs may be made of glyphs
const DEEPEST_GLYPH: usize = 8;

/// How the font writes where each glyph begins
#[derive(Clone, Copy, Debug)]
pub(super) enum PlaceSize {
    /// 16 bits, which count steps of two bytes
    Short,
    /// 32 bits
    Long,
}

impl PlaceSize {
    pub(super) fn bytes(self) -> u64 {
        match self {
            Self::Short => 2,
            Self::Long => 4,
        }
    }
}

/// The tables that hold TrueType outlines
#[derive(Clone, Debug)]
pub(super) struct TrueType {
    pub(super) places: Span,
    pub(super) size: PlaceSize,
    pub(super) glyphs: Span,
}

/// A point of an outline. Points off the curve pull it towards them
#[derive(Clone, Copy)]
struct GlyphPoint {
    at: V2,
    is_on: bool,
    /// Whether the contour ends here
    is_last: bool,
}

/// The points of a glyph and of every glyph it is made of
struct Collector<'a> {
    font: &'a TrueType,
    file: Data<'a>,
    count: Glyphs,
    parts: usize,
    points: Vec<GlyphPoint>,
}

impl TrueType {
    /// The outline of one of `count` glyphs
    pub(super) fn contours(
        &self,
        file: Data,
        count: Glyphs,
        glyph: GlyphId,
    ) -> Result<Vec<Contour>, FontError> {
        let mut c = Collector {
            font: self,
            file,
            count,
            parts: 0,
            points: Vec::new(),
        };
        c.add(glyph.number(), 0)?;
        contours_of(&c.points)
    }

    /// The description of a glyph, which may be empty
    fn data<'a>(&self, file: Data<'a>, glyph: GlyphId) -> Result<Data<'a>, FontError> {
        let t = self.places.of(file);
        let glyph = glyph.number();
        let (from, to) = match self.size {
            PlaceSize::Long => (t.u32(4 * glyph)?, t.u32(4 * glyph + 4)?),
            PlaceSize::Short => (2 * t.u16(2 * glyph)?, 2 * t.u16(2 * glyph + 2)?),
        };
        let length = to.checked_sub(from).ok_or(FontError::Broken)?;
        Ok(self.glyphs.part(from, length)?.of(file))
    }
}

impl Collector<'_> {
    fn add(&mut self, glyph: u64, depth: usize) -> Result<(), FontError> {
        if depth > DEEPEST_GLYPH {
            return Err(FontError::TooDeep);
        }
        self.parts += 1;
        if self.parts > MOST_GLYPH_PARTS {
            return Err(FontError::TooComplex);
        }
        let t = self.font.data(self.file, self.count.glyph(glyph)?)?;
        if t.len() == 0 {
            return Ok(());
        }
        // a count below zero says that the glyph is made of others
        if let Ok(count) = u64::try_from(t.i16(0)?) {
            return self.add_simple(t, count);
        }
        let first = self.points.len();
        let mut at = 10;
        loop {
            let flags = PartFlags(t.u16(at)?);
            let part = t.u16(at + 2)?;
            let start = self.points.len();
            self.add(part, depth + 1)?;
            at = self.place_part(t, at + 4, flags, first, start)?;
            if !flags.has(PartFlags::MORE) {
                return Ok(());
            }
        }
    }

    /// Moves and stretches the points from `start` on as the record at `at` says, and returns
    /// where the record ends
    ///
    /// `first` is the first point of the whole glyph
    fn place_part(
        &mut self,
        t: Data,
        at: u64,
        flags: PartFlags,
        first: usize,
        start: usize,
    ) -> Result<u64, FontError> {
        let is_wide = flags.has(PartFlags::WIDE_NUMBERS);
        let numbers = at;
        let at = at + if is_wide { 4 } else { 2 };
        // 14 bits stand after the point
        let factor = |i: u64| t.i16(at + 2 * i).map(|n| f64::from(n) / 16384.0);
        let (x, y, size) = if flags.has(PartFlags::ONE_FACTOR) {
            let s = factor(0)?;
            (v2(s, 0.0), v2(0.0, s), 2)
        } else if flags.has(PartFlags::TWO_FACTORS) {
            (v2(factor(0)?, 0.0), v2(0.0, factor(1)?), 4)
        } else if flags.has(PartFlags::FOUR_FACTORS) {
            (v2(factor(0)?, factor(1)?), v2(factor(2)?, factor(3)?), 8)
        } else {
            (v2(1.0, 0.0), v2(0.0, 1.0), 0)
        };
        let place = Affine2 {
            x,
            y,
            origin: v2(0.0, 0.0),
        };
        for p in &mut self.points[start..] {
            p.at = place.vector(p.at);
        }
        let by = if flags.has(PartFlags::MOVED) {
            let asked = if is_wide {
                v2(t.i16(numbers)?.into(), t.i16(numbers + 2)?.into())
            } else {
                v2(t.i8(numbers)?.into(), t.i8(numbers + 1)?.into())
            };
            if flags.moves_before_it_stretches() {
                place.vector(asked)
            } else {
                asked
            }
        } else {
            // two numbers of points that have to meet, one already placed and one of this part
            let (a, b) = if is_wide {
                (t.u16(numbers)?, t.u16(numbers + 2)?)
            } else {
                (t.u8(numbers)?, t.u8(numbers + 1)?)
            };
            let (placed, new) = self.points[first..].split_at(start - first);
            let nth = |points: &[GlyphPoint], i: u64| {
                let i = usize::try_from(i).ok()?;
                points.get(i).map(|p| p.at)
            };
            let (Some(a), Some(b)) = (nth(placed, a), nth(new, b)) else {
                return Err(FontError::Broken);
            };
            a - b
        };
        for p in &mut self.points[start..] {
            p.at = p.at + by;
        }
        Ok(at + size)
    }

    fn add_simple(&mut self, t: Data, contours: u64) -> Result<(), FontError> {
        let mut ends = Vec::new();
        for i in 0..contours {
            let end = t.u16(10 + 2 * i)?;
            if ends.last().is_some_and(|&last| end <= last) {
                return Err(FontError::Broken);
            }
            ends.push(end);
        }
        let Some(last) = ends.last() else {
            return Ok(());
        };
        let count = usize::try_from(last + 1).map_err(|_| FontError::TooComplex)?;
        if self.points.len() + count > MOST_GLYPH_POINTS {
            return Err(FontError::TooComplex);
        }
        // instructions for low resolution screens come first
        let mut at = 12 + 2 * contours + t.u16(10 + 2 * contours)?;
        let mut flags = Vec::with_capacity(count);
        while flags.len() < count {
            let flag = PointFlags(t.u8(at)?);
            at += 1;
            flags.push(flag);
            if flag.has(PointFlags::REPEATED) {
                flags.extend((0..t.u8(at)?).map(|_| flag));
                at += 1;
            }
        }
        if flags.len() != count {
            return Err(FontError::Broken);
        }
        let xs = coordinates(t, &mut at, &flags, PointFlags::SHORT_X, PointFlags::SAME_X)?;
        let ys = coordinates(t, &mut at, &flags, PointFlags::SHORT_Y, PointFlags::SAME_Y)?;
        let mut ends = ends.into_iter().peekable();
        for (i, ((flag, x), y)) in (0..).zip(flags.into_iter().zip(xs).zip(ys)) {
            self.points.push(GlyphPoint {
                at: v2(x.into(), y.into()),
                is_on: flag.has(PointFlags::ON),
                is_last: ends.next_if_eq(&i).is_some(),
            });
        }
        Ok(())
    }
}

/// What the record of a part says about it
#[derive(Clone, Copy)]
struct PartFlags(u64);

impl PartFlags {
    /// The two numbers that place the part have 16 bits instead of 8
    const WIDE_NUMBERS: u64 = 1;
    /// The two numbers are a move, and not two points that have to meet
    const MOVED: u64 = 2;
    const ONE_FACTOR: u64 = 0x08;
    /// Another part follows
    const MORE: u64 = 0x20;
    const TWO_FACTORS: u64 = 0x40;
    const FOUR_FACTORS: u64 = 0x80;

    fn has(self, bit: u64) -> bool {
        self.0 & bit != 0
    }

    /// Some fonts give the move before the part is stretched and turned
    fn moves_before_it_stretches(self) -> bool {
        self.0 & 0x1800 == 0x0800
    }
}

/// How a point is stored
#[derive(Clone, Copy)]
struct PointFlags(u64);

impl PointFlags {
    const ON: u64 = 1;
    const SHORT_X: u64 = 0x02;
    const SHORT_Y: u64 = 0x04;
    /// The next byte says how many more points have these flags
    const REPEATED: u64 = 0x08;
    /// A short step goes up, and a missing one is zero
    const SAME_X: u64 = 0x10;
    const SAME_Y: u64 = 0x20;

    fn has(self, bit: u64) -> bool {
        self.0 & bit != 0
    }
}

/// Reads one coordinate per point, each stored as the step from the point before
fn coordinates(
    t: Data,
    at: &mut u64,
    flags: &[PointFlags],
    short: u64,
    same: u64,
) -> Result<Vec<i32>, FontError> {
    // at most `MOST_GLYPH_POINTS` steps of 16 bits stay within 32
    let mut now: i32 = 0;
    let mut all = Vec::with_capacity(flags.len());
    for flag in flags {
        if flag.has(short) {
            let step = t.u8(*at)? as i32;
            now += if flag.has(same) { step } else { -step };
            *at += 1;
        } else if !flag.has(same) {
            now += i32::from(t.i16(*at)?);
            *at += 2;
        }
        all.push(now);
    }
    Ok(all)
}

/// Joins points into curves. Between two points off the curve lies one on it, halfway
fn contours_of(points: &[GlyphPoint]) -> Result<Vec<Contour>, FontError> {
    let mut all = Vec::new();
    for run in points.split_inclusive(|p| p.is_last) {
        let (first, last) = (run[0], run[run.len() - 1]);
        if !last.is_last {
            return Err(FontError::Broken);
        }
        let start = if first.is_on {
            first.at
        } else if last.is_on {
            last.at
        } else {
            (first.at + last.at) * 0.5
        };
        let mut strokes = Vec::new();
        for (i, p) in run.iter().enumerate() {
            if !p.is_on {
                let next = run[(i + 1) % run.len()];
                let to = if next.is_on {
                    next.at
                } else {
                    (p.at + next.at) * 0.5
                };
                strokes.push(Stroke::Quadratic { pull: p.at, to });
            } else if i > 0 && run[i - 1].is_on {
                strokes.push(Stroke::Line { to: p.at });
            }
        }
        all.push(Contour { start, strokes });
    }
    Ok(all)
}
