//! Slim areas of a level cut whose stroke comes from their largest inscribed circle, such as
//! rods with three sides, acute corner strands, and pointed apices

use std::collections::HashSet;

use super::sides::{Sides, Wall};
use super::{FACING, ThinOrigin, ThinStart};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Side, Table, Triangle};
use crate::tree::BoxTree;
use crate::vector::{V2, v2, v3};

/// The longest way around a non-facing slim area for each mm of the circle in it. The longest one
/// is a triangle with two corners of 15 degrees, as sides at a sharper corner face each other and
/// are handled directly by the face-pair search
const MOST_AROUND: f64 = 15.5;

/// Above this many merged 2D sides, skip the quadratic non-adjacent pair filter conservatively so
/// the polygon is still emitted rather than taking quadratic time
const MOST_PAIR_FILTER_SIDES: usize = 256;

/// Without a bend of more than 30 degrees in it, the way around comes to a side that faces the
/// first one. This is the cosine, and a little more, as it only sorts out
const BEND: f64 = 0.867;

/// How far above and below a non-apex corner of the solid the cut goes, in mm
const BESIDE: f64 = 1e-4;

/// How far from a pointed apex of the solid the cut starts, in mm
const APEX: f64 = 0.02;

/// Most faces that are passed on all ways around together
const MOST_PASSED: usize = 20_000_000;

/// Adds candidate starts for slim areas next to each corner and apex of the solid. Gives whether
/// it looked at all corners without hitting the pass cap
pub(super) fn starts(
    sides: &Sides<'_>,
    below: f64,
    out: &mut Vec<ThinStart>,
) -> Result<bool, Limit> {
    starts_within(sides, below, MOST_PASSED, out)
}

