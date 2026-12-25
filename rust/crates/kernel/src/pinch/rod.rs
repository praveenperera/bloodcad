//! Slim areas of a level cut in which no two sides face each other, such as rods with three sides

use std::collections::HashSet;

use super::sides::{Sides, Wall};
use super::{FACING, Pinch, PinchKind, ThinEnds, ThinExtent, ThinPlace};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Side, Table, Triangle};
use crate::tree::BoxTree;
use crate::vector::{V2, v2, v3};

/// The longest way around such an area for each mm of the circle in it. The longest one is a
/// triangle with two corners of 15 degrees, as sides at a sharper corner face each other
const MOST_AROUND: f64 = 15.5;

/// Without a bend of more than 30 degrees in it, the way around comes to a side that faces the first one.
/// This is the cosine, and a little more, as it only sorts out
const BEND: f64 = 0.867;

/// How far above and below a corner of the solid the cut goes, in mm
const BESIDE: f64 = 1e-4;

/// How far from its end a spike has to be wide enough, in mm. One that is not is a wall
const SPIKE: f64 = 0.7;

/// Most faces that are passed on all ways around together
const MOST_PASSED: usize = 20_000_000;

/// Adds the slim areas next to each corner of the solid. Gives whether it looked at all corners
pub(super) fn pinches(sides: &Sides<'_>, below: f64, out: &mut Vec<Pinch>) -> Result<bool, Limit> {
    let solid = sides.solid;
    let mut firsts = Table::filled(solid.points().len(), None);
    for (h, &p) in solid.corners().numbered() {
        firsts[p] = Some(h);
    }
    let bends: Vec<Bounds> = sides
        .bent_edges(BEND)
        .map(|h| Bounds::of(&[solid.corner(h), solid.corner(h.after())]))
        .collect();
    if bends.is_empty() {
        return Ok(true);
    }
    let tree = BoxTree::new(bends);
    let (mut stack, mut near) = (Vec::new(), Vec::new());
    // no two places on such a way are farther apart
    let far = 0.5 * MOST_AROUND * below;
    let mut left = MOST_PASSED;
    let mut jobs: Vec<(f64, Side)> = Vec::new();
    for &first in firsts.iter().flatten() {
        let z = solid.corner(first).z;
        for way in [1.0, -1.0] {
            let goes = |h: Side| (solid.corner(h.after()).z - z) * way > 0.0;
            if sides.around(first).all(goes) {
                let height = z + way * SPIKE;
                if sides.counts(height)
                    && let Some(h) = beyond(sides, first, height, way)
                {
                    jobs.push((height, h));
                }
                continue;
            }
            // edges that go this way side by side come into one area, so the first of them is
            // enough
            let height = z + way * BESIDE;
            if !sides.counts(height) {
                continue;
            }
            for h in sides.around(first) {
                if goes(h) && !goes(solid.pair()[h].after()) {
                    jobs.push((height, h));
                }
            }
        }
    }
    // group by exact height so every closed loop at one height is walked at most once
    jobs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut seen: HashSet<Side> = HashSet::new();
    let mut last_height = f64::NAN;
    for (height, first) in jobs {
        if height != last_height {
            seen.clear();
            last_height = height;
        }
        let at = sides.slice(Wall::Corner(first), height)[0];
        let room = Bounds {
            low: v3(at.x - far, at.y - far, height),
            high: v3(at.x + far, at.y + far, height),
        };
        tree.neighbors(room, &mut stack, &mut near);
        if near.is_empty() {
            continue;
        }
        if let Some(area) = slim_area(sides, first, height, below, &mut left, &mut seen)? {
            out.push(Pinch {
                width: area.width,
                place: ThinPlace {
                    width: area.width,
                    at: area.at.at_height(height),
                    ends: ThinEnds::Around(area.around),
                },
                beside: Vec::new(),
                reach: area.reach,
                kind: PinchKind::Waist,
                extent: ThinExtent::Wall,
            });
        }
    }
    Ok(left > 0)
}

