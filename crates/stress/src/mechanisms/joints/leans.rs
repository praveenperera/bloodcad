//! Ball joints with posts beside the socket and a head on the stem, which touch at some lean and
//! some turn of the stem or never
//!
//! The judge puts the parts into many places and goes downhill from the nearest ones. So it knows a
//! place where they are as near as it says, and the check of the joint must not promise more

use feruscad_kernel::{
    Affine, BoxPosition, Joint, JointFault, JointHalf, JointLean, JointSwing, ShapeError, Solid,
    block, v3,
};

use super::JointKind;
use super::digest::verdict;
use crate::dice::Dice;
use crate::mechanisms::MechanismVerdict;

/// Rounding may take so much off a gap, in mm
const SLACK: f64 = 1e-4;

/// The check tells the least gap to within this, in mm
const EXACT: f64 = 0.0011;

/// Places of the stem from which the judge starts
const LOOKS: usize = 90;

/// So many of the nearest ones are followed downhill
const FOLLOWED: usize = 3;

pub(in super::super) struct LeanCase {
    joint: Joint,
    looks: Vec<JointLean>,
}

/// Turned around the axis of the socket, which is that of the stem too
fn around(s: &Solid, degrees: f64) -> Result<Solid, ShapeError> {
    s.moved(Affine::turn_z(degrees))
}

impl LeanCase {
    pub(in super::super) fn new(seed: u64) -> Result<Self, String> {
        let bare = (0..100).find_map(|k| JointKind::Balls.make(seed + k * 1_000_003).ok());
        let mut joint = bare.ok_or("no ball joint in 100 tries")?.joint;
        let d = &mut Dice::new(seed ^ 0x6c65_616e);
        let swing = *joint.swing().ok_or("a ball that does not swing")?;
        let own = |e: ShapeError| e.to_string();
        let outer = swing.middle.z;
        let stem = joint.second().bounds().high.z;
        // as far as the end of the stem gets from the middle of the ball
        let far = swing.place.map().origin.z + stem - outer;
        for _ in 0..d.row(3) {
            let side = d.between(0.0, 360.0);
            let wide = far * d.between(0.05, 0.5);
            let away = (outer * 1.5).max(far * d.between(0.5, 1.7));
            let low = outer * 0.12;
            let foot = block(
                v3(away + wide, wide, low),
                BoxPosition::Corner(v3(0.0, -wide / 2.0, 0.0)),
            );
            let high = outer + far * d.between(-0.3, 1.5);
            let post = block(
                v3(wide, wide, high),
                BoxPosition::Corner(v3(away, -wide / 2.0, 0.0)),
            );
            let own_part = foot.and_then(|f| f.union(&post?)).map_err(own)?;
            let there = around(&own_part, side).map_err(own)?;
            joint = joint.join(JointHalf::First, &there).map_err(own)?;
        }
        if !d.one_in(5) {
            let size = v3(d.tiny(-1.2, 0.2), d.tiny(-1.2, 0.2), d.tiny(-1.2, 0.0)) * far;
            // the axis of the stem goes through it, but seldom through its middle
            let off = v3(
                d.between(-0.45, 0.45) * size.x,
                d.between(-0.45, 0.45) * size.y,
                size.z / 2.0 - 0.1,
            );
            let head = block(size, BoxPosition::Center(off + v3(0.0, 0.0, stem)));
            let head = head.and_then(|h| around(&h, d.between(0.0, 360.0)));
            joint = joint
                .join(JointHalf::Second, &head.map_err(own)?)
                .map_err(own)?;
        }
        let looks = (0..LOOKS).map(|_| JointLean {
            lean: [swing.most, d.between(0.0, swing.most)][d.row(2)],
            toward: d.between(0.0, 360.0),
            turned: d.between(0.0, 360.0),
        });
        Ok(Self {
            looks: looks.collect(),
            joint,
        })
    }

    fn gap(&self, swing: &JointSwing, at: JointLean) -> Result<f64, ShapeError> {
        let there = self.joint.second().moved(swing.at(at).map())?;
        Ok(self.joint.first().gap_to(&there)?.unwrap_or(0.0))
    }

    /// The nearest place that the judge finds
    fn nearest(&self, swing: &JointSwing) -> Result<(f64, JointLean), ShapeError> {
        let mut found = Vec::new();
        for &at in &self.looks {
            found.push((self.gap(swing, at)?, at));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(FOLLOWED);
        for (gap, at) in &mut found {
            let mut step = 12.0;
            while step > 0.05 && *gap > 0.0 {
                let mut is_nearer = false;
                for (lean, toward, turned) in [
                    (step, 0.0, 0.0),
                    (-step, 0.0, 0.0),
                    (0.0, step, 0.0),
                    (0.0, -step, 0.0),
                    (0.0, 0.0, step),
                    (0.0, 0.0, -step),
                ] {
                    let next = JointLean {
                        lean: (at.lean + lean).clamp(0.0, swing.most),
                        toward: at.toward + toward,
                        turned: at.turned + turned,
                    };
                    let near = self.gap(swing, next)?;
                    if near < *gap {
                        (*gap, *at) = (near, next);
                        is_nearer = true;
                    }
                }
                if !is_nearer {
                    step /= 3.0;
                }
            }
        }
        let first = found[0];
        let nearer = |a: (f64, JointLean), b: (f64, JointLean)| if b.0 < a.0 { b } else { a };
        Ok(found.into_iter().fold(first, nearer))
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let Some(swing) = self.joint.swing() else {
            v.faults.push("nothing swings".into());
            return v;
        };
        let told = match self.joint.check() {
            Ok(()) => None,
            Err(JointFault::SwingJams { at, gap, .. }) => Some((at, gap)),
            // its parts are in the way of something else before
            Err(e) => {
                v.refused = Some(e.to_string());
                return v;
            }
        };
        let least = self.joint.clearance();
        let (found, there) = match self.nearest(swing) {
            Ok(found) => found,
            Err(e) => {
                v.faults.push(e.to_string());
                return v;
            }
        };
        let Some((at, gap)) = told else {
            v.check(found >= least - SLACK, || {
                format!("the check passes, and the gap is {found} at {there:?}")
            });
            return v;
        };
        let real = self.gap(swing, at).unwrap_or(f64::INFINITY);
        v.check((real - gap).abs() <= EXACT, || {
            format!("the gap at {at:?} is {real} and not {gap}")
        });
        v.check((0.0..=swing.most + 1e-9).contains(&at.lean), || {
            format!("the stem does not lean by {}", at.lean)
        });
        v.check(found >= gap - EXACT, || {
            format!("the gap is {found} at {there:?}, and {gap} was told as the least")
        });
        v
    }

    pub(in super::super) fn digest(&self) -> String {
        verdict(&self.joint)
    }
}
