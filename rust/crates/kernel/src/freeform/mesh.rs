//! Places the points of a surface so closely that flat triangles stay within a tolerance

use super::FreeSurface;
use super::error::{
    FreeformError,
    FreeformErrorKind::{Creased, Doubled, Pinched, TooFine},
};
use super::net::{Bends, End, Lines, Look, Shares, Spot};
use super::sheet::{Border, FreeSheet};
use super::tight::Tight;
use crate::budget::step;
use crate::ids::{Id, PointId, Table};
use crate::sweep::Soup;
use crate::tolerance::{JOIN, MOST_POINTS, MOST_TRIANGLES, Tolerance, whole_steps};
use crate::vector::{ORIGIN, V3};

/// Neighboring pieces that turn by less than this go on smoothly. It is the cosine of 1 degree
pub(crate) const CREASE: f64 = 0.999_847_695_156_391_3;
/// A front that turns this fast, in radians by the way through a piece, does so in a fold
const FOLD: f64 = 60.0;
/// The share of the tolerance that the bends may use up. Of the rest, [`TWIST_SHARE`] goes to the
/// twist, which shrinks with either count of steps
const BEND_SHARE: f64 = 0.4;
const TWIST_SHARE: f64 = 0.2;

/// Whether the rows, and whether the columns, run back into themselves, by their ends or because
/// the poles there lie on each other
#[derive(Clone, Copy)]
pub(crate) struct Seams {
    pub(crate) rows: bool,
    pub(crate) columns: bool,
}

impl Seams {
    pub(crate) fn of(s: &FreeSurface) -> Self {
        Self {
            rows: s.ends.rows.is_ring() || s.net.is_welded(Lines::Rows),
            columns: s.ends.columns.is_ring() || s.net.is_welded(Lines::Columns),
        }
    }
}

/// Points of a surface in rows and columns, with the directions in front of them
///
/// Along a seam the last line joins the first, so it is not repeated. `ids` gives points that share
/// a place, at a tip, one number
struct Rows {
    at: Table<PointId, V3>,
    front: Table<PointId, V3>,
    ids: Vec<PointId>,
    rows: usize,
    columns: usize,
    seams: Seams,
}

/// The steps of a look at one place of a surface
const LOOK: usize = 16;

impl FreeSurface {
    /// The triangles of the surface, close enough to it at each distance in `layers` in front of it
    pub(super) fn sheet(
        &self,
        layers: &[f64],
        tolerance: Tolerance,
    ) -> Result<FreeSheet, FreeformError> {
        self.rows(layers, tolerance)?.sheet()
    }

    fn rows(&self, layers: &[f64], tolerance: Tolerance) -> Result<Rows, FreeformError> {
        let n = &self.net;
        if let Some(p) = n.turns_back()? {
            return Err(Pinched.at(p));
        }
        let seams = Seams::of(self);
        let steps = Steps::new(self, seams, layers, tolerance)?;
        let along = places(n.degree_along, &steps.along, !seams.rows);
        let up = places(n.degree_up, &steps.up, !seams.columns);
        let (rows, columns) = (up.len(), along.len());
        let mut m = Rows {
            at: Table::with_capacity(rows * columns),
            front: Table::default(),
            ids: Vec::with_capacity(rows * columns),
            rows,
            columns,
            seams,
        };
        let first_row = n.is_tip(Lines::Rows, End::First);
        let last_row = n.is_tip(Lines::Rows, End::Last) && !seams.columns;
        let first_column = n.is_tip(Lines::Columns, End::First);
        let last_column = n.is_tip(Lines::Columns, End::Last) && !seams.rows;
        // the last row joins the tips of both columns, which are one point from the first row on
        let is_joined = first_column && last_column && last_row;
        for (r, row) in up.iter().enumerate() {
            step(LOOK * columns)?;
            let line = n.line(row);
            let is_end = last_row && r + 1 == rows;
            for (c, column) in along.iter().enumerate() {
                let i = PointId::new(m.at.len());
                let l = line.look(n.degree_along, column);
                // a tip of columns has the number of its place in the first row. A row that is a
                // tip too shares that point, as they meet in a corner
                let in_first_row = |c: usize| m.ids.get(c).copied().unwrap_or(i);
                let one = if first_row && r == 0 {
                    PointId::new(0)
                } else if first_column && (c == 0 || is_end || is_joined && c + 1 == columns) {
                    in_first_row(0)
                } else if last_column && (c + 1 == columns || is_end) {
                    in_first_row(columns - 1)
                } else if is_end {
                    PointId::new(r * columns)
                } else {
                    i
                };
                m.ids.push(one);
                m.at.push(l.at);
                if layers.is_empty() {
                    continue;
                }
                let front = if one == i {
                    match l.front() {
                        Some(f) => f,
                        None => self.front_at_tip(
                            spot_of(row, n.degree_up),
                            spot_of(column, n.degree_along),
                            l.at,
                        )?,
                    }
                } else {
                    m.front[one]
                };
                m.front.push(front);
            }
        }
        Ok(m)
    }
}

