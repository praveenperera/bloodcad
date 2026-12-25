//! Everything that many lines go around, however often they lie on each other or touch

use std::collections::HashMap;

use super::Drawing;
use super::gather::gather_profiles;
use super::mix::{Contact, Mix, Outlined, Strand, Winding, mix_strands, outlined};
use crate::budget::check_budget;
use crate::curve::Curve;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, Nothing, SelfCrossing, Touching, Unclear},
};
use crate::path::Loop;
use crate::trig::{cos, sin};
use crate::vector::{V2, v2};

/// Half the width of the spots that join a shadow where it only touches itself, in mm
const SPOT: f64 = 2e-3;

/// How often spots may be added. A spot can touch the next edge in turn
const SPOT_ROUNDS: usize = 16;

/// Grids for the corners of edges that lie almost on each other, in mm. Corners of both then fall on
/// one point, or stay far enough apart to tell the edges from each other
const GRIDS: [f64; 7] = [0.0, 1.03e-4, 1.57e-4, 3.1e-4, 6.7e-4, 1.1e-3, 1.9e-3];

/// A line with material on its left
#[derive(Clone, Copy)]
pub(crate) struct SeenLine {
    pub(crate) from: V2,
    pub(crate) to: V2,
}

/// A line that goes around material this many times
#[derive(Clone, Copy)]
struct Counted {
    line: SeenLine,
    times: i32,
}

impl Drawing {
    /// Everything the lines go around, with a spot where two parts only touch
    pub(crate) fn around_lines(lines: &[SeenLine]) -> Result<Self, ShapeError> {
        let mut first = None;
        for grid in GRIDS {
            check_budget()?;
            match around_on_grid(lines, grid) {
                Err(e) if matches!(e.kind, Unclear | Touching | Degenerate | SelfCrossing) => {
                    first.get_or_insert(e);
                }
                decided => return decided,
            }
        }
        Err(first.unwrap_or(Nothing.into()))
    }
}

fn around_on_grid(lines: &[SeenLine], grid: f64) -> Result<Drawing, ShapeError> {
    let lines = combined(lines.iter().map(|l| l.on_grid(grid)));
    let strands = lines.into_iter().map(Counted::strand).collect();
    Drawing::checked(gather_profiles(with_spots(strands)?)?)
}

fn with_spots(mut strands: Vec<Strand>) -> Result<Vec<Loop>, ShapeError> {
    for _ in 0..SPOT_ROUNDS {
        let touching = match outlined(&strands, Mix::Join)? {
            Outlined::Loops(loops) => return Ok(loops),
            Outlined::Touching(points) => points,
        };
        // the sides lean, so that they run along no edge of an upright part
        let arm = v2(SPOT * cos(0.3), SPOT * sin(0.3));
        for p in touching {
            let corners = [p + arm, p + arm.left(), p - arm, p - arm.left()];
            strands.extend((0..4).map(|i| {
                let side = Curve::Line {
                    from: corners[i],
                    to: corners[(i + 1) % 4],
                };
                Strand::new(side, Winding::FIRST)
            }));
        }
    }
    mix_strands(&strands, Mix::Join, Contact::Refuse)
}

/// The lines without repeats, as parts that stand above each other cast the same edges
fn combined(lines: impl Iterator<Item = SeenLine>) -> Vec<Counted> {
    let mut out: Vec<Counted> = Vec::new();
    let mut known: HashMap<[i64; 4], usize> = HashMap::new();
    for line in lines {
        // equal up to the rounding of the view
        let key =
            [line.from.x, line.from.y, line.to.x, line.to.y].map(|x| (x * 1e9).round() as i64);
        let [a, b, c, d] = key;
        if let Some(&i) = known.get(&key) {
            out[i].times += 1;
        } else if let Some(&i) = known.get(&[c, d, a, b]) {
            out[i].times -= 1;
        } else {
            known.insert(key, out.len());
            out.push(Counted { line, times: 1 });
        }
    }
    out.retain(|l| l.times != 0);
    out
}

impl Counted {
    fn strand(self) -> Strand {
        let SeenLine { from, to } = self.line;
        let step = Winding {
            first: self.times,
            second: 0,
        };
        Strand::new(Curve::Line { from, to }, step)
    }
}

impl SeenLine {
    /// The same line between the nearest points of a grid. A grid of 0 changes nothing
    fn on_grid(self, grid: f64) -> Self {
        if grid == 0.0 {
            return self;
        }
        let near = |x: f64| (x / grid).round() * grid;
        Self {
            from: v2(near(self.from.x), near(self.from.y)),
            to: v2(near(self.to.x), near(self.to.y)),
        }
    }
}
