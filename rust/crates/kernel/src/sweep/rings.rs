//! Rings with the same number of points, to be joined into one surface

use crate::affine::Affine;
use crate::budget::{check_triangles, step};
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::ids::PointId;
use crate::region::Region;
use crate::tolerance::{MOST_POINTS, MOST_TRIANGLES, SPECK, Tolerance, whole_steps};
use crate::trig::atan2;
use crate::vector::V3;

/// `outline` holds the number of points of each loop in a ring. Point `i` of one ring joins point
/// `i` of the next
pub(super) struct Rings {
    pub(super) outline: Vec<usize>,
    pub(super) places: Vec<Vec<V3>>,
}

/// Twice the most that both triangles of a quad `a b c d` stray from the straight lines between its
/// sides
pub(crate) fn quad_twist(a: V3, b: V3, c: V3, d: V3) -> f64 {
    let n = (c - a).cross(d - b);
    if n.len() < 1e-12 {
        0.0
    } else {
        (a + c - b - d).dot(n.unit()).abs() / 2.0
    }
}

/// The sides of a ring as numbers of their two ends, loop by loop
fn sides_of(outline: &[usize]) -> impl Iterator<Item = (usize, usize)> {
    let starts = outline.iter().scan(0, |start, &n| {
        *start += n;
        Some((*start - n, n))
    });
    starts.flat_map(|(start, n)| (0..n).map(move |i| (start + i, start + (i + 1) % n)))
}

/// The largest twist between two rings with the same outline
fn ring_twist(outline: &[usize], low: &[V3], high: &[V3]) -> f64 {
    sides_of(outline).fold(0f64, |most, (a, b)| {
        most.max(quad_twist(low[a], low[b], high[b], high[a]))
    })
}

/// The angle between two vectors in radians
pub(crate) fn angle_between(a: V3, b: V3) -> f64 {
    atan2(a.cross(b).len(), a.dot(b))
}

/// The largest turn of a side from one ring to the next, in radians, as seen along the wall
///
/// A long narrow side hardly strays from a turned wall, but its two triangles meet at this angle
fn ring_turn(outline: &[usize], low: &[V3], high: &[V3]) -> f64 {
    let turn = |(a, b): (usize, usize)| {
        let (from, to) = (low[b] - low[a], high[b] - high[a]);
        // a side that shrinks to a point has no direction there
        if from.len() < SPECK || to.len() < SPECK {
            return None;
        }
        let up = high[a] + high[b] - low[a] - low[b];
        let (one, other) = (from.cross(up), to.cross(up));
        let is_seen =
            one.len() >= 1e-9 * from.len() * up.len() && other.len() >= 1e-9 * to.len() * up.len();
        is_seen.then(|| angle_between(one, other))
    };
    sides_of(outline).filter_map(turn).fold(0.0, f64::max)
}

/// The number of steps from ring to ring that leaves about as much twist to the sides as to the
/// steps, and turns no side by more than a facet may. `speed` is how much faster than on average
/// the outline changes at the worst place
fn twist_steps(
    outline: &[usize],
    low: &[V3],
    high: &[V3],
    tolerance: Tolerance,
    speed: f64,
) -> f64 {
    let far = (speed * (ring_twist(outline, low, high) / tolerance.chord).sqrt() - 1e-9).ceil();
    far.max((speed * ring_turn(outline, low, high) / tolerance.step - 1e-9).ceil())
        .max(1.0)
}

/// How many steps `ruled_rows` takes from one ring to the next
fn ruled_steps(
    outline: &[usize],
    low: &[V3],
    high: &[V3],
    tolerance: Tolerance,
) -> Result<usize, ShapeError> {
    few(whole_steps(twist_steps(outline, low, high, tolerance, 1.0)))
}

/// Fails for more steps than any curve may have
fn few(steps: usize) -> Result<usize, ShapeError> {
    if steps > MOST_POINTS {
        Err(TooFine.into())
    } else {
        Ok(steps)
    }
}

/// Rings between which nothing turns too far
pub(super) struct Rows {
    pub(super) places: Vec<Vec<V3>>,
    /// How many steps lead from each of the given rings to the next
    pub(super) steps: Vec<usize>,
}

