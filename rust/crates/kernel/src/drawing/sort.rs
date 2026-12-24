//! Drawings out of loose loops

use super::Drawing;
use super::gather::LoopFinder;
use crate::budget::step;
use crate::curve::Curve;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, Nothing, SelfCrossing, Touching, Unclear},
};
use crate::path::Loop;
use crate::profile::{FacetCounts, Profile, count_points, facets_apart, loops_meeting};
use crate::region::{polygon_area, segments_meet};
use crate::tolerance::{JOIN, Tolerance};
use crate::tree::BoxTree;
use crate::vector::{V2, v2};

/// Which places inside nested outlines are material
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    /// Material and holes take turns from the outside in, whatever way the outlines run
    #[default]
    EvenOdd,
    /// An outline makes a hole only if it runs against the one around it
    NonZero,
}

/// What a loop is for the material around it
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Outline,
    Hole,
    /// It has material or air on both sides
    None,
}

impl Drawing {
    /// Sorts loose loops into outlines and holes
    ///
    /// Under [`FillRule::EvenOdd`] a loop inside an outline is a hole, a loop inside that hole is a
    /// new outline, and so on. The order of the loops does not matter. Loops that come close get
    /// more facets, as in a [`Profile`]. Fails with `Touching` when two of them cross or touch, as
    /// it is not clear which part is material. Under [`FillRule::NonZero`] a loop that has material
    /// on both sides, such as a copy of a letter inside another one, changes nothing and is left
    /// out
    pub fn from_loops(loops: &[Loop], rule: FillRule) -> Result<Self, ShapeError> {
        if loops.is_empty() {
            return Err(Nothing.into());
        }
        // facets can stay apart where the curves touch
        if let Some(at) = loops_meeting(loops, false)? {
            return Err(Touching.in_sketch(at));
        }
        let shapes =
            facets_apart(|| Ok(false), |times| outlines_apart(loops, times)).map_err(|e| {
                if e.kind != SelfCrossing {
                    return e;
                }
                let sample = |l: &Loop| l.sample(&l.facets(Tolerance::STANDARD));
                let shapes: Vec<Vec<V2>> = loops.iter().map(sample).collect();
                match outlines_meeting(&shapes) {
                    Ok(at) => Touching.in_sketch(at.unwrap_or(shapes[0][0])),
                    Err(e) => e,
                }
            })?;
        // the loops do not touch, so any point of a loop tells whether all of it lies inside
        // another one. The curves decide that, as a small loop can lie between an arc and its facet
        let mut finder = LoopFinder::new(loops.iter());
        let mut around: Vec<Vec<usize>> = Vec::with_capacity(loops.len());
        for (i, l) in loops.iter().enumerate() {
            let p = l.curves()[0].from_point();
            let mut inside = Vec::new();
            for &mut k in finder.around(p) {
                let k = k as usize;
                step(loops[k].curves().len())?;
                if k != i && loops[k].winds_around(p)? != 0 {
                    inside.push(k);
                }
            }
            around.push(inside);
        }
        let turns: Vec<i32> = shapes
            .iter()
            .map(|p| if polygon_area(p) > 0.0 { 1 } else { -1 })
            .collect();
        let role = |i: usize| {
            let (is_inside, is_outside) = match rule {
                FillRule::EvenOdd => {
                    let is_outline = around[i].len().is_multiple_of(2);
                    (is_outline, !is_outline)
                }
                FillRule::NonZero => {
                    let outside: i32 = around[i].iter().map(|&k| turns[k]).sum();
                    (outside + turns[i] != 0, outside != 0)
                }
            };
            match (is_inside, is_outside) {
                (true, false) => Role::Outline,
                (false, true) => Role::Hole,
                _ => Role::None,
            }
        };
        let roles: Vec<Role> = (0..loops.len()).map(role).collect();
        let mut holes: Vec<Vec<Loop>> = vec![Vec::new(); loops.len()];
        for (i, l) in loops.iter().enumerate() {
            if roles[i] != Role::Hole {
                continue;
            }
            // the outline around a hole is the innermost one, which has the most loops around it.
            // Of two that have as many, the first one counts
            let home = around[i]
                .iter()
                .rev()
                .filter(|&&k| roles[k] == Role::Outline)
                .max_by_key(|&&k| around[k].len());
            let home = *home.ok_or(Unclear.in_sketch(l.curves()[0].from_point()))?;
            holes[home].push(l.clone());
        }
        let profiles: Vec<Profile> = loops
            .iter()
            .zip(holes)
            .zip(&roles)
            .filter(|&(_, &role)| role == Role::Outline)
            .map(|((l, holes), _)| Profile::with_holes(l.clone(), holes))
            .collect::<Result<_, _>>()?;
        if profiles.is_empty() {
            Err(Nothing.into())
        } else {
            Ok(Self { profiles })
        }
    }
}

