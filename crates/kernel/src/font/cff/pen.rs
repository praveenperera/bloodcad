//! Runs the program that draws one glyph

use super::super::FontError;
use super::super::data::Data;
use super::super::outline::{Contour, MOST_GLYPH_POINTS, Stroke};
use super::dict::small;
use super::{Index, MOST_VALUES, offset};
use crate::vector::{V2, v2};

/// Most steps of the program that draws one glyph
const MOST_STEPS: usize = 200_000;
/// How deep subroutines may call each other
const DEEPEST_ROUTINE: usize = 10;

/// The subroutines that a glyph can use
#[derive(Clone, Copy)]
pub(super) struct Routines<'a> {
    pub(super) file: Data<'a>,
    /// Those of all glyphs
    pub(super) shared: &'a Index,
    /// Those of its part of the font
    pub(super) own: Option<&'a Index>,
}

impl<'a> Routines<'a> {
    /// Numbers below zero reach subroutines too, by an amount that depends on how many there are
    fn find(self, list: &Index, number: f64) -> Result<Data<'a>, FontError> {
        let bias = match list.count {
            ..1240 => 107.0,
            1240..33900 => 1131.0,
            _ => 32768.0,
        };
        let routine = list.item(self.file, offset(number + bias)?)?;
        Ok(routine.of(self.file))
    }
}

/// How the numbers of an operator become lines and curves
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pattern {
    /// `rlineto`
    Lines,
    /// `hlineto` and `vlineto`, which turn at every line
    SquareLines(Way),
    /// `rrcurveto`
    Curves,
    /// `rcurveline`
    CurvesAndLine,
    /// `rlinecurve`
    LinesAndCurve,
    /// `hhcurveto` and `vvcurveto`, whose curves start and end the same way
    EvenCurves(Way),
    /// `hvcurveto` and `vhcurveto`, whose starts and ends turn
    TurningCurves(Way),
}

/// The direction that the first stroke starts in
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Across,
    Up,
}

impl Way {
    fn turned(self) -> Self {
        match self {
            Self::Across => Self::Up,
            Self::Up => Self::Across,
        }
    }

    /// So far this way, and so far across it
    fn go(self, along: f64, side: f64) -> V2 {
        match self {
            Self::Across => v2(along, side),
            Self::Up => v2(side, along),
        }
    }
}

/// Whether the program goes on after a step
#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    GoesOn,
    /// The whole glyph is finished, not only the subroutine
    Ends,
}

/// The place of the pen and the numbers that wait for it
pub(super) struct Pen<'a> {
    routines: Routines<'a>,
    stack: Vec<f64>,
    at: V2,
    contours: Vec<Contour>,
    stems: u64,
    /// Whether the first operator has come, which may have the width of the glyph before its values
    has_begun: bool,
    steps: usize,
    points: usize,
}

impl<'a> Pen<'a> {
    pub(super) fn draw(routines: Routines<'a>, program: Data) -> Result<Vec<Contour>, FontError> {
        let mut pen = Self {
            routines,
            stack: Vec::new(),
            at: v2(0.0, 0.0),
            contours: Vec::new(),
            stems: 0,
            has_begun: false,
            steps: 0,
            points: 0,
        };
        match pen.run(program, 0)? {
            After::Ends => Ok(pen.contours),
            After::GoesOn => Err(FontError::Broken),
        }
    }