/// Fails when the walls between rings of so many points have more triangles than a solid may have.
/// Goes before the rings take memory
fn check_walls(points: usize, steps: usize) -> Result<(), ShapeError> {
    let count = points.saturating_mul(steps).saturating_mul(2);
    check_triangles(count)?;
    if count > MOST_TRIANGLES {
        return Err(TooFine.into());
    }
    Ok(())
}

/// Puts rings between the given ones where their sides turn against each other
pub(super) fn ruled_rows(
    outline: &[usize],
    rows: &[Vec<V3>],
    tolerance: Tolerance,
) -> Result<Rows, ShapeError> {
    let steps = rows
        .windows(2)
        .map(|w| {
            step(w[0].len())?;
            ruled_steps(outline, &w[0], &w[1], tolerance)
        })
        .collect::<Result<Vec<_>, _>>()?;
    check_walls(rows[0].len(), steps.iter().sum())?;
    let mut out = vec![rows[0].clone()];
    for (w, &steps) in rows.windows(2).zip(&steps) {
        let (low, high) = (&w[0], &w[1]);
        for j in 1..steps {
            step(low.len())?;
            let t = j as f64 / steps as f64;
            out.push(
                low.iter()
                    .zip(high)
                    .map(|(&a, &b)| a + (b - a) * t)
                    .collect(),
            );
        }
        out.push(high.clone());
    }
    Ok(Rows { places: out, steps })
}

impl Rings {
    /// Cuts every side of the rings into even pieces, short enough that turning against the next
    /// ring keeps the walls within the tolerance. Returns the number of pieces of each side
    pub(super) fn split_sides(&mut self, tolerance: Tolerance) -> Result<Vec<usize>, ShapeError> {
        let mut pieces = Vec::new();
        for (a, b) in sides_of(&self.outline) {
            let twist = |w: &[Vec<V3>]| quad_twist(w[0][a], w[0][b], w[1][b], w[1][a]);
            step(self.places.len())?;
            let most = self.places.windows(2).map(twist).fold(0.0, f64::max);
            pieces.push(few(whole_steps((most / tolerance.chord - 1e-9).ceil()))?);
        }
        let total: usize = pieces.iter().sum();
        if total == pieces.len() {
            return Ok(pieces);
        }
        check_walls(total, self.places.len() - 1)?;
        if 2 * total * self.places.len() > MOST_TRIANGLES {
            return Err(TooFine.into());
        }
        for row in &mut self.places {
            step(total)?;
            let cut = sides_of(&self.outline)
                .zip(&pieces)
                .flat_map(|((a, b), &n)| {
                    let (from, to) = (row[a], row[b]);
                    (0..n).map(move |j| from + (to - from) * (j as f64 / n as f64))
                });
            *row = cut.collect();
        }
        let mut start = 0;
        for n in &mut self.outline {
            let own = &pieces[start..start + *n];
            start += *n;
            *n = own.iter().sum();
        }
        Ok(pieces)
    }
}

impl Region {
    /// Points per loop
    pub(super) fn outline(&self) -> Vec<usize> {
        self.loops().iter().map(Vec::len).collect()
    }

    /// All points of the loops in one row, moved into space
    pub(super) fn placed(&self, by: Affine) -> Vec<V3> {
        self.loops()
            .iter()
            .flatten()
            .map(|p| by.point(p.at_height(0.0)))
            .collect()
    }

    /// The triangles of a flat ring after `split_sides`
    pub(super) fn triangles_split(
        &self,
        pieces: &[usize],
    ) -> Result<Vec<[PointId; 3]>, ShapeError> {
        if pieces.iter().all(|&k| k <= 1) {
            return Ok(self.triangles()?);
        }
        let mut pieces = pieces.iter();
        let cut = |l: &Vec<crate::V2>| {
            let mut out = Vec::new();
            for (i, &a) in l.iter().enumerate() {
                let b = l[(i + 1) % l.len()];
                let k = pieces.next().copied().unwrap_or(1);
                out.extend((0..k).map(|j| a + (b - a) * (j as f64 / k as f64)));
            }
            out
        };
        Ok(Self::new(self.loops().iter().map(cut).collect())?.triangles()?)
    }
}
