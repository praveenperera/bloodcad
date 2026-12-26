//! Rings with the same number of points, to be joined into one surface

mod meeting;
mod sides;

use std::f64::consts::PI;
use std::sync::Arc;

use super::Soup;
use super::error::SweepError;
use super::smooth::SmoothLoftStrip;
use super::stations::Station;
use crate::affine::Affine;
use crate::budget::{check_triangles, step};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{OutOfReach, TooFine},
};
use crate::faces::{FaceGeometry, SmoothPatch, SurfaceAccuracy};
use crate::ids::{Id, PointId};
use crate::plane::Direction;
use crate::region::Region;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{JOIN, MOST_POINTS, MOST_TRIANGLES, SPECK, Tolerance, whole_steps};
use crate::topology::angle_between;
use crate::trimmed::fit::{TubeFit, spline_outward};
use crate::vector::V3;
use crate::wire::Wire;

pub(super) use sides::Way;

/// How the open ends of stacked rings are closed
pub(super) enum RingEnds {
    /// By flat triangles, whose corners count the points of their ring
    Capped {
        first: Vec<[PointId; 3]>,
        last: Vec<[PointId; 3]>,
    },
    /// The last ring goes on to the first one, so many points further on in each loop
    Joined { shift: Vec<usize> },
}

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

/// The first point and the number of points of every loop
fn loops_of(outline: &[usize]) -> impl Iterator<Item = (usize, usize)> {
    outline.iter().scan(0, |start, &n| {
        *start += n;
        Some((*start - n, n))
    })
}

/// The sides of a ring as numbers of their two ends, loop by loop
fn sides_of(outline: &[usize]) -> impl Iterator<Item = (usize, usize)> {
    loops_of(outline).flat_map(|(start, n)| (0..n).map(move |i| (start + i, start + (i + 1) % n)))
}

/// Cuts each side of a loop into even pieces
pub(super) fn ring_cut(row: &[V3], pieces: &[usize]) -> Vec<V3> {
    let mut out = Vec::with_capacity(pieces.iter().sum());
    for (i, &n) in pieces.iter().enumerate() {
        let (from, to) = (row[i], row[(i + 1) % row.len()]);
        out.extend((0..n).map(|j| from + (to - from) * (j as f64 / n as f64)));
    }
    out
}

/// Gives sides that become each other where a loop comes back `shift` points further on the most
/// pieces of any
pub(super) fn even_at_seam(pieces: &mut [usize], shift: usize) {
    if shift == 0 {
        return;
    }
    let n = pieces.len();
    // every point comes back to itself after at most `n` rounds
    for _ in 0..n {
        let mut is_same = true;
        for i in 0..n {
            let on = (i + shift) % n;
            if pieces[on] < pieces[i] {
                pieces[on] = pieces[i];
                is_same = false;
            }
        }
        if is_same {
            return;
        }
    }
}

/// How many points further on a loop comes back once its sides are cut
pub(super) fn shift_of_cut(pieces: &[usize], shift: usize) -> usize {
    pieces[..shift].iter().sum()
}

