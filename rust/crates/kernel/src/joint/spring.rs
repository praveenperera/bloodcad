//! The part of a joint that gives way as it goes together, and the room that it needs for that

use super::check::{between, gap_of};
use super::latch::Arm;
use super::shape::{bar, boxed, raised};
use super::size::{JOINT_OPEN, lathe};
use super::{JointError, JointFault, JointHalf};
use crate::error::ShapeError;
use crate::path::Loop;
use crate::placement::Placement;
use crate::solid::Solid;
use crate::vector::{V2, v3};

/// How a joint gives way as it goes together
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointBend {
    /// How far what holds moves out of the way in mm, such as the hook of a beam or the rim of a
    /// socket on each side. The prongs of a pin move by this toward each other, each of them
    pub by: f64,
    /// The share by which the material stretches there, by a formula for a straight beam or a thin
    /// ring. Nothing is promised about how often a print takes that
    pub strain: f64,
}

/// A bend by so many mm, or why it stretches by more than `allowed`. Both strains are shares
pub(super) fn bent(by: f64, strain: f64, allowed: f64) -> Result<JointBend, JointError> {
    let is_share = allowed > 0.0 && allowed < 1.0;
    if !is_share {
        Err(JointError::BadSize {
            name: "allowed strain",
        })
    } else if strain > allowed {
        Err(JointError::TooMuchStrain { strain, allowed })
    } else {
        Ok(JointBend { by, strain })
    }
}

/// The least gap in mm that a spring keeps on its way out. Closer than this, the proof would take
/// too many steps
const PASSES: f64 = 0.02;

/// The part of a half that springs aside
#[derive(Clone, Debug)]
pub(super) struct Spring {
    /// The half that it belongs to
    pub(super) half: JointHalf,
    pub(super) shape: SpringShape,
}

/// What a spring looks like, from rest to where it is most bent
#[derive(Clone, Debug)]
pub(super) enum SpringShape {
    Drawn(Drawn),
    /// The arm of a latch
    Arm(Box<Arm>),
}

/// A drawing whose corners move
#[derive(Clone, Debug)]
pub(super) struct Drawn {
    pub(super) rest: Vec<V2>,
    /// The same corners where it is most bent
    pub(super) bent: Vec<V2>,
    pub(super) made: Made,
    /// Up to here along the drawing it does not bend, and your parts may be joined to it
    pub(super) root: f64,
}

/// How a drawing becomes a solid
#[derive(Clone, Copy, Debug)]
pub(super) enum Made {
    /// Pulled up by this height, with its root along x
    Raised(f64),
    /// Drawn as seen from +x, and this wide to both sides, with its root along z
    Standing(f64),
    /// Turned around the z axis, with its root along z
    Turned,
}

impl SpringShape {
    /// Proves that the spring keeps clear of other parts from rest to where it is most bent
    ///
    /// `resting` is the gap that it needs at rest, where parts that print at once may fuse
    pub(super) fn check_room(&self, others: &[&Solid], resting: f64) -> Result<(), JointFault> {
        match self {
            Self::Arm(arm) => arm.check_room(Placement::STILL, others, resting),
            Self::Drawn(drawn) => check_way(drawn.way(), others, resting, |share| drawn.at(share)),
        }
    }
}

impl Drawn {
    /// The spring without its root, when it is this share of its way out
    fn at(&self, share: f64) -> Result<Solid, ShapeError> {
        let ways = self.rest.iter().zip(&self.bent);
        let corners: Vec<V2> = ways.map(|(&p, &q)| p + (q - p) * share).collect();
        let whole = match self.made {
            Made::Raised(high) => raised(Loop::polygon(&corners)?, high)?,
            Made::Standing(half) => bar(Loop::polygon(&corners)?, -half, half)?,
            Made::Turned => lathe(&corners)?,
        };
        let b = whole.bounds();
        let (below, above) = (b.low - v3(1.0, 1.0, 1.0), b.high + v3(1.0, 1.0, 1.0));
        // parts right beside the root do not hold it back
        let from = self.root + JOINT_OPEN;
        let low = match self.made {
            Made::Raised(_) => v3(from, below.y, below.z),
            Made::Standing(_) | Made::Turned => v3(below.x, below.y, from),
        };
        whole.intersect(&boxed(above - low, low)?)
    }

    /// The most mm that any place moves, and a little more
    fn way(&self) -> f64 {
        let ways = self.rest.iter().zip(&self.bent);
        1.1 * ways.map(|(&p, &q)| (q - p).len()).fold(0.0, f64::max)
    }
}

/// Proves that a part keeps clear of others, from share 0 to share 1 of a way on which none of its
/// places moves by more than `way` mm
pub(super) fn check_way(
    way: f64,
    others: &[&Solid],
    resting: f64,
    at: impl Fn(f64) -> Result<Solid, ShapeError>,
) -> Result<(), JointFault> {
    let mut share = 0.0;
    loop {
        let part = at(share)?;
        let least = if share == 0.0 { resting } else { PASSES };
        let mut gap = f64::INFINITY;
        for other in others {
            let to_this = gap_of(&part, other)?;
            if to_this < least {
                return Err(JointFault::SpringBlocked {
                    gap: to_this,
                    place: between(&part, other)?,
                });
            }
            gap = gap.min(to_this);
        }
        if share >= 1.0 {
            return Ok(());
        }
        // no place of the part can cross the gap before that
        share = (share + gap / way).min(1.0);
    }
}

