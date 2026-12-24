//! Whether the facets of a surface prove it, or could mean something else too

use std::collections::HashSet;
use std::f64::consts::{PI, TAU};

use super::grow::Growth;
use super::net::{FACET_CORNERS, Net, PatchId};
use super::round::Round;
use super::{SLACK, Sureness};
use crate::ids::PointId;
use crate::order::by_size;
use crate::plane::Axis;
use crate::surface::Surface;
use crate::topology::angle_between;
use crate::trig::{acos, atan2, cos, sin_cos_degrees};
use crate::vector::V3;

/// What the facets of a surface prove
#[derive(Clone, Copy)]
pub(super) struct Proof {
    pub(super) sureness: Sureness,
    /// The degrees that they cover around the axis
    pub(super) around: f64,
    /// The degrees that they cover across the tube of a ring
    pub(super) across: f64,
    /// Many rows in both directions, which no other shape can copy
    pub(super) solid: bool,
}

/// A surface with the facets that prove it
#[derive(Clone)]
pub(super) struct Claim {
    pub(super) growth: Growth,
    pub(super) proof: Proof,
}

/// The places around an axis where facets of a round surface meet
struct Stations {
    count: usize,
    /// The usual angle from one to the next, in radians
    step: f64,
    /// Whether they go all around
    closed: bool,
    /// The angle that the facets between them cover, in radians
    covered: f64,
    /// Whether all steps are about the same
    even: bool,
}

impl Stations {
    /// `width` is the angle over one facet. Angles are in radians
    ///
    /// A cut through facets leaves single corners anywhere. A row of a net has many, so a place with
    /// far fewer than the others does not count
    fn new(mut angles: Vec<f64>, width: f64) -> Self {
        struct Place {
            at: f64,
            corners: usize,
        }
        angles.sort_by(by_size);
        let mut places: Vec<Place> = Vec::new();
        for at in angles {
            match places.last_mut() {
                Some(last) if at - last.at < 0.3 * width => last.corners += 1,
                _ => places.push(Place { at, corners: 1 }),
            }
        }
        // the first and the last one can be one place
        if let [first, .., last] = places.as_mut_slice()
            && first.at + TAU - last.at < 0.3 * width
        {
            first.corners += last.corners;
            places.pop();
        }
        let most = places.iter().map(|p| p.corners).max().unwrap_or(0);
        places.retain(|p| 4 * p.corners >= most);
        let n = places.len();
        let gap = |i: usize| match places.get(i + 1) {
            Some(next) => next.at - places[i].at,
            None => places[0].at + TAU - places[i].at,
        };
        let mut inner: Vec<f64> = (0..n).map(gap).filter(|&g| g < 1.7 * width).collect();
        inner.sort_by(by_size);
        Self {
            count: n,
            step: inner.get(inner.len() / 2).copied().unwrap_or(width),
            closed: inner.len() == n,
            covered: inner.iter().fold(0.0, |sum, g| sum + g),
            even: matches!((inner.first(), inner.last()), (Some(a), Some(b)) if *b <= 1.3 * a),
        }
    }

    /// The degrees that the facets cover
    fn degrees(&self) -> f64 {
        (self.covered * (180.0 / PI)).min(360.0)
    }

    /// How deep the covered arc of a circle bulges
    fn bulge(&self, radius: f64) -> f64 {
        radius * (1.0 - cos((self.covered / 2.0).min(PI)))
    }
}

/// The angle that a chord spans whose middle lies `sag` under a circle
fn facet_angle(sag: f64, radius: f64) -> f64 {
    2.0 * acos((1.0 - sag / radius).clamp(-1.0, 1.0))
}

fn sure_if(is_sure: bool) -> Sureness {
    if is_sure {
        Sureness::Sure
    } else {
        Sureness::Likely
    }
}