/// The largest twist between two rings with the same outline
pub(super) fn ring_twist(outline: &[usize], low: &[V3], high: &[V3]) -> f64 {
    sides_of(outline).fold(0f64, |most, (a, b)| {
        most.max(quad_twist(low[a], low[b], high[b], high[a]))
    })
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
pub(super) fn twist_steps(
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
pub(super) fn check_walls(points: usize, steps: usize) -> Result<(), ShapeError> {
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
        self.split_joined_sides(tolerance, &[])
    }

    /// The same for a closed path, with `shift` as in `RingEnds`. The last ring is the first one
    /// again
    pub(super) fn split_joined_sides(
        &mut self,
        tolerance: Tolerance,
        shift: &[usize],
    ) -> Result<Vec<usize>, ShapeError> {
        let mut pieces = Vec::new();
        for (a, b) in sides_of(&self.outline) {
            let twist = |w: &[Vec<V3>]| quad_twist(w[0][a], w[0][b], w[1][b], w[1][a]);
            step(self.places.len())?;
            let most = self.places.windows(2).map(twist).fold(0.0, f64::max);
            pieces.push(few(whole_steps((most / tolerance.chord - 1e-9).ceil()))?);
        }
        // sides that become each other at the seam need the same number of pieces
        for ((start, n), &by) in loops_of(&self.outline).zip(shift) {
            even_at_seam(&mut pieces[start..start + n], by);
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

    /// Builds the solid and proves that it does not pass through itself
    ///
    /// Points that share a place with their neighbor in the ring or in the next ring become one, so
    /// a ring may shrink to a point
    pub(super) fn solid(&self, ends: &RingEnds) -> Result<Solid, SweepError> {
        self.solid_along(ends, |_| Way::Simple)
    }

    /// The same, where `way` tells for the gap after each ring what the rings follow there. The last
    /// ring has one only when it goes on to the first
    pub(super) fn solid_along(
        &self,
        ends: &RingEnds,
        way: impl Fn(usize) -> Way,
    ) -> Result<Solid, SweepError> {
        let count: usize = self.outline.iter().sum();
        let layers = self.places.len();
        if layers < 2 {
            return Err(SweepError::Mismatch);
        }
        check_walls(count, layers - 1)?;
        if 2 * count * layers > MOST_TRIANGLES {
            return Err(TooFine.into());
        }
        let mut soup = Soup::default();
        let ids = self.numbered(&mut soup)?;
        let mut free = self.free_sides(ends, way);
        for (k, w) in ids.windows(2).enumerate() {
            step(count)?;
            for (side, (a, b)) in sides_of(&self.outline).enumerate() {
                soup.quad([w[0][a], w[0][b], w[1][b], w[1][a]]);
                free.mark(k, side, soup.triangle_count());
            }
        }
        let (bottom, top) = (&ids[0], &ids[layers - 1]);
        match ends {
            RingEnds::Joined { shift } => {
                for ((start, n), by) in loops_of(&self.outline).zip(shift) {
                    for i in 0..n {
                        let on = (i + by) % n;
                        soup.quad([
                            top[start + i],
                            top[start + (i + 1) % n],
                            bottom[start + (on + 1) % n],
                            bottom[start + on],
                        ]);
                        free.mark(layers - 1, start + i, soup.triangle_count());
                    }
                }
            }
            RingEnds::Capped { first, last } => {
                for &[a, b, c] in first {
                    soup.triangle([c, b, a].map(|p| bottom[p.row()]));
                }
                for t in last {
                    soup.triangle(t.map(|p| top[p.row()]));
                }
            }
        }
        let count = soup.triangle_count();
        let made = soup.proven_either_way()?;
        debug_assert_eq!(count, made.triangle_count());
        Ok(free.told(made))
    }

    /// Builds a round open tube solid whose wall is split into open rational NURBS
    /// half-tube patches (`0..180 deg` and `180..360 deg`, split along the path at corners and at
    /// most every 120 deg of turning) with exact flat end caps
    ///
    /// Returns `Ok(None)` if any chunk cannot be fitted cleanly, letting the caller fall back
    pub(super) fn solid_round_tube(
        &self,
        ends: &RingEnds,
        stops: &[Station],
        cardinal: [usize; 4],
        path: &Wire,
        radius: f64,
        tolerance: Tolerance,
    ) -> Result<Option<Solid>, SweepError> {
        let RingEnds::Capped { first, last } = ends else {
            return Ok(None);
        };
        if self.outline.len() != 1 || stops.len() != self.places.len() {
            return Ok(None);
        }
        let n = self.outline[0];
        let layers = self.places.len();
        if layers < 2 {
            return Err(SweepError::Mismatch);
        }
        check_walls(n, layers - 1)?;
        if 2 * n * layers > MOST_TRIANGLES {
            return Err(TooFine.into());
        }
        let [c0, c1, c2, c3] = cardinal;
        let mut centers = Vec::with_capacity(layers);
        let mut xs = Vec::with_capacity(layers);
        let mut ys = Vec::with_capacity(layers);
        for row in &self.places {
            let (p0, p1, p2, p3) = (row[c0], row[c1], row[c2], row[c3]);
            centers.push((p0 + p2) * 0.5);
            xs.push((p0 - p2) * 0.5);
            ys.push((p1 - p3) * 0.5);
        }
        // split along the path into open chunks of <= 120 deg cumulative turn and at path corners
        let mut chunks: Vec<(usize, usize)> = Vec::new();
        let mut start = 0usize;
        let mut turn = 0.0_f64;
        for k in 1..layers {
            let dir_prev = stops[k - 1].after;
            let dir_curr = stops[k].before;
            turn += angle_between(dir_prev, dir_curr);
            let at_end = k == layers - 1;
            let split =
                at_end || stops[k].is_corner() || turn >= 2.0 * PI / 3.0 || (k - start) >= 24;
            if split {
                // a short tail would reduce the degree of the fit. Borrow stations from the
                // preceding chunk only across an artificial seam, keeping both fits cubic
                if k - start < 3
                    && !stops[start].is_corner()
                    && let Some((prev, seam)) = chunks.last_mut()
                    && k - *prev >= 6
                {
                    let extra: f64 = stops[k - 3..=start]
                        .windows(2)
                        .map(|w| angle_between(w[0].after, w[1].before))
                        .sum();
                    if turn + extra <= 2.0 * PI / 3.0 {
                        start = k - 3;
                        *seam = start;
                    }
                }
                chunks.push((start, k));
                start = k;
                turn = 0.0;
            }
        }
        // pre-fit both open NURBS half-tubes for every chunk before mutating soup
        let mut fitted = Vec::with_capacity(chunks.len());
        for &(a, b) in &chunks {
            let Some(fit) = TubeFit::new(&centers[a..=b], &xs[a..=b], &ys[a..=b]) else {
                return Ok(None);
            };
            let mut max_error = 0.0_f64;
            for (i, pair) in stops[a..=b].windows(2).enumerate() {
                let to = pair[1].into;
                let from = pair[0].into.toward(to, 0.0);
                let Some(error) = fit.error_on(i, path.curves()[to.curve], from.t, to.t, radius)
                else {
                    return Ok(None);
                };
                max_error = max_error.max(error);
            }
            if max_error > tolerance.chord {
                return Ok(None);
            }
            let Some([h0, h1]) = fit.halves() else {
                return Ok(None);
            };
            let accuracy = SurfaceAccuracy::Approximate { max_error };
            let patch = |spline| SmoothPatch::from_spline(Arc::new(spline), true, accuracy);
            fitted.push((patch(h0), patch(h1)));
        }

        let mut soup = Soup::default();
        let ids = self.numbered(&mut soup)?;
        let (bottom, top) = (&ids[0], &ids[layers - 1]);

        let cap_normal =
            |tris: &[[PointId; 3]], ring: &[PointId], flip: bool| -> Option<Direction> {
                let mut sum = V3::default();
                for &[a, b, c] in tris {
                    let [pa, pb, pc] = if flip {
                        [ring[c.row()], ring[b.row()], ring[a.row()]]
                    } else {
                        [ring[a.row()], ring[b.row()], ring[c.row()]]
                    }
                    .map(|id| soup.points[id]);
                    sum = sum + (pb - pa).cross(pc - pa);
                }
                Direction::new(sum).ok()
            };
        let Some(first_dir) = cap_normal(first, bottom, true) else {
            return Ok(None);
        };
        let Some(last_dir) = cap_normal(last, top, false) else {
            return Ok(None);
        };

        soup.begin(Surface::Flat {
            through: centers[0],
            outward: first_dir,
        });
        for &[a, b, c] in first {
            soup.triangle([c, b, a].map(|p| bottom[p.row()]));
        }
        soup.begin(Surface::Flat {
            through: centers[layers - 1],
            outward: last_dir,
        });
        for t in last {
            soup.triangle(t.map(|p| top[p.row()]));
        }

        for (&(chunk_start, chunk_end), (p0, p1)) in chunks.iter().zip(fitted) {
            for (patch, side_range) in [(p0, 0..c2), (p1, c2..n)] {
                let spline = Arc::clone(&patch.spline);
                let first_tri_idx = soup.triangle_count();
                let run_idx = soup.begin_patch(patch);
                for k in chunk_start..chunk_end {
                    step(side_range.len())?;
                    for i in side_range.clone() {
                        let j = (i + 1) % n;
                        soup.quad([ids[k][i], ids[k][j], ids[k + 1][j], ids[k + 1][i]]);
                    }
                }
                let checked = soup
                    .sample_normal(first_tri_idx)
                    .and_then(|(sample_p, sample_n)| spline_outward(&spline, sample_p, sample_n));
                match checked {
                    Some(outward) => soup.set_run_outward(run_idx, outward),
                    None => soup.set_run_geometry(run_idx, FaceGeometry::Plain(Surface::Free)),
                }
            }
        }

        // orient outward if the sweep frame was left-handed
        if soup.signed_volume6() < 0.0 {
            soup.turn_over();
        }
        Ok(Some(soup.into_solid()?.proven()?))
    }

    /// Builds a smooth loft solid with exact flat caps and pre-fitted open smooth B-spline wall
    /// strips derived directly from `SmoothWalls`
    pub(super) fn solid_smooth_loft(
        &self,
        ends: &RingEnds,
        orig_outline: &[usize],
        pieces: &[usize],
        strips: Vec<SmoothLoftStrip>,
    ) -> Result<Option<Solid>, SweepError> {
        let RingEnds::Capped { first, last } = ends else {
            return Ok(None);
        };
        if strips.is_empty() || !strips.iter().any(|s| s.patch.is_some()) {
            return Ok(None);
        }
        let count: usize = self.outline.iter().sum();
        let layers = self.places.len();
        if layers < 2 {
            return Err(SweepError::Mismatch);
        }
        check_walls(count, layers - 1)?;
        if 2 * count * layers > MOST_TRIANGLES {
            return Err(TooFine.into());
        }
        let mut soup = Soup::default();
        let ids = self.numbered(&mut soup)?;
        let (bottom, top) = (&ids[0], &ids[layers - 1]);

        let cap_plane = |tris: &[[PointId; 3]], ring: &[PointId], flip: bool| -> Option<Surface> {
            let mut sum = V3::default();
            for &[a, b, c] in tris {
                let [pa, pb, pc] = if flip {
                    [ring[c.row()], ring[b.row()], ring[a.row()]]
                } else {
                    [ring[a.row()], ring[b.row()], ring[c.row()]]
                }
                .map(|id| soup.points[id]);
                sum = sum + (pb - pa).cross(pc - pa);
            }
            let outward = Direction::new(sum).ok()?;
            let through = soup.points[ring[tris.first()?[0].row()]];
            Some(Surface::Flat { through, outward })
        };
        let Some(first_surface) = cap_plane(first, bottom, true) else {
            return Ok(None);
        };
        let Some(last_surface) = cap_plane(last, top, false) else {
            return Ok(None);
        };

        soup.begin(first_surface);
        for &[a, b, c] in first {
            soup.triangle([c, b, a].map(|p| bottom[p.row()]));
        }
        soup.begin(last_surface);
        for t in last {
            soup.triangle(t.map(|p| top[p.row()]));
        }

        // map each original `(loop_idx, orig_side)` to its post-split local side range
        let mut loop_starts = Vec::with_capacity(self.outline.len());
        let mut side_ranges = Vec::with_capacity(self.outline.len());
        let mut loop_start = 0usize;
        let mut piece_cursor = 0usize;
        for (l, &orig_n) in orig_outline.iter().enumerate() {
            loop_starts.push(loop_start);
            let mut ranges = Vec::with_capacity(orig_n);
            let mut k = 0usize;
            for _ in 0..orig_n {
                let len = pieces[piece_cursor];
                ranges.push((k, len));
                k += len;
                piece_cursor += 1;
            }
            side_ranges.push(ranges);
            loop_start += self.outline[l];
        }

        for strip in strips {
            let l = strip.loop_idx;
            let start = loop_starts[l];
            let n = self.outline[l];
            match strip.patch {
                Some(patch) => {
                    soup.begin_patch(patch);
                }
                None => {
                    soup.begin(Surface::Free);
                }
            }
            for &orig_side in &strip.sides {
                let (k0, k_len) = side_ranges[l][orig_side];
                for dk in 0..k_len {
                    let a = start + (k0 + dk) % n;
                    let b = start + (k0 + dk + 1) % n;
                    step(layers - 1)?;
                    for k in 0..layers - 1 {
                        soup.quad([ids[k][a], ids[k][b], ids[k + 1][b], ids[k + 1][a]]);
                    }
                }
            }
        }

        if soup.signed_volume6() < 0.0 {
            soup.turn_over();
        }
        soup.orient_splines();
        Ok(Some(soup.into_solid()?.proven()?))
    }

    /// Adds the points of all rings, and gives the number of each
    ///
    /// Points that lie within a sketch join of each other along the ring or the path are one
    fn numbered(&self, soup: &mut Soup) -> Result<Vec<Vec<PointId>>, ShapeError> {
        let mut ids: Vec<Vec<PointId>> = Vec::with_capacity(self.places.len());
        for places in &self.places {
            step(places.len())?;
            let mut row: Vec<PointId> = Vec::with_capacity(places.len());
            for (start, n) in loops_of(&self.outline) {
                let own = &places[start..start + n];
                // the last points of a loop can share the place of its first one, all in a row
                let mut tail = n;
                while tail > 1 && (own[tail - 1] - own[0]).len() <= JOIN {
                    tail -= 1;
                }
                for (i, &p) in own.iter().enumerate() {
                    if !p.is_in_reach() {
                        return Err(OutOfReach.at(p));
                    }
                    let is_here = |id: &PointId| (soup.points[*id] - p).len() <= JOIN;
                    let of_loop = (i > 0 && i >= tail).then(|| row[start]);
                    let before = || (i > 0).then(|| row[start + i - 1]).filter(is_here);
                    let below = || ids.last().map(|last| last[start + i]).filter(is_here);
                    let same = of_loop.or_else(before).or_else(below);
                    row.push(same.unwrap_or_else(|| soup.points.push(p)));
                }
            }
            ids.push(row);
        }
        Ok(ids)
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