    fn run(&mut self, code: Data, depth: usize) -> Result<After, FontError> {
        if depth > DEEPEST_ROUTINE {
            return Err(FontError::TooDeep);
        }
        let mut at = 0;
        while at < code.len() {
            self.steps += 1;
            if self.steps > MOST_STEPS {
                return Err(FontError::TooComplex);
            }
            let b = code.u8(at)?;
            at += 1;
            match b {
                1 | 3 | 18 | 23 => self.stem_hints(),
                19 | 20 => {
                    self.stem_hints();
                    // one bit per hint says whether it counts
                    at += self.stems.div_ceil(8);
                }
                4 => {
                    let [y] = self.go()?;
                    self.jump(v2(0.0, y));
                }
                21 => {
                    let [x, y] = self.go()?;
                    self.jump(v2(x, y));
                }
                22 => {
                    let [x] = self.go()?;
                    self.jump(v2(x, 0.0));
                }
                5 => self.strokes(Pattern::Lines)?,
                6 => self.strokes(Pattern::SquareLines(Way::Across))?,
                7 => self.strokes(Pattern::SquareLines(Way::Up))?,
                8 => self.strokes(Pattern::Curves)?,
                24 => self.strokes(Pattern::CurvesAndLine)?,
                25 => self.strokes(Pattern::LinesAndCurve)?,
                26 => self.strokes(Pattern::EvenCurves(Way::Up))?,
                27 => self.strokes(Pattern::EvenCurves(Way::Across))?,
                30 => self.strokes(Pattern::TurningCurves(Way::Up))?,
                31 => self.strokes(Pattern::TurningCurves(Way::Across))?,
                10 | 29 => {
                    let list = if b == 29 {
                        self.routines.shared
                    } else {
                        self.routines.own.ok_or(FontError::Broken)?
                    };
                    let number = self.stack.pop().ok_or(FontError::Broken)?;
                    let routine = self.routines.find(list, number)?;
                    if self.run(routine, depth + 1)? == After::Ends {
                        return Ok(After::Ends);
                    }
                }
                11 => return Ok(After::GoesOn),
                14 => {
                    self.skip_width(matches!(self.stack.len(), 1 | 5));
                    return match self.stack.len() {
                        0 => Ok(After::Ends),
                        // four values build an accented letter from two character codes
                        4 => Err(FontError::Unsupported),
                        _ => Err(FontError::Broken),
                    };
                }
                12 => {
                    self.flex(code.u8(at)?)?;
                    at += 1;
                }
                28 => {
                    self.stack.push(code.i16(at)?.into());
                    at += 2;
                }
                255 => {
                    self.stack.push(f64::from(code.i32(at)?) / 65536.0);
                    at += 4;
                }
                32.. => self.stack.push(small(code, &mut at, b)?),
                _ => return Err(FontError::Broken),
            }
            if self.stack.len() > MOST_VALUES {
                return Err(FontError::Broken);
            }
        }
        Ok(After::GoesOn)
    }

    /// Forgets the width of the glyph, which may stand before the values of the first operator
    fn skip_width(&mut self, has_extra: bool) {
        if !self.has_begun && has_extra {
            self.stack.remove(0);
        }
        self.has_begun = true;
    }

    fn stem_hints(&mut self) {
        self.skip_width(self.stack.len() % 2 == 1);
        self.stems += self.stack.len() as u64 / 2;
        self.stack.clear();
    }

    /// Takes the numbers of an operator that begins a contour
    fn go<const N: usize>(&mut self) -> Result<[f64; N], FontError> {
        self.skip_width(self.stack.len() > N);
        let numbers = <[f64; N]>::try_from(self.stack.as_slice());
        self.stack.clear();
        numbers.map_err(|_| FontError::Broken)
    }

    fn jump(&mut self, by: V2) {
        self.at = self.at + by;
        self.contours.push(Contour {
            start: self.at,
            strokes: Vec::new(),
        });
    }

    fn add(&mut self, stroke: Stroke) -> Result<(), FontError> {
        let contour = self.contours.last_mut().ok_or(FontError::Broken)?;
        self.points += 1;
        if self.points > MOST_GLYPH_POINTS {
            return Err(FontError::TooComplex);
        }
        contour.strokes.push(stroke);
        self.at = stroke.end();
        Ok(())
    }

    fn line(&mut self, by: V2) -> Result<(), FontError> {
        self.add(Stroke::Line { to: self.at + by })
    }

    /// Each step begins where the one before ended
    fn curve(&mut self, a: V2, b: V2, c: V2) -> Result<(), FontError> {
        let first = self.at + a;
        let second = first + b;
        self.add(Stroke::Cubic {
            first,
            second,
            to: second + c,
        })
    }

