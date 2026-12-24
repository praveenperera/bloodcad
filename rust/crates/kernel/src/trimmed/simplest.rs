//! Splines that are really a plane, a cylinder, a cone, a ball or a ring

use std::f64::consts::PI;

use super::knots::Mix;
use super::surface::{SurfacePlace, SurfaceSpline, TrimmedSurface};
use crate::REACH;
use crate::plane::{Axis, Direction};
use crate::shown::{FIT_POINTS, Round, ball_through, circle_around};
use crate::surface::Surface;
use crate::trig::asin;
use crate::vector::{ORIGIN, V3};

/// A spline whose places are all this close to a plain surface is one, in mm. Files that round to
/// four decimals miss it by about half of this. Between the places it can be a little farther away,
/// but not more than 0.0002
const PLAIN: f64 = 1.5e-4;
/// And only from this close a fit gets there
const CLOSE: f64 = 0.05;
/// And its direction differs from that of the plain one by less than this, as one minus the cosine
const LEAN: f64 = 1e-6;

/// Places all over a spline, row by row, with the direction of u cross v at each. That is none
/// where a side is one point
struct Grid {
    points: Vec<V3>,
    ways: Vec<Option<V3>>,
    rows: usize,
    wide: usize,
}

impl SurfaceSpline {
    /// The spline as a face takes it: a plain surface with its sizes if it is one, as many programs
    /// write every face as a spline
    ///
    /// `outward` means that u cross v points away from the material
    pub fn simplest(self, outward: bool) -> TrimmedSurface {
        let [us, vs] = self.stops();
        let places = self.places(&us, &vs);
        let grid = Grid {
            points: places.iter().map(|s| s.at).collect(),
            ways: places.iter().map(|&s| self.direction(s)).collect(),
            rows: us.len(),
            wide: vs.len(),
        };
        let found = grid.ideas().into_iter().find_map(|idea| {
            let (whole, along) = grid.fitted(idea)?;
            self.follows(whole).then_some((whole, along))
        });
        match found {
            Some((whole, along)) if along == outward => TrimmedSurface::Plain(whole),
            Some((whole, _)) => TrimmedSurface::Plain(whole.flipped()),
            None => TrimmedSurface::Spline {
                spline: self,
                outward,
            },
        }
    }

    /// Whether the spline is this plain surface everywhere
    ///
    /// The way from a plain surface is a polynomial of twice the degree, so it is zero if it is zero
    /// at one more place than that
    fn follows(&self, plain: Surface) -> bool {
        let looks = |k: &super::knots::Knots| -> Vec<Mix> {
            let stops = k.parted(2 * k.degree());
            stops.into_iter().map(|t| k.mix(t)).collect()
        };
        let row = looks(self.v());
        looks(self.u())
            .iter()
            .all(|own| row.iter().all(|r| self.is_on(self.mixed(own, r), plain)))
    }

    fn is_on(&self, s: SurfacePlace, plain: Surface) -> bool {
        // a place that is no number is not on it
        let is_near = plain.distance(s.at) <= PLAIN;
        let ways = self.direction(s).zip(plain.outward_beside(s.at));
        is_near && ways.is_none_or(|(n, m)| n.dot(m.vector()).abs() >= 1.0 - LEAN)
    }
}

impl Grid {
    /// The plain surface near an idea that all places lie on, and whether u cross v points out of it
    fn fitted(&self, idea: Surface) -> Option<(Surface, bool)> {
        if self.points.iter().any(|&q| idea.distance(q) > CLOSE) {
            return None;
        }
        let whole = match Round::new(idea) {
            Some(round) => round
                .fitted_to(&self.points, FIT_POINTS, Some(PLAIN))?
                .surface(),
            None => idea,
        };
        if !self.points.iter().all(|&q| whole.distance(q) <= PLAIN) {
            return None;
        }
        let mut sum = 0.0;
        // one that goes over the same places again on its way back has no side
        let (mut is_out, mut is_in) = (false, false);
        for (&p, way) in self.points.iter().zip(&self.ways) {
            let Some((n, way)) = whole.outward_beside(p).zip(*way) else {
                continue;
            };
            let same = n.vector().dot(way);
            // a bent surface can go through a few places of another one, but not along it
            if same.abs() < 1.0 - LEAN {
                return None;
            }
            is_out |= same > 0.5;
            is_in |= same < -0.5;
            sum += same;
        }
        (!(is_out && is_in)).then_some((whole, sum > 0.0))
    }

