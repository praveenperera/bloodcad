//! How a profile stands on a path while it follows it

use super::error::SweepError;
use super::stations::Station;
use crate::affine::Affine;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::trig::{atan2, sin_cos};
use crate::vector::{V3, v3};
use crate::wire::Wire;

/// How the profile turns while it follows a path
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SweepFrame {
    /// Never turns around the path more than it has to. The right choice for pipes and handles
    #[default]
    Steady,
    /// Follows the bend of the path, as a screw thread does. A straight part keeps the turn before
    /// it
    Bending,
    /// Keeps sketch y as close to a fixed direction as the path allows
    Upright(Direction),
    /// Keeps sketch x pointing at a second path, at the same share of the way along both
    Toward(Wire),
}

/// Turns a vector the short way that takes one direction to another
fn carry(v: V3, from: V3, to: V3) -> V3 {
    let axis = from.cross(to);
    let c = from.dot(to);
    // halfway around there is no short way, and no path gets this far
    if axis.len() < 1e-15 || c < -0.999_999_9 {
        return v;
    }
    v * c + axis.cross(v) + axis * (axis.dot(v) / (1.0 + c))
}

/// The part of a direction square to the path, unless it runs along the path
pub(super) fn level_to(v: V3, z: V3) -> Option<V3> {
    let flat = v - z * v.dot(z);
    (flat.len() > 1e-6 * v.len() && v.len() > 0.0).then(|| flat.unit())
}

/// Two ways across a direction, the first one along world x or else along world y
pub(super) fn across(normal: V3) -> Option<(V3, V3)> {
    let side = if normal.x.abs() < 0.8 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let x = level_to(side, normal)?;
    Some((x, normal.cross(x)))
}

/// Sketch x where a path sets off along `way`
fn first_side(way: V3, up: Direction) -> Option<V3> {
    match level_to(up.vector(), way) {
        Some(y) => Some(y.cross(way)),
        // a path that sets off along `up` keeps sketch x along world x where it can
        None => level_to(v3(1.0, 0.0, 0.0), way).or_else(|| level_to(v3(0.0, 1.0, 0.0), way)),
    }
}

/// The path that `Toward` looks at, followed from its start
struct Aim {
    line: Vec<Station>,
    at: usize,
}

impl Aim {
    /// The place at a share of the way, no smaller than the last one asked for
    fn at(&mut self, share: f64) -> V3 {
        while self.at + 2 < self.line.len() && self.line[self.at + 1].share < share {
            self.at += 1;
        }
        let (a, b) = (self.line[self.at], self.line[self.at + 1]);
        let t = ((share - a.share) / (b.share - a.share)).clamp(0.0, 1.0);
        a.at + (b.at - a.at) * t
    }
}

/// A frame for every stop, with z along the way into it. The first one looks along the way out
pub(super) fn sweep_frames(
    stops: &[Station],
    closed: bool,
    frame: &SweepFrame,
    up: Direction,
    tolerance: Tolerance,
) -> Result<Vec<Affine>, SweepError> {
    let along = |own: &[Station]| frames_along(own, frame, up, tolerance);
    let mut out = match frame {
        SweepFrame::Steady => along(stops)?,
        // stops between those of the path say nothing about where it bends
        SweepFrame::Bending => turned_between(stops, Station::is_of_path, along)?,
        // behind a sharp corner the frame starts out as the miter left it
        SweepFrame::Upright(_) | SweepFrame::Toward(_) => {
            turned_between(stops, |s| !s.leans(), along)?
        }
    };
    if closed {
        close(&mut out, stops, frame);
    }
    Ok(out)
}

/// The frames of all stops, which turn evenly from each of those that have one of their own to the
/// next one
fn turned_between(
    stops: &[Station],
    has_own: impl Fn(Station) -> bool,
    along: impl Fn(&[Station]) -> Result<Vec<Affine>, SweepError>,
) -> Result<Vec<Affine>, SweepError> {
    let own: Vec<Station> = stops.iter().copied().filter(|&s| has_own(s)).collect();
    let frames = along(&own)?;
    if own.len() == stops.len() {
        return Ok(frames);
    }
    let mut next = 0;
    let framed = stops.iter().map(|&stop| {
        if has_own(stop) {
            next += 1;
            return frames[next - 1];
        }
        let (a, b) = (own[next - 1], own[next]);
        let z = stop.before;
        let from = carry(carried_on(frames[next - 1], a), a.after, z);
        let turn = angle_about(z, from, carry(frames[next].x, b.before, z));
        let (s, c) = sin_cos(turn * (stop.share - a.share) / (b.share - a.share));
        let x = from * c + z.cross(from) * s;
        let x = (x - z * x.dot(z)).unit();
        Affine {
            x,
            y: z.cross(x),
            z,
            origin: stop.at,
        }
    });
    Ok(framed.collect())
}

/// Sketch x of a frame on the way out of its stop
fn carried_on(frame: Affine, stop: Station) -> V3 {
    carry(frame.x, frame.z, stop.after)
}

