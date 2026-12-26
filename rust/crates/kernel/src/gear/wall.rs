//! Teeth that wind around the axis, with a round wall beside them that does not

use std::collections::HashMap;
use std::f64::consts::PI;

use super::GearKind;
use crate::error::{ShapeError, ShapeErrorKind::SelfCrossing};
use crate::faces::{END_FACE, FaceNumber, START_FACE};
use crate::ids::{Id, PointId};
use crate::path::Loop;
use crate::plane::{Axis, Direction};
use crate::profile::facets_apart;
use crate::region::{Region, segment_gap};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::tolerance::Tolerance;
use crate::trig::{cos, hypot};
use crate::vector::{V2, v2, v3};

/// The teeth with the bore of a gear, or with the outside of a ring if `teeth` is its space
///
/// Both ends are filled anew between the teeth and the wall
pub(super) fn with_wall(
    teeth: &Solid,
    radius: f64,
    thickness: f64,
    kind: GearKind,
    tolerance: Tolerance,
) -> Result<Solid, ShapeError> {
    let circle = Loop::circle(radius)?;
    let wanted = circle.facets(tolerance);
    // the outline is one of facets already, so only the wall can get more of them where a strip is
    // thin
    facets_apart(
        || Ok(false),
        |times| {
            let wall = circle.sample(&circle.finer(&wanted, times));
            with_facets(teeth, &wall, radius, thickness, kind)
        },
    )
}

fn with_facets(
    teeth: &Solid,
    wall: &[V2],
    radius: f64,
    thickness: f64,
    kind: GearKind,
) -> Result<Solid, ShapeError> {
    let is_ring = kind == GearKind::Internal;
    let n = wall.len();
    let mut soup = Soup::of(teeth.points().clone());
    let [low, high] = [0.0, thickness].map(|z| {
        wall.iter()
            .map(|p| soup.points.push(p.at_height(z)))
            .collect::<Vec<_>>()
    });
    // facets of the teeth lie nearer to the axis than their corners, and so do those of the wall
    let (least, most) = reach_of(teeth);
    let meets = if is_ring {
        most >= radius * cos(PI / n as f64)
    } else {
        least <= radius
    };
    if meets {
        return Err(SelfCrossing.into());
    }

    let ends = [
        (START_FACE, 0.0, &low, Direction::Z.reversed()),
        (END_FACE, thickness, &high, Direction::Z),
    ];
    for (face, z, round, outward) in ends {
        soup.begin(Surface::Flat {
            through: v3(0.0, 0.0, z),
            outward,
        });
        let rim = rim_of(teeth, face);
        // holes run clockwise
        let loops = if is_ring {
            [round.clone(), backwards(&rim)]
        } else {
            [rim, backwards(round)]
        };
        let flat = Region::new(
            loops
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|&i| v2(soup.points[i].x, soup.points[i].y))
                        .collect()
                })
                .collect(),
        )?;
        let ids = loops.concat();
        for t in flat.triangles()? {
            let [a, b, c] = t.map(|p| ids[p.row()]);
            soup.triangle(if face == END_FACE {
                [a, b, c]
            } else {
                [c, b, a]
            });
        }
    }
    let side = Surface::Cylinder {
        axis: Axis::default(),
        radius,
        hollow: !is_ring,
    };
    // the outline comes before the holes, as in any sweep
    if is_ring {
        add_side(&mut soup, &low, &high, side);
    }
    // group triangles by face in order of first appearance so multi-layer helical faces stay intact
    let mut face_order: Vec<FaceNumber> = Vec::new();
    let mut face_tris: HashMap<FaceNumber, Vec<[PointId; 3]>> = HashMap::new();
    for (t, &face) in teeth.faces().of.numbered() {
        if face == START_FACE || face == END_FACE {
            continue;
        }
        let entry = face_tris.entry(face).or_insert_with(|| {
            face_order.push(face);
            Vec::new()
        });
        let [a, b, c] = t.sides().map(|h| teeth.corners()[h]);
        entry.push(if is_ring { [a, c, b] } else { [a, b, c] });
    }
    for face in face_order {
        let geometry = teeth.faces().geometry(face);
        soup.begin_geometry(if is_ring {
            geometry.flipped()
        } else {
            geometry.clone()
        });
        for tri in face_tris.remove(&face).unwrap_or_default() {
            soup.triangle(tri);
        }
    }
    if !is_ring {
        add_side(&mut soup, &low, &high, side);
    }
    soup.into_solid()
}

/// Adds a round wall between two circles of points, the lower one first. That of a bore is hollow
fn add_side(soup: &mut Soup, low: &[PointId], high: &[PointId], side: Surface) {
    soup.begin(side);
    let is_hollow = matches!(side, Surface::Cylinder { hollow: true, .. });
    for a in 0..low.len() {
        let b = (a + 1) % low.len();
        soup.quad(if is_hollow {
            [low[b], low[a], high[a], high[b]]
        } else {
            [low[a], low[b], high[b], high[a]]
        });
    }
}

fn backwards(ids: &[PointId]) -> Vec<PointId> {
    ids.iter().rev().copied().collect()
}

/// The points around one end of a sweep without holes, counterclockwise as seen from above
fn rim_of(s: &Solid, face: FaceNumber) -> Vec<PointId> {
    let mut next = HashMap::new();
    let mut start = PointId::new(0);
    for h in s.corners().ids() {
        let beyond = s.faces().of[s.pair()[h].triangle()];
        if s.faces().of[h.triangle()] == face || beyond != face {
            continue;
        }
        start = s.corners()[h];
        next.insert(start, s.corners()[h.after()]);
    }
    let mut out = vec![start];
    let mut at = next.get(&start).copied().unwrap_or(start);
    while at != start {
        out.push(at);
        at = next.get(&at).copied().unwrap_or(start);
    }
    // the walls run along the lower rim counterclockwise, and along the upper one the other way
    if face == END_FACE {
        out.reverse();
    }
    out
}

/// The least and the largest distance from the z axis to the walls between the two ends
fn reach_of(s: &Solid) -> (f64, f64) {
    let (mut least, mut most) = (f64::INFINITY, 0.0_f64);
    for h in s.corners().ids() {
        let face = s.faces().of[h.triangle()];
        if face == START_FACE || face == END_FACE {
            continue;
        }
        let (a, b) = (s.corner(h), s.corner(h.after()));
        // no triangle of a wall holds the axis, so the nearest place lies on an edge
        least = least.min(segment_gap(v2(0.0, 0.0), v2(a.x, a.y), v2(b.x, b.y)));
        most = most.max(hypot(a.x, a.y));
    }
    (least, most)
}