    /// The plain surfaces that a few of the places lie on
    fn ideas(&self) -> Vec<Surface> {
        let mut out = Vec::new();
        let ways = self.points.iter().zip(&self.ways);
        let good: Vec<(V3, V3)> = ways.filter_map(|(&p, way)| Some((p, (*way)?))).collect();
        let Some(&(at_a, a)) = good.first() else {
            return out;
        };
        // three directions as different as they get
        let (mut at_b, mut b) = (at_a, a);
        for &(p, way) in &good {
            if way.dot(a) < b.dot(a) {
                (at_b, b) = (p, way);
            }
        }
        let first = b - a;
        if first.len() < 0.01 {
            out.extend(self.plane());
        }
        if first.len() < 1e-4 {
            return out;
        }
        let (mut at_c, mut c) = (at_a, a);
        for &(p, way) in &good {
            if first.cross(way - a).len() > first.cross(c - a).len() {
                (at_c, c) = (p, way);
            }
        }
        if let Some((center, radius)) = ball_through(&self.points)
            && radius < REACH
        {
            out.push(Surface::Sphere {
                center,
                radius,
                hollow: false,
            });
        }
        // the directions along a cylinder or a cone lie on a circle around its axis
        if let Ok(direction) = Direction::new(first.cross(c - a)) {
            let z = direction.vector();
            let lean = a.dot(z);
            let away = at_b - at_a;
            let across = away - z * away.dot(z);
            let radius = across.len() / first.len();
            // rounded numbers make a cylinder lean a little, and a cone that hardly leans is told
            // apart by its places
            if lean.abs() < 1e-3 && radius > 0.0 && radius < REACH {
                let side = if across.dot(first) > 0.0 {
                    -radius
                } else {
                    radius
                };
                out.push(Surface::Cylinder {
                    axis: Axis {
                        through: at_a + a * side,
                        direction,
                    },
                    radius,
                    hollow: false,
                });
            }
            // the tip lies in every plane that touches the side
            let whole = a.dot(b.cross(c));
            let leans = lean.abs() > 1e-6 && lean.abs() < 1.0 - 1e-9;
            if whole.abs() > 1e-9 && leans {
                let tip = (b.cross(c) * a.dot(at_a)
                    + c.cross(a) * b.dot(at_b)
                    + a.cross(b) * c.dot(at_c))
                    * (1.0 / whole);
                let is_up = (at_a - tip).dot(z) > 0.0;
                if tip.is_in_reach() {
                    out.push(Surface::Cone {
                        axis: Axis {
                            through: tip,
                            direction: if is_up {
                                direction
                            } else {
                                direction.reversed()
                            },
                        },
                        degrees: asin(lean.abs()) * 180.0 / PI,
                        hollow: false,
                    });
                }
            }
        }
        out.extend(
            [false, true]
                .into_iter()
                .filter_map(|along| self.ring(along)),
        );
        out
    }

    /// The plane through three places far apart. They tell it better than the direction at one of
    /// them does, as numbers are rounded
    fn plane(&self) -> Option<Surface> {
        let through = self.points[0];
        let (mut a, mut b) = (ORIGIN, ORIGIN);
        for &p in &self.points {
            if p.distance_to(through) > a.len() {
                a = p - through;
            }
        }
        for &p in &self.points {
            if a.cross(p - through).len() > a.cross(b).len() {
                b = p - through;
            }
        }
        let outward = Direction::new(a.cross(b)).ok()?;
        Some(Surface::Flat { through, outward })
    }

    /// The ring whose tube three rows of places go around, or three columns
    fn ring(&self, along: bool) -> Option<Surface> {
        let (n, m) = if along {
            (self.wide, self.rows)
        } else {
            (self.rows, self.wide)
        };
        if n < 3 || m < 3 {
            return None;
        }
        // a whole turn ends where it starts, so the last ones lie a little before the end
        let thirds = |n: usize| [0, n / 3, 2 * n / 3];
        let mut tube_radius = 0.0;
        let mut middles = [ORIGIN; 3];
        for (middle, i) in middles.iter_mut().zip(thirds(n)) {
            let [a, b, c] = thirds(m).map(|j| {
                let (row, place) = if along { (j, i) } else { (i, j) };
                self.points[row * self.wide + place]
            });
            *middle = circle_around(a, b, c)?.through;
            tube_radius = middle.distance_to(a);
        }
        let [a, b, c] = middles;
        let axis = circle_around(a, b, c)?;
        let ring_radius = axis.through.distance_to(a);
        // a tube that goes through its own axis is there only in part
        (ring_radius < REACH && tube_radius < ring_radius).then_some(Surface::Torus {
            axis,
            ring_radius,
            tube_radius,
            hollow: false,
        })
    }
}