    /// Two curves with a shallow bend between them, or another operator of two bytes
    fn flex(&mut self, kind: u64) -> Result<(), FontError> {
        let s = std::mem::take(&mut self.stack);
        let [first, second] = match (kind, s.as_slice()) {
            // an old hint without effect
            (0, _) => return Ok(()),
            (34, &[ax, bx, by, cx, dx, ex, fx]) => [
                [v2(ax, 0.0), v2(bx, by), v2(cx, 0.0)],
                [v2(dx, 0.0), v2(ex, -by), v2(fx, 0.0)],
            ],
            // the last number says how flat it may get on a screen
            (35, &[ax, ay, bx, by, cx, cy, dx, dy, ex, ey, fx, fy, _]) => [
                [v2(ax, ay), v2(bx, by), v2(cx, cy)],
                [v2(dx, dy), v2(ex, ey), v2(fx, fy)],
            ],
            (36, &[ax, ay, bx, by, cx, dx, ex, ey, fx]) => [
                [v2(ax, ay), v2(bx, by), v2(cx, 0.0)],
                [v2(dx, 0.0), v2(ex, ey), v2(fx, -(ay + by + ey))],
            ],
            (37, &[ax, ay, bx, by, cx, cy, dx, dy, ex, ey, last]) => {
                let sum = v2(ax + bx + cx + dx + ex, ay + by + cy + dy + ey);
                // the last value goes along the longer direction, and the other returns to the
                // start
                let end = if sum.x.abs() > sum.y.abs() {
                    v2(last, -sum.y)
                } else {
                    v2(-sum.x, last)
                };
                [
                    [v2(ax, ay), v2(bx, by), v2(cx, cy)],
                    [v2(dx, dy), v2(ex, ey), end],
                ]
            }
            (34..=37, _) => return Err(FontError::Broken),
            // arithmetic, which font tools do not write
            _ => return Err(FontError::Unsupported),
        };
        for [a, b, c] in [first, second] {
            self.curve(a, b, c)?;
        }
        Ok(())
    }

    /// Lines and curves. Values come in groups, and shorter forms leave out steps of zero
    fn strokes(&mut self, pattern: Pattern) -> Result<(), FontError> {
        let s = std::mem::take(&mut self.stack);
        let n = s.len();
        let fits = match pattern {
            Pattern::Lines => n >= 2 && n.is_multiple_of(2),
            Pattern::SquareLines(_) => n >= 1,
            Pattern::Curves => n >= 6 && n.is_multiple_of(6),
            Pattern::CurvesAndLine => n >= 8 && n % 6 == 2,
            Pattern::LinesAndCurve => n >= 8 && n.is_multiple_of(2),
            Pattern::EvenCurves(_) | Pattern::TurningCurves(_) => n >= 4 && n % 4 <= 1,
        };
        if !fits {
            return Err(FontError::Broken);
        }
        match pattern {
            Pattern::Lines => self.lines(&s),
            Pattern::Curves => self.curves(&s),
            Pattern::CurvesAndLine => {
                let (curves, line) = s.split_at(n - 2);
                self.curves(curves)?;
                self.lines(line)
            }
            Pattern::LinesAndCurve => {
                let (lines, curve) = s.split_at(n - 6);
                self.lines(lines)?;
                self.curves(curve)
            }
            Pattern::SquareLines(first) => {
                let mut way = first;
                for x in s {
                    self.line(way.go(x, 0.0))?;
                    way = way.turned();
                }
                Ok(())
            }
            Pattern::EvenCurves(way) => {
                // a lone first value bends the start of the first curve
                let (lone, groups) = s.split_at(n % 4);
                let mut side = lone.first().copied().unwrap_or(0.0);
                let (groups, _) = groups.as_chunks();
                for &[along, x, y, end] in groups {
                    self.curve(way.go(along, side), v2(x, y), way.go(end, 0.0))?;
                    side = 0.0;
                }
                Ok(())
            }
            Pattern::TurningCurves(first) => {
                // a lone last value bends the end of the last curve
                let (groups, lone) = s.as_chunks();
                let mut way = first;
                for (i, &[along, x, y, end]) in groups.iter().enumerate() {
                    let is_last = i + 1 == groups.len();
                    let side = lone.first().filter(|_| is_last).copied().unwrap_or(0.0);
                    let next = way.turned();
                    self.curve(way.go(along, 0.0), v2(x, y), next.go(end, side))?;
                    way = next;
                }
                Ok(())
            }
        }
    }

    fn lines(&mut self, numbers: &[f64]) -> Result<(), FontError> {
        for &[x, y] in numbers.as_chunks().0 {
            self.line(v2(x, y))?;
        }
        Ok(())
    }

    fn curves(&mut self, numbers: &[f64]) -> Result<(), FontError> {
        for &[ax, ay, bx, by, cx, cy] in numbers.as_chunks().0 {
            self.curve(v2(ax, ay), v2(bx, by), v2(cx, cy))?;
        }
        Ok(())
    }
}
