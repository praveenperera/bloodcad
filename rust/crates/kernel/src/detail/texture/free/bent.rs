//! How a free surface bends below a texture, and how fine cells have to be for that

use super::{Area, FreeSkin};
use crate::detail::error::{DetailError, DetailErrorKind};
use crate::detail::stretch::LEAST_BEND;
use crate::freeform::mesh::looks;
use crate::freeform::net::{Look, Shares};
use crate::skin::Span;
use crate::tolerance::{JOIN, Tolerance};
use crate::vector::{V2, V3, v2};

/// How the surface bends at a place, by the way along its face in mm
#[derive(Clone, Copy, Debug)]
pub(super) struct Bent {
    /// How fast it leaves its plane along a row, at the worst of two heights
    along: f64,
    /// The same along a column
    up: f64,
    /// The same by its twist
    both: f64,
    /// How fast it turns along a row, and along a column
    along_turn: f64,
    up_turn: f64,
    /// The least share of a bend that is left at one of the heights
    left: f64,
    /// Lengths on the face by the way through the piece
    wide: f64,
    tall: f64,
}

/// Heights in front of a free surface, with the face of the part and both ends of a texture
#[derive(Clone, Copy, Debug)]
pub(super) struct Reach {
    pub(super) face: f64,
    pub(super) ends: [f64; 2],
}

impl Bent {
    pub(super) fn new(l: &Look, front: V3, reach: Reach) -> Self {
        let Reach { face, ends } = reach;
        let b = l.bends(front);
        // lengths on the face, which lies in front of the surface
        let length = |way: V3, bend: f64, turn: f64| {
            let long = way.dot(way) - 2.0 * face * bend + face * face * turn;
            long.max(JOIN * JOIN).sqrt()
        };
        let wide = length(l.along, b.along, b.along_turn);
        let tall = length(l.up, b.up, b.up_turn);
        let mut out = Self {
            along: 0.0,
            up: 0.0,
            both: 0.0,
            along_turn: b.along_turn.max(0.0).sqrt() / wide,
            up_turn: b.up_turn.max(0.0).sqrt() / tall,
            left: 1.0,
            wide,
            tall,
        };
        for h in ends {
            let along = (b.along - h * b.along_turn).abs() / (wide * wide);
            let up = (b.up - h * b.up_turn).abs() / (tall * tall);
            let both = (b.both - h * b.both_turn).abs() / (wide * tall);
            out.along = out.along.max(along);
            out.up = out.up.max(up);
            out.both = out.both.max(both);
            for bend in [b.least, b.most] {
                out.left = out.left.min((1.0 - h * bend) / (1.0 - face * bend));
            }
        }
        out
    }

    /// Whether the surface has a side here, and how it bends there
    fn at(l: &Look, reach: Reach) -> Option<Self> {
        l.front().map(|front| Self::new(l, front, reach))
    }

    /// Whether the surface folds into itself at one of the heights
    pub(super) fn folds(&self) -> bool {
        let stays_open = self.left > LEAST_BEND;
        !stays_open
    }

    /// How many times more cells a net needs each way where the surface bends like this below a
    /// cell of a size
    pub(super) fn finer(&self, cell: V2, t: Tolerance) -> V2 {
        // how far the cell sags from the surface, along both sides and by its twist
        let sag_x = self.along * cell.x * cell.x / 8.0;
        let sag_y = self.up * cell.y * cell.y / 8.0;
        let twist = self.both * cell.x * cell.y / 8.0;
        let gap = t.chord / 2.0;
        v2(
            ((sag_x + twist) / gap)
                .sqrt()
                .max(self.along_turn * cell.x / t.step),
            ((sag_y + twist) / gap)
                .sqrt()
                .max(self.up_turn * cell.y / t.step),
        )
    }
}

/// A bend somewhere on the surface
#[derive(Clone, Copy, Debug)]
pub(super) struct Probe {
    pub(super) bent: Bent,
    /// How much longer a cell is there than on the row and the column through the place
    pub(super) stretch: V2,
}

/// How many places tell the bends below a map in a piece. An odd number, as a bend is often the
/// sharpest in the middle
fn bend_looks(degree: usize, is_weighted: bool) -> usize {
    (looks(degree, is_weighted) / 2 * 2 + 1).max(5)
}

impl FreeSkin {
    /// Looks at several places of every piece below the map. A net whose corners lie farther apart
    /// than the bends would step over them
    pub(super) fn probes(&self, a: &Area, reach: Reach) -> Result<Vec<Probe>, DetailError> {
        let n = &self.surface.net;
        let is_weighted = n.is_weighted();
        let (degree_along, degree_up) = (n.degree_along, n.degree_up);
        let around = |middle: f64, size: f64| Span {
            low: middle - 0.5 * size,
            high: middle + 0.5 * size,
        };
        let below = around(a.middle.x, a.size.x);
        let columns: Vec<Shares> = self
            .row
            .looks(&n.stops_along, below, bend_looks(degree_along, is_weighted))
            .into_iter()
            .map(|s| Shares::new(degree_along, s.piece, s.way))
            .collect();
        let up = self.column.share_at(self.place.y);
        let along = self.row.share_at(self.place.x);
        let middle = n.line(&Shares::at(degree_up, &n.stops_up, up));
        let on_row: Vec<Option<Bent>> = columns
            .iter()
            .map(|c| Bent::at(&middle.look(degree_along, c), reach))
            .collect();
        let place = Shares::at(degree_along, &n.stops_along, along);
        let mut out = Vec::new();
        let beside = around(a.middle.y, a.size.y);
        for s in self
            .column
            .looks(&n.stops_up, beside, bend_looks(degree_up, is_weighted))
        {
            let line = n.line(&Shares::new(degree_up, s.piece, s.way));
            let on_column = Bent::at(&line.look(degree_along, &place), reach);
            for (c, on_row) in columns.iter().zip(&on_row) {
                let l = line.look(degree_along, c);
                // a tip has no bend of its own, and the corners of the net tell of a place without
                // a front
                let Some(front) = l.front() else { continue };
                let bent = Bent::new(&l, front, reach);
                if bent.folds() {
                    return Err(DetailErrorKind::TooDeep.at(l.at + front * reach.face));
                }
                if let (Some(x), Some(y)) = (on_row, on_column) {
                    out.push(Probe {
                        bent,
                        stretch: v2(bent.wide / x.wide, bent.tall / y.tall),
                    });
                }
            }
        }
        Ok(out)
    }
}
