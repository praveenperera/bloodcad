//! Edges, faces and walls at a place

use std::f64::consts::PI;

use super::asked::{EdgeShape, Limit, TURN_WITHIN, Target};
use super::found::Finding;
use super::shape::{SPECK, Shape};
use crate::mesh::Triangle;
use crate::point::Point;
use crate::text::{brief, spot};
use crate::trig::{atan2, sin_cos};

/// An angle may miss what is asked by this many degrees, with a little for rounding
const TURN_NEAR: f64 = TURN_WITHIN + 1e-3;

/// The angle between two directions, in degrees
fn apart(a: Point, b: Point) -> f64 {
    atan2(a.cross(b).len(), a.dot(b)) * 180.0 / PI
}

/// How far a direction is off, where flat pieces of a curved face may be turned against the curve by `bend`
fn off_beside(off: f64, bend: impl Fn() -> f64) -> f64 {
    if off > TURN_NEAR && off < 15.0 {
        (off - bend()).max(0.0)
    } else {
        off
    }
}

/// How a rounded or beveled corner runs on one side of its middle
#[derive(Clone, Copy)]
enum Corner {
    Round(f64),
    Bevel(f64),
}

impl Corner {
    /// Places that have to be on the surface: `d` leads from the corner into the material, and `side` along the faces.
    /// `half` is half of the angle between them
    fn places(self, p: Point, d: Point, side: Point, half: f64) -> [Point; 3] {
        let (sin, cos) = sin_cos(half);
        match self {
            Self::Round(r) => {
                let middle = p.along(d, r / sin);
                let on = |part: f64| {
                    let (x, y) = sin_cos(part * (PI / 2.0 - half));
                    middle.along(d, -r * y).along(side, r * x)
                };
                let end = p
                    .along(d, 1.05 * r / sin * cos * cos)
                    .along(side, 1.05 * r * cos);
                [on(0.45), on(0.85), end]
            }
            Self::Bevel(c) => {
                let on = |part: f64| p.along(d, c * cos).along(side, part * c * sin);
                [
                    on(0.45),
                    on(0.9),
                    p.along(d, 1.05 * c * cos).along(side, 1.05 * c * sin),
                ]
            }
        }
    }
}