fn spot_of(s: &Shares, degree: usize) -> Spot {
    Spot {
        piece: s.piece,
        way: s.way(degree),
    }
}

/// Every place where a line of points runs, from the number of steps in each piece
fn places(degree: usize, steps: &[usize], with_last: bool) -> Vec<Shares> {
    let mut out: Vec<Shares> = steps
        .iter()
        .enumerate()
        .flat_map(|(i, &n)| (0..n).map(move |k| Shares::new(degree, i, k as f64 / n as f64)))
        .collect();
    if with_last {
        out.push(Shares::new(degree, steps.len() - 1, 1.0));
    }
    out
}

impl Rows {
    fn id(&self, row: usize, column: usize) -> PointId {
        self.ids[row * self.columns + column]
    }

    /// The triangles between all rows and columns
    fn sheet(self) -> Result<FreeSheet, FreeformError> {
        let borders = self.borders();
        let mut soup = Soup::default();
        let Seams { rows, columns } = self.seams;
        let high = self.rows - usize::from(!columns);
        let wide = self.columns - usize::from(!rows);
        soup.points = self.at.clone();
        for r in 0..high {
            for c in 0..wide {
                let (r1, c1) = ((r + 1) % self.rows, (c + 1) % self.columns);
                soup.quad([
                    self.id(r, c),
                    self.id(r, c1),
                    self.id(r1, c1),
                    self.id(r1, c),
                ]);
            }
        }
        // all points on one place or line of them leave nothing to build
        if soup.triangles.is_empty() {
            return Err(Doubled.into());
        }
        Ok(FreeSheet {
            at: soup.points,
            front: self.front,
            triangles: soup.triangles,
            borders,
            sides: 4,
        })
    }

    /// The borders that are left open, without those that are one point
    fn borders(&self) -> Vec<Border> {
        let Seams { rows, columns } = self.seams;
        let wide = self.columns + usize::from(rows);
        let high = self.rows + usize::from(columns);
        (0..4)
            .filter(|side| if side % 2 == 0 { !columns } else { !rows })
            .filter_map(|side| {
                let mut path: Vec<PointId> = match side {
                    0 => (0..wide).map(|c| self.id(0, c % self.columns)).collect(),
                    1 => (0..high)
                        .map(|r| self.id(r % self.rows, self.columns - 1))
                        .collect(),
                    2 => (0..wide)
                        .rev()
                        .map(|c| self.id(self.rows - 1, c % self.columns))
                        .collect(),
                    _ => (0..high).rev().map(|r| self.id(r % self.rows, 0)).collect(),
                };
                path.dedup();
                (path.len() > 1).then_some(Border { side, path })
            })
            .collect()
    }
}

/// How many steps each piece of the rows and columns gets
struct Steps {
    along: Vec<usize>,
    up: Vec<usize>,
}

/// One look at a piece: which piece it is, and whether the place lies on a border of the surface
#[derive(Clone, Copy)]
struct Seen {
    row: usize,
    column: usize,
    is_first_or_last_row: bool,
    is_first_or_last_column: bool,
}

/// What the looks at a surface have asked for so far
struct Demands<'a> {
    layers: &'a [f64],
    tolerance: Tolerance,
    chord: f64,
    seams: Seams,
    /// Steps for each piece, not yet whole
    along: Vec<f64>,
    up: Vec<f64>,
    /// How much the four sides of a step twist, for each piece
    twist: Vec<f64>,
    /// How fast the front turns where it does so fastest
    fold: (f64, V3),
    tight: Tight,
}