/// The gap that a spring needs at rest to a part that prints with it
pub(super) const RESTING: f64 = JOINT_OPEN - 1e-6;

/// The gap that a spring needs at rest to a part of the other half
pub(super) const PASSING: f64 = PASSES;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::{ORIGIN, v2};

    #[test]
    fn a_thin_wall_between_rest_and_bend_is_found() {
        // a bar that swings down by 3 mm, and a sheet of 0.02 mm halfway below it
        let rest = [v2(0.0, 0.0), v2(20.0, 0.0), v2(20.0, 1.0), v2(0.0, 1.0)];
        let spring = Drawn {
            rest: rest.to_vec(),
            bent: rest.map(|p| p - v2(0.0, 0.15 * p.x)).to_vec(),
            made: Made::Raised(4.0),
            root: 0.0,
        };
        let spring = SpringShape::Drawn(spring);
        let sheet = |y: f64| boxed(v3(2.0, 0.02, 4.0), ORIGIN + v3(17.0, y, 0.0)).unwrap();
        assert_eq!(spring.check_room(&[&sheet(-3.1)], 0.2), Ok(()));
        for y in [-1.5, -2.3] {
            let found = spring.check_room(&[&sheet(y)], 0.2);
            assert!(matches!(found, Err(JointFault::SpringBlocked { gap, .. }) if gap < 0.02));
        }
        // and one that would print into it
        let found = spring.check_room(&[&sheet(-0.1)], 0.2);
        let Err(JointFault::SpringBlocked { gap, place }) = found else {
            panic!("{found:?}")
        };
        assert!((gap - 0.08).abs() < 1e-9, "{gap}");
        // the underside of the bar is at y = 0
        assert!((place.y + 0.04).abs() < 1e-9, "{place:?}");
    }

    #[test]
    fn a_sheet_is_in_the_way_just_when_the_bar_comes_down_to_it() {
        // the underside of the bar is at y = -bend x once it is out, so a sheet below it is hit by the
        // corner that is farthest from the root
        let mut seen = [0; 2];
        for k in 0..240 {
            let pick =
                |of: u32, low: f64, high: f64| low + (high - low) * f64::from(k * of % 239) / 238.0;
            let (bend, end) = (pick(7, 0.02, 0.3), pick(31, 6.0, 23.0));
            let (depth, thick) = (pick(101, 0.3, 4.0), pick(53, 0.02, 1.0));
            let rest = [v2(0.0, 0.0), v2(20.0, 0.0), v2(20.0, 1.0), v2(0.0, 1.0)];
            let spring = SpringShape::Drawn(Drawn {
                rest: rest.to_vec(),
                bent: rest.map(|p| p - v2(0.0, bend * p.x)).to_vec(),
                made: Made::Raised(4.0),
                root: 0.0,
            });
            let sheet = boxed(v3(4.0, thick, 4.0), v3(end - 4.0, -depth - thick, 0.0)).unwrap();
            let reach = bend * end.min(20.0);
            // the gap is square to the slope, and between is what the least gap leaves open
            let least = PASSES * (1.0 + bend * bend).sqrt();
            let found = spring.check_room(&[&sheet], 0.2);
            if reach > depth {
                assert!(
                    matches!(found, Err(JointFault::SpringBlocked { .. })),
                    "{k}: {reach} to {depth}, {thick} thick"
                );
                seen[0] += 1;
            } else if reach + least < depth {
                assert_eq!(found, Ok(()), "{k}: {reach} to {depth}");
                seen[1] += 1;
            }
        }
        assert!(seen[0] > 80 && seen[1] > 80, "{seen:?}");
    }

    #[test]
    fn only_the_root_may_be_joined_to_other_parts() {
        let rest = [v2(0.0, 0.0), v2(20.0, 0.0), v2(20.0, 1.0), v2(0.0, 1.0)];
        let spring = Drawn {
            rest: rest.to_vec(),
            bent: rest.map(|p| p - v2(0.0, 0.1 * p.x)).to_vec(),
            made: Made::Standing(2.0),
            root: 0.5,
        };
        let spring = SpringShape::Drawn(spring);
        let base = |high: f64| boxed(v3(6.0, 30.0, high), v3(-3.0, -5.0, 0.0)).unwrap();
        assert_eq!(spring.check_room(&[&base(0.4)], 0.2), Ok(()));
        // this one holds the bar above its root
        let found = spring.check_room(&[&base(2.0)], 0.2);
        assert!(matches!(
            found,
            Err(JointFault::SpringBlocked { gap: 0.0, .. })
        ));
    }
}
