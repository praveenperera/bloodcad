//! The surface that a round lies on

use crate::edge::cut::EdgeCut;
use crate::edge::work::{ChainWork, EdgeChain};
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::vector::V3;

impl ChainWork<'_> {
    /// The surface of the round that a ball leaves on its way along a chain, as a tool shows it.
    /// `None` for the flat of a chamfer
    ///
    /// Between two flat faces it is a cylinder, and around a rod on a flat face a torus. Any other
    /// round is one free face
    pub(super) fn round_along(&self, c: &EdgeChain, cuts: &[EdgeCut]) -> Option<Surface> {
        cuts.iter()
            .all(|cut| cut.radius > 0.0)
            .then(|| self.simple_round(c, cuts).unwrap_or(Surface::Free))
    }

    /// The cylinder, torus or sphere that a round lies on, if it does
    fn simple_round(&self, c: &EdgeChain, cuts: &[EdgeCut]) -> Option<Surface> {
        let s = self.solid;
        let first = cuts.first()?;
        let r = first.radius;
        if cuts.iter().any(|cut| cut.radius != r) {
            return None;
        }
        let beside = |h| [s.surface_at(h), s.surface_at(s.pair()[h])];
        let [one, other] = beside(c.first());
        let is_even = c.sides.iter().all(|&h| {
            let [a, b] = beside(h);
            a.is_flush_with(one) && b.is_flush_with(other)
        });
        if !is_even {
            return None;
        }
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
