//! The arm of a latch, at rest and at any place on its way out

use std::f64::consts::PI;

use super::super::JointFault;
use super::super::bend::{Bend, in_pieces};
use super::super::shape::{bar, boxed, raised};
use super::super::size::{JOINT_EIGHTH, JOINT_FACET, JOINT_SLANT, JOINT_WALL};
use super::super::spring::check_way;
use super::{INTO, SnapLatchSpec};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::path::{Loop, Path};
use crate::placement::Placement;
use crate::profile::Profile;
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::trig::{acos, atan, cos, sin};
use crate::vector::{ORIGIN, V2, v2, v3};

/// How far the corners of an arm may reach out between two steps of its sweep in mm, which is a tenth
/// of the least clearance
const CORNER: f64 = 0.005;

/// What the arm looks like, at rest and at any place on its way out
#[derive(Clone, Debug)]
pub(in super::super) struct Arm {
    pub(super) spec: SnapLatchSpec,
    pub(super) top: f64,
    /// The top of the foot
    rim: f64,
    slack: f64,
    corners: Vec<V2>,
}

/// How round the corner between arm and wall is. The gap may be too narrow for all of it
struct RootCorner {
    /// Where the arm starts to be straight
    start: f64,
    /// How far the corner reaches toward the wall
    rise: f64,
    /// The angle that it turns through
    turn: f64,
}

impl SnapLatchSpec {
    fn corner(&self) -> RootCorner {
        let round = self.thickness / 2.0;
        let turn = acos(((round - self.gap) / round).max(0.0));
        RootCorner {
            start: round * sin(turn),
            rise: round * (1.0 - cos(turn)),
            turn,
        }
    }

    /// The outline of the arm from above, as in `snap_fit`: along x with the box toward +y, from
    /// y = 0 to its thickness
    fn corners(&self) -> Result<Vec<V2>, ShapeError> {
        let (t, foot, round) = (self.thickness, 2.0 * self.thickness, self.thickness / 2.0);
        let RootCorner { start, rise, turn } = self.corner();
        let (flare, end) = (self.length + self.nose, self.end());
        let mut p = Path::start(v2(-foot, 0.0))?;
        // both sides of the tab lean by 45 degrees and stay as far apart as those of the arm
        for q in [
            v2(flare - t * JOINT_EIGHTH, 0.0),
            v2(end - t / JOINT_SLANT, t - self.tab - t / JOINT_SLANT),
            v2(end, t - self.tab),
            v2(flare, t),
            v2(start, t),
        ] {
            p.line_to(q)?;
        }
        let middle = v2(
            start - round * sin(turn / 2.0),
            t + round * (1.0 - cos(turn / 2.0)),
        );
        p.arc_through(middle, v2(0.0, t + rise))?
            .line_to(v2(0.0, t + self.gap + INTO))?
            .line_to(v2(-foot, t + self.gap + INTO))?;
        let region = Profile::new(p.close()?)?.region(Tolerance::STANDARD)?;
        Ok(region.loops()[0].clone())
    }
}

impl Arm {
    pub(super) fn new(
        spec: SnapLatchSpec,
        top: f64,
        rim: f64,
        slack: f64,
    ) -> Result<Self, ShapeError> {
        Ok(Self {
            spec,
            top,
            rim,
            slack,
            corners: spec.corners()?,
        })
    }

    fn bend(&self, out: f64, to: f64) -> Bend {
        Bend {
            long: self.spec.length,
            to,
            down: out,
            middle: self.spec.thickness / 2.0,
        }
    }

    /// The arm without its nose, for a push at `to` mm from the wall that gets the nose `out` mm away
    /// from where it is at rest
    fn bar(&self, out: f64, to: f64) -> Result<Solid, ShapeError> {
        let (t, gap, long) = (self.spec.thickness, self.spec.gap, self.spec.length);
        let outline = if out == 0.0 {
            Loop::polygon(&self.corners)?
        } else {
            let bend = self.bend(out, to);
            let bent = in_pieces(&self.corners, long / 40.0);
            let bent: Vec<V2> = bent.into_iter().map(|q| bend.at(q)).collect();
            Loop::polygon(&bent)?
        };
        let whole = raised(outline, self.top)?.moved(Affine::shift(v3(0.0, -gap - t, 0.0)))?;
        // above the wall, the foot keeps clear of the lid
        let open = boxed(
            v3(2.0 * t + long, gap + 2.0, self.top),
            v3(-2.0 * t - 1.0, -gap, self.rim),
        )?;
        whole.cut(&open)
    }

