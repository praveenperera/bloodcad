//! How a side of the outline leans on its way, and into how many pieces a twist cuts it

use super::super::rings::{even_at_seam, ring_cut};
use super::super::stations::Station;
use super::WALL_SLACK;
use super::corner::corner_ways;
use super::ring::level_ring;
use crate::budget::{Limit, step};
use crate::tolerance::{JOIN, SPECK};
use crate::vector::V3;

/// Most pieces that one side is cut into, so that a wall can follow its twist
const WALL_PIECES: f64 = 100.0;

/// How far a side leans against the plane of its ring, as the cosine at its start and at its end
#[derive(Clone, Copy, Debug)]
pub(super) struct Lean {
    pub(super) start: f64,
    pub(super) end: f64,
}

/// How far each side of ring `k` leans against the plane of the ring
pub(super) fn wall_leans(
    rows: &[Vec<V3>],
    stops: &[Station],
    shift: Option<usize>,
    k: usize,
) -> Vec<Lean> {
    let n = rows[0].len();
    let last = rows.len() - 1;
    let (row, normal) = level_ring(&rows[k], &stops[k]);
    let from = |other: &[V3], turned: usize| -> Vec<V3> {
        (0..n)
            .map(|i| row[i] - other[(i + n - turned) % n])
            .collect()
    };
    // the ring before the first one of a closed path is the last but one
    let before = match (k.checked_sub(1), shift) {
        (Some(j), _) => Some((from(&rows[j], 0), stops[k].share - stops[j].share)),
        (None, Some(by)) => Some((from(&rows[last - 1], by), 1.0 - stops[last - 1].share)),
        (None, None) => None,
    };
    let after = (k < last).then(|| {
        let way: Vec<V3> = rows[k + 1].iter().zip(&row).map(|(&b, &a)| b - a).collect();
        (way, stops[k + 1].share - stops[k].share)
    });
    let way: Vec<V3> = match (before, after) {
        (Some((before, back)), Some((after, ahead))) if !stops[k].is_corner() => before
            .iter()
            .zip(&after)
            // the direction in the middle of a curve through three rings
            .map(|(&b, &a)| b * (ahead / back) + a * (back / ahead))
            .collect(),
        (Some((before, _)), _) => before,
        (None, Some((after, _))) => after,
        (None, None) => vec![normal; n],
    };
    (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            let side = row[j] - row[i];
            if side.len() <= JOIN {
                return Lean {
                    start: 1.0,
                    end: 1.0,
                };
            }
            let level = normal.cross(side).unit();
            // a wall that lies flatter than this grows sideways, and is refused by its thickness
            let lean = |way: V3| way.cross(side).unit().dot(level).max(0.05);
            Lean {
                start: lean(way[i]),
                end: lean(way[j]),
            }
        })
        .collect()
}

/// Cuts the sides that twist, so that the wall behind each piece can be flat. Gives the pieces of
/// each side
pub(super) fn wall_cuts(
    rows: &[Vec<V3>],
    stops: &[Station],
    shift: Option<usize>,
    thickness: f64,
) -> Result<Vec<usize>, Limit> {
    let n = rows[0].len();
    let halves: Vec<Vec<V3>> = rows.iter().map(|r| ring_cut(r, &vec![2; n])).collect();
    let twice = shift.map(|by| 2 * by);
    let mut pieces = vec![1f64; n];
    let count = if shift.is_some() {
        rows.len() - 1
    } else {
        rows.len()
    };
    for k in 0..count {
        step(4 * n)?;
        let least = wall_leans(&halves, stops, twice, k);
        for (own, both) in pieces.iter_mut().zip(least.as_chunks::<2>().0) {
            // a straight wall misses the true one by this much in the middle of the side
            let middle = 2.0 / both[0].end - 1.0 / both[0].start - 1.0 / both[1].end;
            let bulge = thickness * middle.abs() / 2.0;
            let wanted = ((bulge / (0.2 * WALL_SLACK)).sqrt() - 1e-9).ceil();
            *own = own.max(wanted).min(WALL_PIECES);
        }
    }
    // beside a sharp corner of the path the points of a side have ways of different lengths, so a
    // twist bends it more
    for k in (0..count).filter(|&k| stops[k].is_corner()) {
        let Some(ways) = corner_ways(rows, shift, k) else {
            continue;
        };
        for (i, own) in pieces.iter_mut().enumerate() {
            let j = (i + 1) % n;
            let side = rows[k][j] - rows[k][i];
            let around = [
                (ways.before[i] * -1.0, side - ways.before[j]),
                (ways.after[i], side + ways.after[j]),
            ];
            for (a, b) in around {
                // both diagonals of the four points between two rings pass each other at this
                // distance
                let square = (side - a).cross(b);
                let off = if square.len() > SPECK * SPECK {
                    a.dot(square.unit()).abs()
                } else {
                    0.0
                };
                let wanted = (off / (2.0 * WALL_SLACK) - 1e-9).ceil();
                *own = own.max(wanted).min(WALL_PIECES);
            }
        }
    }
    let mut out: Vec<usize> = pieces.iter().map(|p| p.max(1.0) as usize).collect();
    if let Some(by) = shift {
        even_at_seam(&mut out, by);
    }
    Ok(out)
}