/// The loops as polygons with `times` the usual facets. Fails with `SelfCrossing` where two of them
/// meet
fn outlines_apart(loops: &[Loop], times: usize) -> Result<Vec<Vec<V2>>, ShapeError> {
    let facets: FacetCounts = loops
        .iter()
        .map(|l| l.finer(&l.facets(Tolerance::STANDARD), times))
        .collect();
    count_points(facets.iter().flatten().copied())?;
    let shapes: Vec<Vec<V2>> = loops
        .iter()
        .zip(&facets)
        .map(|(l, own)| l.sample(own))
        .collect();
    if shapes.iter().any(|points| points.len() < 3) {
        return Err(Degenerate.into());
    }
    if outlines_meeting(&shapes)?.is_some() {
        return Err(SelfCrossing.into());
    }
    Ok(shapes)
}

/// Where a side crosses or touches one of another outline
fn outlines_meeting(shapes: &[Vec<V2>]) -> Result<Option<V2>, ShapeError> {
    /// One side of a sampled outline
    struct OutlineSide {
        from: V2,
        to: V2,
        outline: usize,
    }
    let sides: Vec<OutlineSide> = shapes
        .iter()
        .enumerate()
        .flat_map(|(outline, points)| {
            let next = points.iter().cycle().skip(1);
            points
                .iter()
                .zip(next)
                .map(move |(&from, &to)| OutlineSide { from, to, outline })
        })
        .collect();
    let room = |s: &OutlineSide| {
        let line = Curve::Line {
            from: s.from,
            to: s.to,
        };
        let mut b = line.bounds();
        b = b.with(b.low() - v2(JOIN, JOIN));
        b.with(b.high() + v2(JOIN, JOIN)).flat()
    };
    let tree = BoxTree::new(sides.iter().map(room).collect());
    let (mut stack, mut near) = (Vec::new(), Vec::new());
    for (i, a) in sides.iter().enumerate() {
        near.clear();
        tree.collect(tree.boxes[i], &mut stack, &mut near);
        step(1 + near.len())?;
        for &j in &near {
            let b = &sides[j as usize];
            if a.outline != b.outline && segments_meet(a.from, a.to, b.from, b.to) {
                return Ok(Some(meeting_place((a.from, a.to), (b.from, b.to))));
            }
        }
    }
    Ok(None)
}

/// The place on a side where another one crosses or touches it
fn meeting_place(a: (V2, V2), b: (V2, V2)) -> V2 {
    let (d, e, gap) = (a.1 - a.0, b.1 - b.0, b.0 - a.0);
    let k = d.cross(e);
    let t = if k.abs() > 1e-9 * d.len() * e.len() {
        gap.cross(e) / k
    } else {
        // sides that run along each other have many such places
        (gap.dot(d) / d.dot(d)).max((b.1 - a.0).dot(d) / d.dot(d))
    };
    a.0 + d * t.clamp(0.0, 1.0)
}
