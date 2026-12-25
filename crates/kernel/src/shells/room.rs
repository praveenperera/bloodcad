//! What a layer leaves beside it, sampled on a grid

use crate::error::ShapeError;
use crate::field::grid::Grid;
use crate::field::{BallPlace, Exact, Field, Nearest};
use crate::shells::level::{Look, Search, Seen};
use crate::shells::reach::{ReachSide, WallReach};
use crate::threads::fill_rows;

/// How far a hollow sticks out through an open face, in cells
const OUT_OF_OPENING: f64 = 1.5;
/// How far a wall on the outside reaches into the solid that is cut out of it, in cells
const INTO_SOLID: f64 = 3.0;
/// How far a wall on the outside stops short of the plane of an open face, in cells. In the plane
/// itself the two surfaces would lie on each other, and the grid is off by less
const SHORT_END: f64 = 0.05;
/// How far beyond a layer the grid has right distances, in cells
const PAST_LAYER: f64 = 2.0;
/// How far a part of a hollow may be from the center of a ball of one cell that fits, in cells. A
/// corner of a box needs the square root of 3, and the center can lie between the samples
const ROOMY: f64 = 2.6;
/// The radius of that ball
const BALL: f64 = 0.9;
/// How many cells away it is looked for in each direction
const BALLS_NEAR: usize = 3;

/// What is wanted of a layer on the outside
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Below {
    /// The solid below it goes away later, so it ends in line with the open faces
    Leaves,
    /// The solid below it stays a part of it
    Stays,
}

/// The distance to a solid at every place of a grid, below zero in it. Farther than
/// [`WallReach::far_off`] only the side is right
pub(super) struct OldSolid<'a> {
    pub(super) grid: Grid,
    pub(super) values: &'a [f32],
}

impl WallReach {
    /// How far from the old surface the rules below look on a grid with cells of this size
    pub(super) fn far_off(&self, cell: f64) -> f64 {
        self.depth.max(INTO_SOLID * cell) + (PAST_LAYER + 1.0) * cell
    }

    /// Below zero in the space beyond the layer: the hollow for a wall in the material, or else the
    /// air outside
    pub(super) fn beyond(&self, old: &OldSolid<'_>, below: Below) -> Result<Field, ShapeError> {
        let grid = old.grid;
        let slack = PAST_LAYER * grid.cell;
        let short = match below {
            Below::Leaves => SHORT_END * grid.cell,
            Below::Stays => 0.0,
        };
        let look = |seen| Look { slack, short, seen };
        let side = self.side.sign();
        let mut values = vec![0.0; grid.samples()];
        let row = grid.count[0];
        fill_rows(&mut values, row, |r, out| {
            let mut search = Search::default();
            let signed = &old.values[r * row..];
            for ((value, &signed), p) in out.iter_mut().zip(signed).zip(grid.row(r)) {
                let signed = f64::from(signed);
                let is_over = signed * side > 0.0;
                let beyond = if self.is_whole {
                    if is_over {
                        (self.depth - signed.abs()).max(-slack)
                    } else {
                        self.depth + signed.abs()
                    }
                } else if signed > self.depth + slack {
                    match self.side {
                        ReachSide::Inside => signed,
                        ReachSide::Outside => -slack,
                    }
                } else if is_over {
                    self.level(p, look(Seen::Own), &mut search)
                } else if self.side == ReachSide::Outside {
                    self.level(p, look(Seen::Both), &mut search).max(0.0) - signed
                } else {
                    // the hollow sticks out through the open faces, but not as far as to a kept one
                    // across a slit
                    let gap = self.gap(p, 2.0 * signed + slack, &mut search);
                    let past = (signed - OUT_OF_OPENING * grid.cell).max(2.0 * signed - gap);
                    if past >= slack || gap <= signed * (1.0 + 1e-6) {
                        slack
                    } else {
                        past.max(self.level(p, look(Seen::Through), &mut search))
                    }
                };
                *value = beyond as f32;
            }
        })?;
        Ok(Field::new(grid, values, Exact::NEITHER))
    }

