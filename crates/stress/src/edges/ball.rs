//! Rounds between two solids, against the balls that roll along both of them

use feruscad_kernel::{Id, Nearby, Solid, Tolerance, V3};
use rayon::prelude::*;

use super::way::BallWay;
use super::{CaseError, EdgeCase, EdgeWork};

/// How often a ball is moved until it touches both solids
const STEPS: usize = 16;
/// How far a ball may be off a point of its round to lead the search from another one, in mm
const LEADS: f64 = 0.01;

/// Two solids that meet in an inward edge
#[derive(Clone, Debug)]
pub struct Crotch {
    /// What stands there, for a report
    pub name: String,
    /// The one below
    pub ground: Solid,
    /// The one that stands on it or leans against it
    pub stem: Solid,
    /// A place on each edge between them that gets a round
    pub places: Vec<V3>,
    /// How a ball rolls along both, where it is known
    pub way: Option<BallWay>,
}

impl Crotch {
    /// All inward edges where two solids meet
    pub fn between(name: String, ground: Solid, stem: Solid) -> Result<Self, CaseError> {
        let s = ground.union(&stem)?;
        let places = s
            .topology()?
            .edges()
            .iter()
            .filter(|e| !e.is_convex() && e.angle() > 1.0)
            .map(|e| {
                let row = e.points();
                let k = row.len() / 2;
                (row[k - 1] + row[k]) * 0.5
            })
            .collect();
        Ok(Self {
            name,
            ground,
            stem,
            places,
            way: None,
        })
    }

    /// Both joined, with the work to do on their edges
    pub fn case(&self, radius: f64) -> Result<EdgeCase, CaseError> {
        Ok(EdgeCase {
            name: format!("{} radius {radius}", self.name),
            solid: self.ground.union(&self.stem)?,
            places: self.places.clone(),
            work: EdgeWork::Round(radius),
        })
    }

    /// How far a round is off what a ball leaves that rolls along both solids, in mm
    ///
    /// Finds the ball that touches both at each point of the round. The point has to lie on that
    /// ball, and in none of all the others. Tells also how many points there are
    pub fn off_the_ball(&self, made: &Solid, radius: f64) -> (f64, usize) {
        let walls = [self.ground.nearby(), self.stem.nearby()];
        let mut round: Vec<(V3, V3)> = outward(made)
            .into_par_iter()
            .filter(|(p, _)| {
                // points at the rim of the round lie on one of the solids and tell nothing
                let gap = |w: &Nearby<'_>| w.nearest(*p).distance_to(*p);
                walls.iter().map(gap).fold(f64::INFINITY, f64::min) >= 0.02 + 0.002 * radius
            })
            .map(|(p, out)| {
                (
                    p,
                    ball_closest_to(&walls, radius, p, p + out.unit() * radius),
                )
            })
            .collect();
        let off = |&(p, center): &(V3, V3)| {
            let off = (center.distance_to(p) - radius).abs();
            // a search that ended nowhere must not pass for a good one
            if off.is_nan() { f64::INFINITY } else { off }
        };
        // the normal beside narrow triangles leads some searches astray, and the ball of the closest
        // good point does not
        let good: Vec<(V3, V3)> = round.iter().filter(|b| off(b) < LEADS).copied().collect();
        round
            .par_iter_mut()
            .filter(|b| off(b) >= LEADS)
            .for_each(|(p, center)| {
                let near = |a: &&(V3, V3), b: &&(V3, V3)| {
                    a.0.distance_to(*p).total_cmp(&b.0.distance_to(*p))
                };
                let start = good.iter().min_by(near).map_or(*center, |g| g.1);
                *center = ball_closest_to(&walls, radius, *p, start);
            });
        let worst = round
            .par_iter()
            .map(|b| {
                let least = round
                    .iter()
                    .map(|other| other.1.distance_to(b.0))
                    .fold(f64::INFINITY, f64::min);
                off(b).max(radius - least)
            })
            .reduce(|| 0.0, f64::max);
        (worst, round.len())
    }

    /// The case with a round in facets of this size
    pub fn rounded(&self, radius: f64, tolerance: Tolerance) -> Result<Solid, CaseError> {
        self.case(radius)?.made_to(tolerance)
    }
}

/// Each point of a solid with the sum of the directions of the triangles around it
fn outward(s: &Solid) -> Vec<(V3, V3)> {
    let mut out: Vec<(V3, V3)> = s.points().iter().map(|&p| (p, V3::default())).collect();
    for (h, c) in s.corners().numbered() {
        let sum = &mut out[c.row()].1;
        *sum = *sum + s.normal(h.triangle()).unit();
    }
    out
}

/// The center of the ball that touches both walls and comes closest to `p`, looked for from `start`
fn ball_closest_to(walls: &[Nearby<'_>; 2], radius: f64, p: V3, start: V3) -> V3 {
    let mut c = start;
    for _ in 0..STEPS {
        let [a, b] = walls.each_ref().map(|w| c - w.nearest(c));
        let (x, y) = (a.unit(), b.unit());
        let along = x.dot(y);
        let (short, other) = (radius - a.len(), radius - b.len());
        // the least step that brings both distances to the radius
        let square = (1.0 - along * along).max(1e-6);
        c = c + x * ((short - along * other) / square) + y * ((other - along * short) / square);
        // of all balls the one that is closest, which left this point
        let way = x.cross(y).unit();
        c = c + way * (p - c).dot(way);
    }
    c
}