    /// The arm with its nose
    pub(super) fn with_nose(&self, out: f64, to: f64) -> Result<Solid, ShapeError> {
        let spec = &self.spec;
        let (t, gap, long) = (spec.thickness, spec.gap, spec.length);
        // the nose starts inside the arm, and a slope of 45 degrees carries it up to the edge of the
        // lid
        let (inside, under) = (-gap - t / 2.0, spec.height + spec.clearance);
        let slope = under + self.slack - gap;
        let outline = Loop::polygon(&[
            v2(inside, slope),
            v2(-gap, slope),
            v2(-self.slack, under),
            v2(spec.grip, under),
            v2(spec.grip, under + JOINT_WALL / 2.0),
            v2(-gap, self.top),
            v2(inside, self.top),
        ])?;
        let nose = bar(outline, long, long + spec.nose)?;
        let own = self.bar(out, to)?;
        if out == 0.0 {
            return own.union(&nose);
        }
        // the nose keeps the direction that the arm has at its near end. Behind there the arm bends
        // away from the lid a little more
        let pivot = v3(long, inside, 0.0);
        let tilt = 3.0 * out * (2.0 * to - long) / (long * (3.0 * to - long));
        let lean = Affine::shift(ORIGIN - pivot)
            .then(Affine::turn_z(-atan(tilt) * 180.0 / PI))
            .then(Affine::shift(pivot + v3(0.0, -out, 0.0)));
        own.union(&nose.moved(lean)?)
    }

    /// The two pushes that leave out nothing between them: at the nose, where the lid pushes, and at
    /// the end of the tab. The arm bows out most for the first, and its tab goes out farthest for the
    /// last
    pub(super) fn pushes(&self) -> [f64; 2] {
        [self.spec.length, self.spec.end()]
    }

    /// Every place that the arm gets to, without its nose
    ///
    /// The steps are shorter than the arm is thick, so nothing between two of them is left out but
    /// what the corners at its end reach past the straight line from one step to the next
    pub(super) fn swept(&self) -> Result<Solid, ShapeError> {
        let out = self.spec.out();
        // a corner on an arc of this radius rises over a chord by its square / 8 radii
        let step = (8.0 * self.spec.length * CORNER).sqrt();
        let step = step.min(self.spec.thickness / 2.0);
        let mut all = self.bar(0.0, self.spec.length)?;
        for to in self.pushes() {
            let steps = (self.way(out, to) / step).ceil();
            for k in 1..=steps as usize {
                all = all.union(&self.bar(out * k as f64 / steps, to)?)?;
            }
        }
        Ok(all)
    }

    /// All of the arm that has to stay clear of the box, which is everything but its foot and the
    /// round corner beside that
    fn free(&self, out: f64, to: f64) -> Result<Solid, ShapeError> {
        let RootCorner { start, .. } = self.spec.corner();
        let end = self.spec.end();
        let beyond = boxed(
            v3(end + 1.0, 100.0 + 2.0 * end, self.top + 2.0),
            v3(start + JOINT_FACET, -50.0 - 2.0 * end, -1.0),
        )?;
        self.with_nose(out, to)?.intersect(&beyond)
    }

    /// Proves that the arm at a place meets nothing on its way out: neither as the lid pushes the nose
    /// aside, nor as a finger pulls behind the nose, at the end of the tab or anywhere between
    pub(in super::super) fn check_room(
        &self,
        place: Placement,
        others: &[&Solid],
        resting: f64,
    ) -> Result<(), JointFault> {
        let out = self.spec.out();
        for to in self.pushes() {
            check_way(self.way(out, to), others, resting, |share| {
                self.free(share * out, to)?.moved(place.map())
            })?;
        }
        Ok(())
    }

    /// The most mm that any place of the arm moves until its nose is `out` mm away, and a little more
    fn way(&self, out: f64, to: f64) -> f64 {
        let bend = self.bend(out, to);
        let ways = self.corners.iter().map(|&q| (bend.at(q) - q).len());
        1.1 * ways.fold(out, f64::max)
    }
}