/// The angle from one direction to another, both square to the axis
fn angle_about(axis: V3, from: V3, to: V3) -> f64 {
    atan2(axis.dot(from.cross(to)), from.dot(to))
}

/// How far the outline turns by its frame alone from each stop to the next one, in radians
pub(super) fn frame_turns(stops: &[Station], frames: &[Affine]) -> Vec<f64> {
    let turn = |(s, f): (&[Station], &[Affine])| {
        let z = s[1].before;
        let from = carry(carried_on(f[0], s[0]), s[0].after, z);
        angle_about(z, from, f[1].x).abs()
    };
    stops.windows(2).zip(frames.windows(2)).map(turn).collect()
}

/// The frame of each stop on its own, from the direction of the path there and what is beside it
fn frames_along(
    stops: &[Station],
    frame: &SweepFrame,
    up: Direction,
    tolerance: Tolerance,
) -> Result<Vec<Affine>, SweepError> {
    let first = stops[0].after;
    let mut x = first_side(first, up).ok_or(SweepError::BadPath)?;
    let mut aim = match frame {
        SweepFrame::Toward(guide) => Some(Aim {
            line: guide.stations(0.0, tolerance)?,
            at: 0,
        }),
        SweepFrame::Steady | SweepFrame::Bending | SweepFrame::Upright(_) => None,
    };
    let mut out: Vec<Affine> = Vec::with_capacity(stops.len());
    for (i, stop) in stops.iter().enumerate() {
        let z = if i == 0 { first } else { stop.before };
        match i {
            0 => {}
            1 => x = carry(out[0].x, first, z),
            // the frame leaves each stop along the new direction, then moves on to the next
            _ => {
                let last = stops[i - 1];
                x = carry(carry(x, last.before, last.after), last.after, z);
            }
        }
        match (frame, &mut aim) {
            (SweepFrame::Bending, _) => {
                // the bend points to where the path is heading next
                let ahead = stops.get(i + 1).map_or(stop.after, |next| next.before);
                let behind = if i > 0 {
                    stops[i - 1].after
                } else {
                    stop.after
                };
                let bend = ahead - behind;
                if let Some(b) = level_to(bend, z).filter(|_| bend.len() > 1e-9) {
                    x = b;
                }
            }
            (SweepFrame::Upright(d), _) => {
                let y = level_to(d.vector(), z).ok_or(SweepError::BadPath)?;
                x = y.cross(z);
            }
            (_, Some(aim)) => {
                x = level_to(aim.at(stop.share) - stop.at, z).ok_or(SweepError::BadPath)?;
            }
            (_, None) => {}
        }
        // carrying adds rounding that would otherwise grow along the path
        x = (x - z * x.dot(z)).unit();
        out.push(Affine {
            x,
            y: z.cross(x),
            z,
            origin: stop.at,
        });
    }
    Ok(out)
}

/// Turns the last frame of a closed path into the direction of the first one
fn close(frames: &mut [Affine], stops: &[Station], frame: &SweepFrame) {
    let last = frames.len() - 1;
    let (before, first) = (stops[last].before, stops[0].after);
    if *frame != SweepFrame::Steady {
        frames[last].x = carry(frames[last].x, before, first);
        return;
    }
    // spread the turn that is left at the seam over the whole path
    let end = carry(frames[last].x, before, first);
    let start = frames[0].x;
    let slip = atan2(first.dot(end.cross(start)), end.dot(start));
    for (f, stop) in frames.iter_mut().zip(stops) {
        let (s, c) = sin_cos(slip * stop.share);
        (f.x, f.y) = (f.x * c + f.y * s, f.y * c - f.x * s);
    }
    frames[last] = Affine {
        x: carry(frames[last].x, before, first),
        y: frames[0].y,
        z: first,
        origin: frames[0].origin,
    };
}

impl Solid {
    /// Moves a solid from the origin to a share of the way along a path, from 0 to 1
    ///
    /// Its z axis then follows the path, turned as `Steady` turns a profile. Its y axis points to
    /// `up` at the start, as nearly as the path allows
    pub fn placed_along(&self, path: &Wire, share: f64, up: Direction) -> Result<Self, SweepError> {
        if !(0.0..=1.0).contains(&share) {
            return Err(SweepError::Mismatch);
        }
        let fine = Tolerance {
            chord: 0.001,
            step: 0.02,
        };
        let line = path.stations(0.0, fine)?;
        let closed = path.is_closed();
        let frames = sweep_frames(&line, closed, &SweepFrame::Steady, up, fine)?;
        let after = line[1..].partition_point(|s| s.share <= share);
        let i = after.min(line.len() - 2);
        let (a, b) = (line[i], line[i + 1]);
        let t = (share - a.share) / (b.share - a.share);
        let z = (a.after * (1.0 - t) + b.before * t).unit();
        let x = carry(carry(frames[i].x, frames[i].z, a.after), a.after, z);
        Ok(self.moved(Affine {
            x,
            y: z.cross(x),
            z,
            origin: a.at + (b.at - a.at) * t,
        })?)
    }
}
