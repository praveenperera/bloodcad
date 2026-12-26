//! How far the points of a part are from an axis or a pivot, wherever the drive takes them
//!
//! The farthest point of a part decides how much a tilt moves it. An axis that stays in the world sees
//! the part go past, so the lever is the largest one over the whole range

use feruscad_kernel::{
    PartMove, PartPath, PartTrack, Placement, V3, check_budget, placement_at, trig,
};

use super::offset::swing;
use super::source::PlaySource;
use crate::fault::{Fault, FaultCode, Result};

/// The range of a drive is looked at in this many stretches
const STRETCHES: u32 = 256;

/// Where the part of a track is at a value of the drive
pub(super) fn place_at(track: &PartTrack, value: f64) -> Result<Placement> {
    match track {
        PartTrack::Path(path) => Ok(path.placement_at(value)),
        PartTrack::Moves(moves) => placement_at(moves, value)
            .map_err(|e| Fault::new(FaultCode::BadMove, "motion", e.to_string())),
    }
}

/// The largest lever of any of the points at a source that stays in the world, over the whole range.
/// It can be a little more than that and is never less
pub(super) fn swept_lever(
    source: &PlaySource,
    points: &[V3],
    track: &PartTrack,
    range: Option<[f64; 2]>,
) -> Result<f64> {
    match (track, range) {
        (PartTrack::Moves(moves), Some(range)) if !moves.is_empty() => {
            by_moves(source, points, moves, range)
        }
        (PartTrack::Path(path), Some(_)) => by_path(source, points, path),
        _ => Ok(farthest(points, |p| source.lever(p))),
    }
}

pub(super) fn farthest(points: &[V3], lever: impl Fn(V3) -> f64) -> f64 {
    points.iter().map(|&p| lever(p)).fold(0.0, f64::max)
}

/// Each stretch is looked at in its middle. From there on, a point gets away by at most what each of
/// the moves carries the place that it has then, one after the other
fn by_moves(
    source: &PlaySource,
    points: &[V3],
    moves: &[PartMove],
    [from, to]: [f64; 2],
) -> Result<f64> {
    let half = (to - from).abs() / f64::from(STRETCHES) / 2.0;
    let mut most = 0.0f64;
    for k in 0..STRETCHES {
        check_budget().map_err(|e| Fault::of_shape("play", e))?;
        let share = (f64::from(k) + 0.5) / f64::from(STRETCHES);
        let value = from + (to - from) * share;
        let steps = moves
            .iter()
            .map(|m| Ok((m, place_at(&PartTrack::Moves(vec![*m]), value)?)))
            .collect::<Result<Vec<_>>>()?;
        let lever = |mut p: V3| {
            let mut away = 0.0;
            for (m, place) in &steps {
                away += match m {
                    PartMove::Slide { ratio, .. } => ratio.abs() * half,
                    PartMove::Turn { around, ratio } => {
                        let long = (p - around.through).cross(around.direction.vector()).len();
                        swing(long, ratio.abs() * half)
                    }
                };
                p = place.point(p);
            }
            source.lever(p) + away
        };
        most = most.max(farthest(points, lever));
    }
    Ok(most)
}

/// From one place of a path to the next, a point goes along an even turn and a slide. The lever at any
/// place on that way is no more than half of the way and the levers at its two ends together
fn by_path(source: &PlaySource, points: &[V3], path: &PartPath) -> Result<f64> {
    let places: Vec<Placement> = path.places().map(|(_, place)| place).collect();
    let mut most = 0.0f64;
    for &[start, end] in places.array_windows() {
        check_budget().map_err(|e| Fault::of_shape("play", e))?;
        let turn = start.inverse().then(end).map();
        let share = (turn.x.x + turn.y.y + turn.z.z - 1.0) / 2.0;
        // a little more than the angle, as that of a small turn is lost in rounding
        let angle = trig::acos(share.clamp(-1.0, 1.0)) + 1e-7;
        let slide = (end.point(path.middle()) - start.point(path.middle())).len();
        let lever = |p: V3| {
            let way = angle * (p - path.middle()).len() + slide;
            (source.lever(start.point(p)) + source.lever(end.point(p)) + way) / 2.0
        };
        most = most.max(farthest(points, lever));
    }
    Ok(most)
}
