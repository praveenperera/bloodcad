//! Drawings on a ball, cut out of a shell by a cone from its center

use std::f64::consts::PI;

use super::error::{DetailError, DetailErrorKind, Room};
use super::stretch::half_chord;
use crate::affine::Affine;
use crate::curve::blend;
use crate::error::ShapeError;
use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Table};
use crate::path::Path;
use crate::plane::{Direction, Plane};
use crate::profile::Profile;
use crate::region::Region;
use crate::skin::ball::Ball;
use crate::skin::{LEAST_RADIUS, Span};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::{Soup, revolve};
use crate::tolerance::{MOST_DRAWN, Tolerance};
use crate::trig::{acos, cos, sin_cos, tan};
use crate::vector::{V2, v2};

/// How far around a ball a drawing may reach from its place, in radians
///
/// A circle there is 1.25 times shorter than the one of the drawing, the `MOST_STRETCH` of a
/// projection
const MOST_REACH: f64 = 1.131;

/// The largest angle between two facets of the shell, in radians
const SHELL_STEP: f64 = 0.15;

/// How far the shell goes on beyond the drawing, on top of one facet, in radians
const SHELL_EDGE: f64 = 0.02;

impl Ball {
    /// Refuses a drawing that reaches too far around the ball
    pub(crate) fn check_reach(&self, points: &[V2]) -> Result<(), DetailError> {
        let most = MOST_REACH * self.radius;
        for &p in points {
            let is_near = p.len() <= most;
            if !is_near {
                let found = points.iter().fold(0.0_f64, |far, p| far.max(p.len()));
                let edge = self.over(p * (most / p.len()), 0.0);
                let room = Room::Reach { found, most };
                return Err(DetailErrorKind::TooSteep.at(edge).with_room(room));
            }
        }
        Ok(())
    }

    /// Adds the points between `p` and `q` that the great circles between them need to follow the
    /// side
    ///
    /// A straight line of the drawing that does not go through the place is no great circle
    fn follow(&self, p: V2, q: V2, chord: f64, out: &mut Vec<V2>) -> Result<(), DetailError> {
        let normal = self.direction(p).cross(self.direction(q));
        let mut off = 0.0_f64;
        if normal.len() > 1e-12 {
            for share in [0.25, 0.5, 0.75] {
                off = off.max(self.direction(blend(p, q, share)).dot(normal.unit()).abs());
            }
        }
        if off * self.radius > chord {
            let middle = blend(p, q, 0.5);
            self.follow(p, middle, chord, out)?;
            out.push(middle);
            if out.len() > MOST_DRAWN {
                return Err(DetailErrorKind::TooFine.into());
            }
            self.follow(middle, q, chord, out)?;
        }
        Ok(())
    }

    /// Where the direction of a point of the drawing meets the plane at the distance 1 from the
    /// center
    fn on_plane(&self, p: V2) -> V2 {
        let far = p.len();
        if far < 1e-12 {
            p
        } else {
            p * (tan(far / self.radius) / far)
        }
    }

    /// A drawing as a cone from the center, between two planes square to the direction of the place
    ///
    /// The planes lie at `from` and `to` from the center, `from` on the side of the material. A
    /// great circle is a straight line on both
    fn cone_of(
        &self,
        drawing: &Profile,
        [from, to]: [f64; 2],
        tolerance: Tolerance,
    ) -> Result<Solid, DetailError> {
        let facets = drawing.facets(tolerance);
        let flat = drawing.region_with(&facets)?;
        let mut loops = Vec::new();
        // the edge of the drawing that each point starts a side of
        let mut edges: Vec<Vec<usize>> = Vec::new();
        let mut first = 0;
        for (ring, facets) in flat.loops().iter().zip(&facets) {
            self.check_reach(ring)?;
            let mut seen = Vec::with_capacity(ring.len());
            let mut own = Vec::with_capacity(ring.len());
            let mut sides = ring.iter().zip(ring.iter().cycle().skip(1));
            for (e, &count) in facets.iter().enumerate() {
                for (&p, &q) in sides.by_ref().take(count) {
                    seen.push(p);
                    self.follow(p, q, tolerance.chord, &mut seen)?;
                    own.resize(seen.len(), first + e);
                }
            }
            first += facets.len();
            loops.push(seen.iter().map(|&p| self.on_plane(p)).collect());
            edges.push(own);
        }
        let drawn = Region::new(loops)?;
        let count = drawn.point_count();
        let mut soup = Soup::default();
        for far in [from, to] {
            for p in drawn.loops().iter().flatten() {
                let way = self.out + self.right * p.x + self.up * p.y;
                soup.points.push(self.center + way * far);
            }
        }
        let above = |p: PointId| PointId::new(count + p.row());
        let cap = drawn.triangles()?;
        soup.begin(Surface::Free);
        for &[a, b, c] in &cap {
            soup.triangle([c, b, a]);
        }
        soup.begin(Surface::Free);
        for t in cap {
            soup.triangle(t.map(above));
        }
        let mut start = 0;
        for edges in &edges {
            let n = edges.len();
            for i in 0..n {
                if i == 0 || edges[i] != edges[i - 1] {
                    soup.begin(Surface::Free);
                }
                let (p, q) = (PointId::new(start + i), PointId::new(start + (i + 1) % n));
                soup.quad([p, q, above(q), above(p)]);
            }
            start += n;
        }
        Ok(soup.into_solid()?)
    }