impl Net<'_> {
    /// How sure the facets make a surface. `None` when they prove nothing
    pub(super) fn proof(&self, g: &Growth) -> Option<Proof> {
        // rounding can bend a few slivers of a rough file into anything
        if self.is_rough() && g.members.len() < 6 {
            return None;
        }
        match g.surface.surface() {
            Surface::Cylinder { axis, .. } => self.proof_of_strip(g, axis, None),
            Surface::Cone { axis, degrees, .. } => self.proof_of_strip(g, axis, Some(degrees)),
            Surface::Torus {
                axis, ring_radius, ..
            } => self.proof_of_ring(g, axis, ring_radius),
            Surface::Sphere { .. } => self.proof_of_ball(g),
            Surface::Flat { .. }
            | Surface::Turned { .. }
            | Surface::Free
            | Surface::Unknown { .. } => None,
        }
    }

    /// The proof of a cylinder, or of a cone with half the angle at its tip in degrees
    fn proof_of_strip(&self, g: &Growth, axis: Axis, lean: Option<f64>) -> Option<Proof> {
        let (x, y) = axis.direction.sides();
        let (mut out, mut least) = (0f64, f64::INFINITY);
        let mut angles = Vec::new();
        for p in self.points_on(g.surface, &g.members, SLACK * self.noise) {
            let at = axis.view(p);
            // no direction leads from the axis to the tip of a cone
            if lean.is_some() && at.out <= SLACK * self.noise {
                least = 0.0;
                continue;
            }
            out = out.max(at.out);
            least = least.min(at.out);
            angles.push(atan2(at.way.dot(y), at.way.dot(x)));
        }
        // a cone that rounding could have made of a cylinder
        if lean.is_some() && out - least <= 8.0 * self.noise {
            return None;
        }
        let width = lean.map_or_else(
            || facet_angle(g.sag, out),
            |degrees| self.cone_facet_angle(g, axis, degrees),
        );
        let seen = Stations::new(angles, width);
        let ends = self.smooth_ends(g);
        let is_fine = seen.step <= self.fine;
        let is_sure = if seen.closed {
            if seen.count < 9 && !is_fine {
                return None;
            }
            is_fine
        } else {
            // a blunt cone turns less than its facets go around
            let turn = seen.covered * lean.map_or(1.0, |degrees| sin_cos_degrees(degrees).1);
            if seen.count < 3 || seen.count == 3 && ends < 2 || turn < 0.08 {
                return None;
            }
            let is_long = seen.count >= 9 && turn > 0.17;
            let is_wide = seen.count >= 5 || seen.count == 4 && ends > 0;
            is_fine && (is_long || turn > 0.35 && is_wide)
        };
        let is_doubtful = !seen.even || ends == 0 && seen.covered < 0.17;
        if !is_sure && is_doubtful || seen.bulge(out) < 30.0 * self.noise {
            return None;
        }
        Some(Proof {
            sureness: sure_if(is_sure),
            around: seen.degrees(),
            across: 0.0,
            solid: false,
        })
    }

    /// The angle around the axis that the deepest facet of a cone spans
    ///
    /// Its middle lies under the slanted side, so it is deeper across the axis, and the circle there is
    /// narrower than the rim, for a facet that ends in the tip by a third
    fn cone_facet_angle(&self, g: &Growth, axis: Axis, degrees: f64) -> f64 {
        let cos = sin_cos_degrees(degrees).1;
        let angles = g.members.iter().map(|&i| {
            let middle = self.patches[i].middle;
            let deep = g.surface.off(middle) / cos;
            facet_angle(deep, axis.view(middle).out + deep)
        });
        angles.fold(0.0, f64::max)
    }

    fn proof_of_ring(&self, g: &Growth, axis: Axis, ring_radius: f64) -> Option<Proof> {
        let (x, y) = axis.direction.sides();
        let (mut around, mut along) = (Vec::new(), Vec::new());
        for p in self.points_on(g.surface, &g.members, SLACK * self.noise) {
            let at = axis.view(p);
            around.push(atan2(at.way.dot(y), at.way.dot(x)));
            along.push(atan2(at.along, at.out - ring_radius));
        }
        let ring = Stations::new(around, self.facet_width(g, |p| axis.view(p).way));
        // the sag does not tell this width, since the two curves of a ring cancel out on its inner
        // side
        let width = self.facet_width(g, |p| {
            let at = axis.view(p);
            (at.way * (at.out - ring_radius) + axis.direction.vector() * at.along).unit()
        });
        let tube = Stations::new(along, width.min(0.7));
        let ends = self.smooth_ends(g);
        if ring.count < 4
            || tube.count < 3
            || tube.count == 3 && ends < 2
            || tube.count > 3 && tube.covered < 0.2
            || ring.bulge(ring_radius) < 30.0 * self.noise
        {
            return None;
        }
        let is_sure = ring.count >= 5 && (tube.count >= 5 || tube.count == 4 && ends > 0);
        Some(Proof {
            sureness: sure_if(is_sure),
            around: ring.degrees(),
            across: tube.degrees(),
            solid: ring.count >= 6 && tube.count >= 6 && ring.covered > 0.6 && tube.covered > 0.6,
        })
    }

    fn proof_of_ball(&self, g: &Growth) -> Option<Proof> {
        let count = g.members.len();
        if count < 8 {
            return None;
        }
        let first = self.patches[g.members[0]].normal;
        let turns = g
            .members
            .iter()
            .map(|&i| angle_between(self.patches[i].normal, first));
        let wide = turns.fold(0.0, f64::max);
        if wide < 0.17 {
            return None;
        }
        // a corner with a ring of facets around it lies on a ball with that ring too
        let inner = self.inner_corners(g);
        (inner >= 2).then(|| Proof {
            sureness: sure_if(count >= 24 && wide > 0.35 && inner > 2),
            around: 360.0,
            across: 0.0,
            solid: count >= 40 && wide > 0.6,
        })
    }

    /// The number of corners with nothing but whole facets of a surface around them
    ///
    /// Any two circles around one axis lie on a ball, so the strip of facets between them proves none.
    /// It has no such corner, and neither has the flat lid that can close it
    fn inner_corners(&self, g: &Growth) -> usize {
        let is_whole = |i: PatchId| {
            self.patches[i].points.len() <= FACET_CORNERS
                && self
                    .corners(i)
                    .all(|p| g.surface.off(p) <= SLACK * self.noise)
        };
        let whole: Vec<PatchId> = g.members.iter().copied().filter(|&i| is_whole(i)).collect();
        let inside: HashSet<PatchId> = whole.iter().copied().collect();
        // corners on the border are out, and each of the others counts once
        let mut seen: HashSet<PointId> = HashSet::new();
        for &i in &g.members {
            for (_, _, other) in self.beyond(i) {
                if !inside.contains(&other) {
                    seen.extend(&self.patches[other].points);
                }
            }
        }
        let corners = whole.iter().flat_map(|&i| &self.patches[i].points);
        corners.filter(|&&v| seen.insert(v)).count()
    }

    /// The widest angle that one facet spans, where `way` tells the direction of a point as seen from
    /// the axis or the tube
    fn facet_width(&self, g: &Growth, way: impl Fn(V3) -> V3) -> f64 {
        let mut most = 0f64;
        for &i in &g.members {
            let at = way(self.patches[i].middle);
            for p in self.corners(i) {
                most = most.max(angle_between(at, way(p)));
            }
        }
        2.0 * most
    }

    /// At how many ends the surface runs smoothly into a wider flat face, up to two
    fn smooth_ends(&self, g: &Growth) -> usize {
        let inside: HashSet<PatchId> = g.members.iter().copied().collect();
        let mut found: Vec<V3> = Vec::new();
        for &i in &g.members {
            for (_, bend, other) in self.beyond(i) {
                if inside.contains(&other) || bend.turn > self.turn {
                    continue;
                }
                let gap = g.surface.gap(bend.from);
                if gap.off.abs() > 3.0 * self.noise {
                    continue;
                }
                let normal = self.patches[other].normal;
                let slack = 0.01 + 8.0 * self.noise / bend.len().max(1e-9);
                if angle_between(g.surface.turned_out(gap.way), normal) > slack
                    || found.iter().any(|&n| angle_between(n, normal) < 0.1)
                {
                    continue;
                }
                found.push(normal);
                if found.len() == 2 {
                    return 2;
                }
            }
        }
        found.len()
    }

    /// Whether a surface with these numbers and patches proves itself
    pub(super) fn claimed(&self, growth: Growth) -> Option<Claim> {
        let proof = self.proof(&growth)?;
        Some(Claim { growth, proof })
    }
}

impl Round {
    /// Whether it is a cylinder or a cone, which every step of a curved shape can look like
    pub(super) fn is_strip(self) -> bool {
        self.strip_axis().is_some()
    }

    pub(super) fn is_cone(self) -> bool {
        matches!(self.surface(), Surface::Cone { .. })
    }
}