impl Demands<'_> {
    /// Steps for a line that leaves its tangent by `leaves` and turns by `turns`
    fn steps(&self, leaves: f64, turns: f64) -> [f64; 2] {
        [
            (leaves / (8.0 * self.chord)).sqrt(),
            turns / self.tolerance.step,
        ]
    }

    fn see(&mut self, seen: Seen, l: &Look, b: &Bends) {
        self.tight.see(self.layers, b, l.at);
        let (mut one, mut two, mut both) = (b.along.abs(), b.up.abs(), b.both.abs());
        // an open border bends in the surface as well, where no interior facet would show it
        let mut near: f64 = 1.0;
        for &layer in self.layers {
            one = one.max((b.along - layer * b.along_turn).abs());
            two = two.max((b.up - layer * b.up_turn).abs());
            both = both.max((b.both - layer * b.both_turn).abs());
            near = near.max(1.0 + layer.abs() * b.most.abs().max(b.least.abs()));
        }
        let mut along = self.steps(one, b.along_turn.max(0.0).sqrt()).to_vec();
        let mut up = self.steps(two, b.up_turn.max(0.0).sqrt()).to_vec();
        if !self.seams.columns && seen.is_first_or_last_row {
            let (leaves, turns) = rim(l.along, l.along2, near);
            along.extend(self.steps(leaves, turns));
        }
        if !self.seams.rows && seen.is_first_or_last_column {
            let (leaves, turns) = rim(l.up, l.up2, near);
            up.extend(self.steps(leaves, turns));
        }
        let Seen { row, column, .. } = seen;
        self.along[column] = along.into_iter().fold(self.along[column], f64::max);
        self.up[row] = up.into_iter().fold(self.up[row], f64::max);
        let twist = &mut self.twist[row * self.along.len() + column];
        *twist = twist.max(both);
        let turn = b.along_turn.max(b.up_turn).max(0.0).sqrt();
        if turn > self.fold.0 {
            self.fold = (turn, l.at);
        }
    }

    /// Whole steps, if no wall runs into a bend and the triangles are not too many
    fn whole(mut self) -> Result<Steps, FreeformError> {
        self.tight.check()?;
        // only the rows and columns that twist get more steps
        for r in 0..self.up.len() {
            for c in 0..self.along.len() {
                let twist = self.twist[r * self.along.len() + c];
                let need = twist / (4.0 * TWIST_SHARE * self.tolerance.chord);
                let grow = (need / (self.along[c].ceil() * self.up[r].ceil())).sqrt();
                if grow > 1.0 {
                    self.along[c] = self.along[c].ceil() * grow;
                    self.up[r] = self.up[r].ceil() * grow;
                }
            }
        }
        if let (Some(along), Some(up)) = (counts(&self.along), counts(&self.up))
            && total(&along) * total(&up) <= MOST_TRIANGLES / 4
        {
            return Ok(Steps { along, up });
        }
        // a fold and not the tolerance asks for this many
        if self.fold.0 > FOLD {
            return Err(Pinched.at(self.fold.1));
        }
        Err(TooFine.into())
    }
}