    /// Turns the air around a layer on the outside into the layer and the solid below it
    ///
    /// If the solid goes away later, the layer only reaches a little into it, so that it can end at
    /// the open faces
    pub(super) fn turn_into_layer(
        &self,
        air: &mut Field,
        old: &OldSolid<'_>,
        below: Below,
    ) -> Result<(), ShapeError> {
        let cell = old.grid.cell;
        let (slack, short) = (PAST_LAYER * cell, SHORT_END * cell);
        let look = |seen| Look { slack, short, seen };
        air.change_rows(|r, out| {
            let mut search = Search::default();
            let row = out.len();
            let signed = &old.values[r * row..];
            for ((value, &signed), p) in out.iter_mut().zip(signed).zip(old.grid.row(r)) {
                let deep = -f64::from(signed);
                if deep <= 0.0 || below == Below::Stays {
                    *value = -*value;
                    continue;
                }
                if deep > (INTO_SOLID + PAST_LAYER) * cell {
                    *value = slack as f32;
                    continue;
                }
                // the layer over a face goes through the solid behind an open one that it runs into
                let over = -self.level(p, look(Seen::Through), &mut search);
                // below its own face it ends early, and never comes up through an open face there
                let gap = self.gap(p, (INTO_SOLID + PAST_LAYER) * cell, &mut search);
                let under = -self.level(p, look(Seen::Both), &mut search);
                let mut under = under.max(gap - INTO_SOLID * cell);
                if gap > deep * (1.0 + 1e-6) {
                    under = under.max(short - deep);
                }
                *value = over.min(under) as f32;
            }
        })
    }
}

/// Takes away the parts in which no ball with a radius of one cell fits
///
/// Where two walls meet at a small angle, the end of the space between them gets thinner than any
/// grid
pub(super) fn keep_roomy(f: &mut Field) -> Result<(), ShapeError> {
    let g = f.grid();
    let nearest = nearest_balls(g, |i| f64::from(-f.values()[i]) >= BALL * g.cell)?;
    let place = |i: usize| {
        let [x, y, _] = g.count;
        g.place([i % x, i / x % y, i / (x * y)])
    };
    f.change_rows(|r, out| {
        let row = out.len();
        let balls = &nearest[r * row..];
        for ((value, ball), p) in out.iter_mut().zip(balls).zip(g.row(r)) {
            let far = ball.get().map_or(4.0 * g.cell, |i| p.distance_to(place(i)));
            *value = value.max((far - ROOMY * g.cell) as f32);
        }
    })
}

/// The nearest place where a ball fits for every place of a grid. Only those within a few cells
/// along each direction count, and none on the rim of the grid
fn nearest_balls(
    g: Grid,
    fits: impl Fn(usize) -> bool + Sync,
) -> Result<Vec<BallPlace>, ShapeError> {
    let [row, deep, high] = g.count;
    let mut found = vec![Nearest::NONE; g.samples()];
    fill_rows(&mut found, row, |r, out| {
        for (x, best) in out.iter_mut().enumerate() {
            let i = r * row + x;
            if g.is_within([x, r % deep, r / deep]) && fits(i) {
                *best = Nearest::seen(BallPlace::new(i), 0);
            }
        }
    })?;
    // squared distances add up from one part for each direction
    for (step, size) in g.steps().into_iter().zip([row, deep, high]) {
        let mut next = found.clone();
        fill_rows(&mut next, row, |r, out| {
            for (x, best) in out.iter_mut().enumerate() {
                let i = r * row + x;
                let place = i / step % size;
                for k in 1..=BALLS_NEAR {
                    if place >= k {
                        best.take_from(found[i - k * step], k);
                    }
                    if place + k < size {
                        best.take_from(found[i + k * step], k);
                    }
                }
            }
        })?;
        found = next;
    }
    Ok(found.into_iter().map(|n| n.ball).collect())
}