/// An edge at which the surface comes through a height, on a way from a corner that only goes up,
/// or only down for a `way` of -1
fn beyond(sides: &Sides<'_>, from: Side, height: f64, way: f64) -> Option<Side> {
    let z = |h: Side| sides.solid.corner(h).z * way;
    let mut at = from;
    loop {
        let next = sides
            .around(at)
            .max_by(|a, b| z(a.after()).total_cmp(&z(b.after())))?;
        if z(next.after()) <= z(next) {
            return None;
        }
        if z(next.after()) > height * way {
            return Some(next);
        }
        at = next.after();
    }
}

/// A part of a cut in which no two sides face each other
struct SlimArea {
    /// The largest circle in it is at least this wide
    width: f64,
    /// A place in it, or beside it if it is not round
    at: V2,
    /// It lies within this from there
    around: f64,
    /// The heights between which no corner is on its edge, so that it keeps its sides
    reach: [f64; 2],
}

/// Follows the cut at a height from an edge that comes through it. None when that is longer than
/// the way around a slim area, goes around a hole, or has sides that face each other
fn slim_area(
    sides: &Sides<'_>,
    start: Side,
    height: f64,
    below: f64,
    left: &mut usize,
    seen: &mut HashSet<Side>,
) -> Result<Option<SlimArea>, Limit> {
    let solid = sides.solid;
    let is_above = |h: Side| solid.corner(h).z > height;
    if is_above(start) == is_above(start.after()) {
        return Ok(None);
    }
    // a face is left at the side that goes up, and then the material is to the left
    let first = if is_above(start.after()) {
        start
    } else {
        solid.pair()[start]
    };
    if !seen.insert(first) {
        return Ok(None);
    }
    let place = |h: Side| {
        let (a, b) = (solid.corner(h), solid.corner(h.after()));
        let p = a + (b - a) * ((a.z - height) / (a.z - b.z));
        v2(p.x, p.y)
    };
    let origin = place(first);
    let (mut from, mut at) = (origin, first);
    let (mut length, mut double) = (0.0, 0.0);
    let mut sum = v2(0.0, 0.0);
    let mut reach = [f64::NEG_INFINITY, f64::INFINITY];
    let mut ways: Vec<V2> = Vec::new();
    // 64 angular sectors (5.625 deg each) filter out opposite-normal scans in O(1)
    let mut sectors: u64 = 0;
    loop {
        step(1)?;
        if *left == 0 {
            return Ok(None);
        }
        *left -= 1;
        let face: Triangle = solid.pair()[at].triangle();
        let next = face
            .sides()
            .into_iter()
            .find(|&h| !is_above(h) && is_above(h.after()));
        let (Some(next), Some(way)) = (next, sides.normals[face]) else {
            return Ok(None);
        };
        let to = place(next);
        length += from.distance_to(to);
        double += (from - origin).cross(to - origin);
        sum = sum + (from + to) * (0.5 * from.distance_to(to));
        let sector = sector_of(way);
        let opp_mask = 0x1FFFu64.rotate_left((sector + 26) & 63);
        if length > MOST_AROUND * below
            || ((sectors & opp_mask) != 0 && ways.iter().any(|w| w.dot(way) <= -FACING))
        {
            return Ok(None);
        }
        if ways.last() != Some(&way) {
            ways.push(way);
            sectors |= 1u64 << sector;
        }
        reach = [
            reach[0].max(solid.corner(next).z),
            reach[1].min(solid.corner(next.after()).z),
        ];
        (from, at) = (to, next);
        if at == first {
            break;
        }
        if !seen.insert(at) {
            return Ok(None);
        }
    }
    // all of it lies within the radius of the largest circle from its edge, so the area is at most
    // that radius times the way around
    let width = double / length;
    Ok((double > 0.0 && width < below).then(|| SlimArea {
        width,
        at: sum * (1.0 / length),
        // no place of it is farther from another one
        around: 0.5 * length,
        // no cut looks between two corners that are closer than this
        reach: [reach[0] - BESIDE, reach[1] + BESIDE],
    }))
}

/// Maps a 2D unit normal to one of 64 angular sectors without trig
fn sector_of(v: V2) -> u32 {
    let d = if v.y >= 0.0 {
        1.0 - v.x / (v.x.abs() + v.y)
    } else {
        3.0 + v.x / (v.x.abs() - v.y)
    };
    ((d * 16.0) as u32) & 63
}