    /// The space between two balls around the same center, a little farther around the place than
    /// `reach`
    fn shell(&self, radii: Span, reach: f64, tolerance: Tolerance) -> Result<Solid, ShapeError> {
        let Span {
            low: inner,
            high: outer,
        } = radii;
        // the chords along both directions add up
        let step = (2.0 * acos((1.0 - tolerance.chord / 2.0 / outer).max(-1.0)))
            .min(tolerance.step)
            .min(SHELL_STEP);
        let end = reach + step + SHELL_EDGE;
        let (s, c) = sin_cos(end);
        let mut edge = Path::start(v2(outer * c, -outer * s))?;
        edge.arc_through(v2(outer, 0.0), v2(outer * c, outer * s))?
            .line_to(v2(inner * c, inner * s))?
            .arc_through(v2(inner, 0.0), v2(inner * c, -inner * s))?;
        let finer = Tolerance {
            chord: half_chord(tolerance),
            step,
        };
        let patch = revolve(&Profile::new(edge.close()?)?, 2.0 * end * 180.0 / PI, finer)?;
        let start = self.out * c - self.up.cross(self.out) * s;
        let plane = Plane::new(
            self.center,
            Direction::new(start)?,
            Direction::of_unit(self.up),
        )?;
        patch.moved(Affine::onto(plane))
    }
}

/// One drawing as a solid between two heights over the surface
pub(super) fn wrap(
    ball: &Ball,
    drawing: &Profile,
    heights: Span,
    tolerance: Tolerance,
) -> Result<Solid, DetailError> {
    let [foot, top] = heights.ends().map(|h| ball.radius + ball.side * h);
    let radii = Span {
        low: foot.min(top),
        high: foot.max(top),
    };
    let has_room = radii.low > LEAST_RADIUS;
    if !has_room {
        let place = ball.center + ball.out * ball.radius;
        return Err(DetailErrorKind::TooDeep.at(place));
    }
    // the planes stay clear of the shell, whose facets lie a little inside of the balls
    let (near, far) = (0.9 * radii.low * cos(MOST_REACH), 1.01 * radii.high);
    let is_out = ball.side > 0.0;
    let planes = if is_out { [near, far] } else { [far, near] };
    let cone = ball.cone_of(drawing, planes, tolerance)?;
    let reach = drawing.region(tolerance)?.loops()[0]
        .iter()
        .fold(0.0_f64, |reach, p| reach.max(p.len() / ball.radius));
    let shell = ball.shell(radii, reach, tolerance)?;
    let part = shell.intersect(&cone)?;
    // the shell has its outer ball at the first wall and its inner one at the third
    let (outer, inner) = (FaceNumber::wall(0), FaceNumber::wall(2));
    let mut kept = if is_out {
        vec![inner, outer]
    } else {
        vec![outer, inner]
    };
    let walls: Table<FaceNumber, ()> = Table::filled(cone.face_count(), ());
    kept.extend(walls.ids().skip(2).map(|f| f.behind(&shell)));
    let faces = part.faces().renumbered(&kept);
    Ok(part.with_faces(faces))
}
