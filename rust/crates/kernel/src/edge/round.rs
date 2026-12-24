//! The surfaces that rounds and chamfers lie on

use crate::edge::cut::EdgeCut;
use crate::edge::work::{ChainWork, EdgeChain};
use crate::plane::{Axis, Direction};
use crate::surface::{Surface, slope_degrees};
use crate::tolerance::LEVEL;
use crate::vector::V3;

impl ChainWork<'_> {
    /// The surface that a round or a chamfer leaves along a chain, as a tool shows it
    ///
    /// Between two flat faces a round is a cylinder, and around a rod on a flat face a torus. A
    /// chamfer is a plane between flat faces and a cone around a circle. Anything else is one free
    /// face
    pub(super) fn surface_along(&self, c: &EdgeChain, cuts: &[EdgeCut]) -> Surface {
        let made = if cuts.iter().all(|cut| cut.radius > 0.0) {
            self.simple_round(c, cuts)
        } else if cuts.iter().all(|cut| cut.radius == 0.0) {
            self.simple_flat(c, cuts)
        } else {
            None
        };
        made.unwrap_or(Surface::Free)
    }

    /// The surfaces on both sides of a chain, if they are the same all along it
    fn walls_along(&self, c: &EdgeChain) -> Option<[Surface; 2]> {
        let s = self.solid;
        let beside = |h| [s.surface_at(h), s.surface_at(s.pair()[h])];
        let [one, other] = beside(c.first());
        let is_even = c.sides.iter().all(|&h| {
            let [a, b] = beside(h);
            a.is_flush_with(one) && b.is_flush_with(other)
        });
        is_even.then_some([one, other])
    }

    /// The plane or cone that a chamfer lies on, if it does
    fn simple_flat(&self, c: &EdgeChain, cuts: &[EdgeCut]) -> Option<Surface> {
        let [one, other] = self.walls_along(c)?;
        let made = if let (Surface::Flat { .. }, Surface::Flat { .. }) = (one, other) {
            let first = cuts.first()?;
            let across = first.right - first.left;
            let normal = across.cross(self.solid.along(c.first())).unit();
            // the tool holds the edge
            let out = if first.left.dot(normal) > 0.0 {
                1.0
            } else {
                -1.0
            };
            Surface::Flat {
                through: first.place(first.left),
                outward: Direction::of_unit(normal * out),
            }
        } else {
            let axis = one.common_axis(other)?;
            // of the places on a circle, those on the facets lie nearer to its axis
            let out = |cut: &EdgeCut| axis.view(cut.at).out;
            let farthest = |a, b| if out(b) > out(a) { b } else { a };
            cone_through(cuts.iter().reduce(farthest)?, axis)?
        };
        let slack = 2.0 * self.tolerance.chord + LEVEL;
        let is_on = |p: V3| made.passes(p, slack);
        cuts.iter()
            .all(|cut| is_on(cut.place(cut.left)) && is_on(cut.place(cut.right)))
            .then_some(made)
    }

    /// The cylinder, torus or sphere that a round lies on, if it does
    fn simple_round(&self, c: &EdgeChain, cuts: &[EdgeCut]) -> Option<Surface> {
        let s = self.solid;
        let first = cuts.first()?;
        let r = first.radius;
        if cuts.iter().any(|cut| cut.radius != r) {
            return None;
        }
        let [one, other] = self.walls_along(c)?;
        let by = -c.turn.sign() * r;
        let made = match (one, other) {
            (Surface::Flat { .. }, Surface::Flat { .. }) => Surface::Cylinder {
                axis: Axis {
                    through: first.middle(),
                    direction: Direction::of_unit(s.along(c.first())),
                },
                radius: r,
                hollow: true,
            },
            (
                Surface::Flat { through, outward },
                Surface::Cylinder {
                    axis,
                    radius,
                    hollow,
                },
            )
            | (
                Surface::Cylinder {
                    axis,
                    radius,
                    hollow,
                },
                Surface::Flat { through, outward },
            ) => ring_round(
                [through + outward.vector() * by, outward.vector()],
                axis,
                if hollow { radius - by } else { radius + by },
                r,
            )?,
            _ => return None,
        };
        // the ball has to run where the surface says
        let slack = 2.0 * self.tolerance.chord + LEVEL;
        cuts.iter()
            .all(|cut| {
                made.height_over(cut.middle())
                    .is_some_and(|over| (over - r).abs() <= slack)
            })
            .then_some(made)
    }
}

/// The round of a ball that runs on a circle around `axis` in a plane square to it, which goes
/// through a point and has a normal
fn ring_round([through, normal]: [V3; 2], axis: Axis, ring: f64, r: f64) -> Option<Surface> {
    let along = axis.direction.vector();
    if along.cross(normal).len() > 1e-9 {
        return None;
    }
    let middle = axis.through + along * (through - axis.through).dot(along);
    Some(if ring <= LEVEL {
        Surface::Sphere {
            center: middle,
            radius: r,
            hollow: true,
        }
    } else {
        Surface::Torus {
            axis: Axis {
                through: middle,
                direction: axis.direction,
            },
            ring_radius: ring,
            tube_radius: r,
            hollow: true,
        }
    })
}

/// The cone around an axis that a chamfer cuts between two circles, as its tool shows it
fn cone_through(cut: &EdgeCut, axis: Axis) -> Option<Surface> {
    let [a, b] = [cut.left, cut.right].map(|p| axis.view(cut.place(p)));
    let (wide, long) = (b.out - a.out, b.along - a.along);
    // a ring or a tube is no cone
    if wide.abs() <= LEVEL || long.abs() <= LEVEL {
        return None;
    }
    let way = axis.direction.vector();
    let cone = |hollow| Surface::Cone {
        axis: Axis {
            through: axis.through + way * (a.along - a.out * long / wide),
            direction: if long / wide > 0.0 {
                axis.direction
            } else {
                axis.direction.reversed()
            },
        },
        degrees: slope_degrees(wide, long),
        hollow,
    };
    // the tool holds the edge
    let over = cone(false).height_over(cut.at)?;
    Some(cone(over > 0.0))
}