impl Steps {
    /// Looks at several places of every piece, and finds where a wall does not fit
    fn new(
        s: &FreeSurface,
        seams: Seams,
        layers: &[f64],
        tolerance: Tolerance,
    ) -> Result<Self, FreeformError> {
        let n = &s.net;
        let (rows, columns) = (n.pieces_up(), n.pieces_along());
        let mut demands = Demands {
            layers,
            tolerance,
            chord: BEND_SHARE * tolerance.chord,
            seams,
            along: vec![1.0; columns],
            up: vec![1.0; rows],
            twist: vec![0.0; rows * columns],
            fold: (0.0, ORIGIN),
            tight: Tight::NONE,
        };
        let has_wall = !layers.is_empty();
        let is_weighted = n.is_weighted();
        let looks_up = looks(n.degree_up, is_weighted);
        let looks_along = looks(n.degree_along, is_weighted);
        let across: Vec<Shares> = (0..columns)
            .flat_map(|c| (0..looks_along).map(move |i| (c, i as f64 / (looks_along - 1) as f64)))
            .map(|(c, way)| Shares::new(n.degree_along, c, way))
            .collect();
        let mut before: Vec<Option<V3>> = Vec::new();
        let mut first: Vec<Option<V3>> = Vec::new();
        for (r, j) in (0..rows).flat_map(|r| (0..looks_up).map(move |j| (r, j))) {
            step(LOOK * across.len())?;
            let way = j as f64 / (looks_up - 1) as f64;
            let line = n.line(&Shares::new(n.degree_up, r, way));
            let is_first_or_last_row = r == 0 && j == 0 || r + 1 == rows && j + 1 == looks_up;
            let mut fronts: Vec<Option<V3>> = Vec::with_capacity(across.len());
            for (k, shares) in across.iter().enumerate() {
                let (c, i) = (k / looks_along, k % looks_along);
                let l = line.look(n.degree_along, shares);
                let front = l.front();
                if i == 0 && has_wall && s.may_crease && c > 0 {
                    same_way(fronts[k - 1], front, l.at)?;
                }
                fronts.push(front);
                let seen = Seen {
                    row: r,
                    column: c,
                    is_first_or_last_row,
                    is_first_or_last_column: k == 0 || k + 1 == across.len(),
                };
                match front {
                    Some(f) => demands.see(seen, &l, &l.bends(f)),
                    None if has_wall && !is_first_or_last_row && !seen.is_first_or_last_column => {
                        return Err(Pinched.at(l.at));
                    }
                    None => {}
                }
            }
            // where two pieces meet, and where a ring closes
            let place = |k: usize| line.look(n.degree_along, &across[k]).at;
            if has_wall && seams.rows {
                same_way(fronts[fronts.len() - 1], fronts[0], place(0))?;
            }
            if j == 0 && r > 0 && has_wall && s.may_crease {
                all_same_way(&before, &fronts, place)?;
            }
            if r == 0 && j == 0 {
                first.clone_from(&fronts);
            }
            before = fronts;
        }
        if has_wall && seams.columns {
            let line = n.line(&Shares::new(n.degree_up, 0, 0.0));
            all_same_way(&before, &first, |k| {
                line.look(n.degree_along, &across[k]).at
            })?;
        }
        demands.whole()
    }
}

/// How fast a border leaves its tangent, `near` times as much at the far side of a wall, and how
/// fast it turns
fn rim(way: V3, bend: V3, near: f64) -> (f64, f64) {
    let square = way.dot(way);
    if square <= JOIN * JOIN {
        return (bend.len() * near, 0.0);
    }
    let aside = (bend - way * (bend.dot(way) / square)).len();
    (aside * near, aside / square.sqrt())
}

/// Whole steps for each piece, unless one needs too many
fn counts(wanted: &[f64]) -> Option<Vec<usize>> {
    wanted
        .iter()
        .map(|w| Some(whole_steps((w - 1e-9).ceil())).filter(|&n| n <= MOST_POINTS))
        .collect()
}

fn total(steps: &[usize]) -> usize {
    1 + steps.iter().sum::<usize>()
}

/// How many places tell the bends of a piece. Those of a cubic change evenly, so its ends say it
/// all, but weights can crowd a bend anywhere
pub(crate) fn looks(degree: usize, is_weighted: bool) -> usize {
    if is_weighted {
        2 * degree + 3
    } else if degree <= 3 {
        3
    } else {
        degree + 2
    }
}

fn same_way(a: Option<V3>, b: Option<V3>, at: V3) -> Result<(), FreeformError> {
    match (a, b) {
        (Some(p), Some(q)) if p.dot(q) < CREASE => Err(Creased.at(at)),
        _ => Ok(()),
    }
}

fn all_same_way(
    a: &[Option<V3>],
    b: &[Option<V3>],
    place: impl Fn(usize) -> V3,
) -> Result<(), FreeformError> {
    a.iter()
        .zip(b)
        .enumerate()
        .try_for_each(|(k, (&a, &b))| same_way(a, b, place(k)))
}