pub(super) fn starts_within(
    sides: &Sides<'_>,
    below: f64,
    most_passed: usize,
    out: &mut Vec<ThinStart>,
) -> Result<bool, Limit> {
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
    let mut left = most_passed;
    let mut jobs: Vec<(f64, Side)> = Vec::new();
    for &first in firsts.iter().flatten() {
        let z = solid.corner(first).z;
        for way in [1.0, -1.0] {
            let goes = |h: Side| (solid.corner(h.after()).z - z) * way > 0.0;
            if sides.around(first).all(goes) {
                // a pointed apex starts 0.02 mm inside the solid (or BESIDE for sub-0.02 mm grains)
                let height = z + way * APEX;
                if sides.counts(height)
                    && let Some(h) = beyond(sides, first, height, way)
                {
                    jobs.push((height, h));
                } else {
                    let close = z + way * BESIDE;
                    if sides.counts(close)
                        && let Some(h) = beyond(sides, first, close, way)
                    {
                        jobs.push((close, h));
                    }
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
    // group by exact height so every closed loop at one height is walked at most once, in
    // deterministic order
    jobs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut seen = Seen::default();
    let mut last_height = f64::NAN;
    for (height, first) in jobs {
        if left == 0 {
            return Ok(false);
        }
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
            let low = area.raw_reach[0].max(sides.from());
            let high = area.raw_reach[1].max(low);
            let place_z = if area.is_upright && high > low {
                0.5 * (low + high)
            } else {
                height
            };
            out.push(ThinStart {
                width: area.width,
                at: area.at.at_height(place_z),
                heights: [low, high],
                origin: ThinOrigin::Section { face: area.face },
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

/// A slim closed area of a level cut
struct SlimArea {
    /// Lower bound on the diameter of the largest circle in it
    width: f64,
    /// A place in it, or beside it if it is not round
    at: V2,
    /// The exact heights between the nearest corners below and above
    raw_reach: [f64; 2],
    /// Whether every side around this area stands upright
    is_upright: bool,
    /// Representative triangle index on this closed section
    face: Triangle,
}

/// Edges already walked at one height
#[derive(Default)]
struct Seen {
    closed: HashSet<Side>,
    in_call: HashSet<Side>,
}

impl Seen {
    fn clear(&mut self) {
        self.closed.clear();
    }
}

/// Follows the cut at a height from an edge that comes through it. None when that is longer than
/// the way around a non-facing slim area, or goes around a hole
fn slim_area(
    sides: &Sides<'_>,
    start: Side,
    height: f64,
    below: f64,
    left: &mut usize,
    seen: &mut Seen,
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
    if seen.closed.contains(&first) {
        return Ok(None);
    }
    seen.in_call.clear();
    seen.in_call.insert(first);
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
    let mut is_upright = true;
    let mut all_floor = true;
    let mut has_acute_edge = sides.normals[first.triangle()]
        .zip(sides.normals[solid.pair()[first].triangle()])
        .is_some_and(|(a, b)| a.dot(b) <= -FACING);
    let mut min_face = first.triangle();
    // consecutive coplanar triangles merge into one 2D polygon side, matching `Drawing`
    let mut merged: Vec<(V2, V2, V2)> = Vec::new();
    let max_len = MOST_AROUND * below;
    loop {
        step(1)?;
        if *left == 0 {
            return Ok(None);
        }
        *left -= 1;
        let face: Triangle = solid.pair()[at].triangle();
        min_face = min_face.min(face);
        let next = face
            .sides()
            .into_iter()
            .find(|&h| !is_above(h) && is_above(h.after()));
        let (Some(next), Some(way)) = (next, sides.normals[face]) else {
            seen.closed.extend(seen.in_call.drain());
            return Ok(None);
        };
        is_upright &= sides.is_upright(Wall::Face(face));
        all_floor &= sides.is_floor_face(face);
        let to = place(next);
        let seg_len = from.distance_to(to);
        if let Some(last) = merged.last_mut()
            && last.0.dot(way) > 0.999_999
        {
            last.2 = to;
        } else {
            merged.push((way, from, to));
        }
        length += seg_len;
        double += (from - origin).cross(to - origin);
        sum = sum + (from + to) * (0.5 * seg_len);
        if !has_acute_edge
            && (sides.normals[at.triangle()].is_some_and(|n| n.dot(way) <= -FACING)
                || sides.normals[solid.pair()[next].triangle()]
                    .is_some_and(|n| n.dot(way) <= -FACING))
        {
            has_acute_edge = true;
        }
        // any non-facing loop with inradius < below/2 has perimeter <= MOST_AROUND * below, while
        // any loop with an acute (< 15 deg) corner is already covered directly by `PairSearch::faces`
        if length > max_len {
            seen.closed.extend(seen.in_call.drain());
            return Ok(None);
        }
        reach = [
            reach[0].max(solid.corner(next).z),
            reach[1].min(solid.corner(next.after()).z),
        ];
        (from, at) = (to, next);
        if at == first {
            seen.closed.extend(seen.in_call.drain());
            break;
        }
        if seen.closed.contains(&at) || !seen.in_call.insert(at) {
            seen.closed.extend(seen.in_call.drain());
            return Ok(None);
        }
    }
    if all_floor || double <= 0.0 {
        return Ok(None);
    }
    // all of it lies within the radius of the largest circle from its edge, so `double / length`
    // is a lower bound on the diameter (exact inradius for a triangle)
    let width = double / length;
    if width >= below {
        return Ok(None);
    }
    if merged.len() > 1
        && merged
            .last()
            .is_some_and(|last| last.0.dot(merged[0].0) > 0.999_999)
    {
        let last = merged.pop().unwrap();
        merged[0].1 = last.1;
    }
    // non-adjacent merged 2D sides that face each other within 15 deg and sit within `below`
    // neither share a rising edge nor trigger `Drawing::is_tip`, so the face-pair search owns them
    let side_count = merged.len();
    let mut has_close_facing = side_count > MOST_PAIR_FILTER_SIDES;
    if side_count <= MOST_PAIR_FILTER_SIDES {
        for i in 0..side_count {
            for j in (i + 2)..side_count {
                if i == 0 && j + 1 == side_count {
                    continue;
                }
                let dot = merged[i].0.dot(merged[j].0);
                if dot <= -FACING
                    && segment_distance(merged[i].1, merged[i].2, merged[j].1, merged[j].2) < below
                {
                    return Ok(None);
                }
                if !has_close_facing
                    && dot <= -BEND
                    && segment_distance(merged[i].1, merged[i].2, merged[j].1, merged[j].2) < below
                {
                    has_close_facing = true;
                }
            }
        }
    }
    let center = if side_count == 3 {
        if 2.0 * width >= below {
            return Ok(None);
        }
        let l0 = merged[0].1.distance_to(merged[0].2);
        let l1 = merged[1].1.distance_to(merged[1].2);
        let l2 = merged[2].1.distance_to(merged[2].2);
        let perim = l0 + l1 + l2;
        if perim > 0.0 {
            (merged[0].1 * l1 + merged[1].1 * l2 + merged[2].1 * l0) * (1.0 / perim)
        } else {
            sum * (1.0 / length)
        }
    } else {
        let center = sum * (1.0 / length);
        // skip smooth convex bosses/posts whose inscribed disk at `center` is already `>= below`
        // and that have neither an acute corner nor two facing non-adjacent sides closer than `below`
        if !has_acute_edge && !has_close_facing && side_count > 3 {
            let is_convex = (0..side_count).all(|i| {
                let a = merged[i].2 - merged[i].1;
                let b = merged[(i + 1) % side_count].2 - merged[(i + 1) % side_count].1;
                a.cross(b) >= -1e-9
            });
            if is_convex
                && merged
                    .iter()
                    .all(|&(n, a, _)| (a - center).dot(n) >= 0.5 * below)
            {
                return Ok(None);
            }
        }
        center
    };
    Ok(Some(SlimArea {
        width,
        at: center,
        raw_reach: reach,
        is_upright,
        face: min_face,
    }))
}

/// Least distance between two 2D segments that do not cross (boundary edges of a simple polygon)
fn segment_distance(a0: V2, a1: V2, b0: V2, b1: V2) -> f64 {
    let point_to_seg = |p: V2, s0: V2, s1: V2| -> f64 {
        let d = s1 - s0;
        let len2 = d.dot(d);
        let t = if len2 > 0.0 {
            ((p - s0).dot(d) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance_to(s0 + d * t)
    };
    point_to_seg(a0, b0, b1)
        .min(point_to_seg(a1, b0, b1))
        .min(point_to_seg(b0, a0, a1))
        .min(point_to_seg(b1, a0, a1))
}