impl Shape<'_> {
    /// How a corner between two faces ends
    pub(super) fn edge(&self, shape: EdgeShape, angle: f64, p: Point, within: f64) -> Finding {
        let near = within + SPECK;
        let n = self.nearest(p);
        let half = angle * PI / 360.0;
        let (sin, cos) = sin_cos(half);
        let there = format!("at {}", spot(p));
        let measured = || {
            // how far the surface is from the corner tells the size of both shapes
            let how = if n.far < 0.02 {
                "is sharp".to_owned()
            } else {
                let (far, round, bevel) = (
                    brief(n.far),
                    brief(n.far / (1.0 / sin - 1.0)),
                    brief(n.far / cos),
                );
                format!(
                    "has its surface {far} mm away, as with a radius of {round} or a bevel of {bevel}"
                )
            };
            Finding::Wrong(format!("the edge {there} {how}"))
        };
        let (wish, corner) = match shape {
            EdgeShape::Round(r) => (r * (1.0 / sin - 1.0), Some(Corner::Round(r))),
            EdgeShape::Bevel(c) => (c * cos, Some(Corner::Bevel(c))),
            EdgeShape::Sharp => (0.0, None),
        };
        if (n.far - wish).abs() > near {
            return measured();
        }
        let Some(corner) = corner else {
            return self.corner(angle, p, near);
        };
        if n.far < 1e-6 {
            return measured();
        }
        // the direction of the edge is the one along which everything lies where it should
        let d = (n.at - p).unit();
        let (e, g) = (d.across(), d.cross(d.across()));
        let mut best = (f64::INFINITY, p);
        for k in 0..36 {
            let (a, b) = sin_cos(f64::from(k) * PI / 36.0);
            let side = (e * b).along(g, a);
            let mut worst = (0.0, p);
            for q in [side, -side]
                .into_iter()
                .flat_map(|side| corner.places(p, d, side, half))
            {
                let far = self.nearest(q).far;
                if far > worst.0 {
                    worst = (far, q);
                }
            }
            if worst.0 < best.0 {
                best = worst;
            }
        }
        if best.0 <= near {
            return Finding::Right(format!("{there}, {} mm inside of the corner", brief(n.far)));
        }
        Finding::Wrong(format!(
            "the edge {there} has another shape. The surface should go through {}, and is {} mm away there",
            spot(best.1),
            brief(best.0)
        ))
    }

    /// Whether two faces meet at a place with this angle between them. A flat or evenly curved face has no edge there
    fn corner(&self, angle: f64, p: Point, near: f64) -> Finding {
        let there = format!("at {}", spot(p));
        let faces: Vec<Triangle> = self
            .around(p, near)
            .into_iter()
            .filter(|f| f.height() > 0.0)
            .collect();
        let mut sharpest: f64 = 180.0;
        let mut nearest = f64::INFINITY;
        for (i, a) in faces.iter().enumerate() {
            for b in &faces[i + 1..] {
                let between = 180.0 - apart(a.normal(), b.normal());
                sharpest = sharpest.min(between);
                let off = off_beside((between - angle).abs(), || self.bend(a) + self.bend(b));
                nearest = nearest.min(off);
            }
        }
        if nearest <= TURN_NEAR {
            return Finding::Right(there);
        }
        Finding::Wrong(if sharpest > 150.0 {
            format!("there is no edge {there}, the surface goes on without a corner")
        } else {
            format!(
                "the faces {there} meet at {} degrees, not {}",
                brief(sharpest),
                brief(angle)
            )
        })
    }

    /// Whether the surface goes through a place, and faces the right way
    pub(super) fn face(&self, t: &Target, within: f64) -> Finding {
        let n = self.nearest(t.at);
        let there = spot(t.at);
        if n.far > within + SPECK {
            let (far, at) = (brief(n.far), spot(n.at));
            return Finding::Wrong(format!(
                "no surface at {there}. The nearest is {far} mm away, at {at}"
            ));
        }
        let Some(way) = t.facing else {
            return Finding::Right(format!("at {there}, {} mm off", brief(n.far)));
        };
        let mut best = (180.0, n.out);
        for f in self.around(t.at, within + SPECK) {
            let Some(out) = f.unit_normal() else { continue };
            let off = off_beside(apart(out, way), || self.bend(&f));
            if off < best.0 {
                best = (off, out);
            }
        }
        let facing = spot(best.1);
        if best.0 <= TURN_NEAR {
            return Finding::Right(format!("at {there}, facing {facing}"));
        }
        Finding::Wrong(format!(
            "the surface at {there} faces {facing}, which is {} degrees off",
            brief(best.0)
        ))
    }

    /// How far a flat piece of a curved face may be turned against the curve. Next to a flat face, only much narrower
    /// pieces bend
    fn bend(&self, f: &Triangle) -> f64 {
        let mut most: f64 = 0.0;
        for s in &self.solids {
            s.tree.search(
                |b| f.bounds.meets(*b),
                |_, t| {
                    let shares =
                        t.at.iter()
                            .flat_map(|p| f.at.iter().filter(|q| p.key() == q.key()))
                            .count();
                    if shares != 2 || t.height() < f.height() / 3.0 || t.height() == 0.0 {
                        return;
                    }
                    let bend = apart(t.normal(), f.normal());
                    if bend < 20.0 {
                        most = most.max(0.6 * bend);
                    }
                },
            );
        }
        most
    }

    /// The thickness of the material at a place, straight across from the nearest surface
    pub(super) fn wall(&self, thick: Limit, p: Point) -> Finding {
        let there = spot(p);
        let n = self.nearest(p);
        if !self.holds(p) {
            let (far, at) = (brief(n.far), spot(n.at));
            return Finding::Wrong(format!(
                "there is no material at {there}. The nearest begins {far} mm away, at {at}"
            ));
        }
        let way = if n.far > 1e-3 {
            (p - n.at).unit()
        } else {
            -n.out
        };
        let from = p.along(way, 2.0 * SPECK);
        let own = self.material(from, way);
        let Some(m) = own.iter().find(|m| m.from <= SPECK && m.to >= -SPECK) else {
            return Finding::Wrong(format!("no wall can be measured at {there}"));
        };
        let ends = [m.from, m.to].map(|x| spot(from.along(way, x)));
        let said = format!(
            "{} mm at {there}, from {} to {}",
            brief(m.long()),
            ends[0],
            ends[1]
        );
        if thick.holds(m.long()) {
            Finding::Right(said)
        } else {
            Finding::Wrong(format!("the wall is {said}"))
        }
    }
}
