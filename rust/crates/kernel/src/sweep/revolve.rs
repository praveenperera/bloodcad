//! Bodies of revolution

use super::Soup;
use super::walls::turned_surface;
use crate::budget::{check_triangles, step};
use crate::curve::Curve;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadAngle, CrossesAxis, TooFine},
};
use crate::ids::{Id, PointId};
use crate::plane::Direction;
use crate::profile::{Faceted, Profile};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{JOIN, MOST_POINTS, MOST_TRIANGLES, Tolerance};
use crate::trig::sin_cos_degrees;
use crate::vector::{ORIGIN, V2, v3};

/// How far the outline reaches from the axis. Fails when it crosses the axis or touches it at a
/// lone corner
fn widest(loops: &[Vec<V2>]) -> Result<f64, ShapeError> {
    let mut widest = 0f64;
    for l in loops {
        let n = l.len();
        for (i, &p) in l.iter().enumerate() {
            // a lone corner on the axis would pinch the surface to a point
            let is_lone = p.x <= JOIN && l[(i + 1) % n].x > JOIN && l[(i + n - 1) % n].x > JOIN;
            if p.x < -JOIN || is_lone {
                return Err(CrossesAxis.in_sketch(p));
            }
            widest = widest.max(p.x);
        }
    }
    Ok(widest)
}

/// Turns a profile around the z axis. Sketch x is the radius and sketch y the height
///
/// The profile may touch the axis along edges, but not cross it or touch it at a lone corner.
/// Angles above 0 and up to 360 degrees work. Less than a full turn starts at +x and goes toward +y
pub fn revolve(profile: &Profile, degrees: f64, tolerance: Tolerance) -> Result<Solid, ShapeError> {
    let faceted = profile.faceted(tolerance)?;
    let steps = turn_steps(&[&faceted], degrees, tolerance)?;
    revolve_with(profile, &faceted, degrees, steps, tolerance)
}

/// How many steps a turn of several profiles together takes
///
/// Profiles that lie close beside each other only stay apart when all of them turn in the same steps
pub(crate) fn turn_steps(
    profiles: &[&Faceted],
    degrees: f64,
    tolerance: Tolerance,
) -> Result<usize, ShapeError> {
    let is_a_turn = degrees > 0.0 && degrees <= 360.0;
    if !is_a_turn {
        return Err(BadAngle.into());
    }
    let mut most = 0f64;
    for p in profiles {
        most = most.max(widest(p.shape.loops())?);
    }
    let least = if degrees == 360.0 { 3 } else { 1 };
    Ok(tolerance
        .facets(most, degrees * std::f64::consts::PI / 180.0)
        .max(least))
}

/// Turns a profile in so many steps, with the facets that it already has. Both came from the
/// tolerance
pub(crate) fn revolve_with(
    profile: &Profile,
    Faceted { shape, facets }: &Faceted,
    degrees: f64,
    steps: usize,
    tolerance: Tolerance,
) -> Result<Solid, ShapeError> {
    let is_full = degrees == 360.0;
    let count = shape.point_count();
    if steps > MOST_POINTS || 2 * steps * count > MOST_TRIANGLES {
        return Err(TooFine.into());
    }
    // each point off the axis brings two triangles in every step, and the ends come on top
    check_triangles(2 * steps * shape.point_count_off_axis())?;
    let rings = if is_full { steps } else { steps + 1 };
    let mut soup = Soup::default();
    // number of point i in ring k. Points on the axis exist once
    let mut ids: Vec<PointId> = Vec::with_capacity(rings * count);
    for k in 0..rings {
        step(count)?;
        let (s, c) = sin_cos_degrees(degrees * k as f64 / steps as f64);
        for (i, p) in shape.loops().iter().flatten().enumerate() {
            let is_on_axis = p.x <= JOIN;
            let id = if is_on_axis && k > 0 {
                ids[i]
            } else {
                let x = if is_on_axis { 0.0 } else { p.x };
                soup.points.push(v3(x * c, x * s, p.y))
            };
            ids.push(id);
        }
    }
    // a full turn has no ends, and leaves their numbers unused
    let cap = if is_full {
        Vec::new()
    } else {
        shape.triangles()?
    };
    let (sin, cos) = sin_cos_degrees(degrees);
    let flat = |outward| {
        if is_full {
            Surface::Free
        } else {
            Surface::Flat {
                through: ORIGIN,
                outward,
            }
        }
    };
    soup.begin(flat(Direction::Y.reversed()));
    for t in &cap {
        soup.triangle(t.map(|p| ids[p.row()]));
    }
    soup.begin(flat(Direction::of_unit(v3(-sin, cos, 0.0))));
    for &[a, b, c] in &cap {
        soup.triangle([c, b, a].map(|p| ids[steps * count + p.row()]));
    }
    let mut start = 0;
    for ((l, points), counts) in profile.loops().iter().zip(shape.loops()).zip(facets) {
        let n = points.len();
        let mut first = 0;
        for (e, (&c, &pieces)) in l.curves().iter().zip(counts).enumerate() {
            let own = first..first + pieces;
            first = own.end;
            // an edge on the axis sweeps no surface and gets no number
            if matches!(c, Curve::Line { from, to } if from.x <= JOIN && to.x <= JOIN) {
                continue;
            }
            if !l.goes_on(e) {
                soup.begin(turned_surface(l.whole_curve(e)));
            }
            for k in 0..steps {
                step(pieces)?;
                let here = k * count;
                let there = (k + 1) % rings * count;
                for i in own.clone() {
                    let (a, b) = (start + i, start + (i + 1) % n);
                    soup.quad([here + a, there + a, there + b, here + b].map(|i| ids[i]));
                }
            }
        }
        start += n;
    }
    // the outline is off by a chord, and so is each step around the axis
    Ok(soup.into_solid()?.with_chords(tolerance.most_off()))
}
