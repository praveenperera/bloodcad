//! What the judge of finished files says about joints
//!
//! It shares no code with the kernel. It measures the parts as they print and the gap between them
//! in place, and goes along every way that the joint promises to be free or closed

use std::fmt::Write as _;

use feruscad_kernel::{Joint, JointFault, JointHalf, JointTravel, MotionError, ShapeError, Solid};

use super::digest::with_own_part;
use super::{JointKind, Made};
use crate::judge::{Filed, in_file};
use crate::mechanisms::MechanismVerdict;
use crate::mechanisms::gears::{Move, Placed};

/// How much closer than told the parts may be for the judge, in mm. It proves a gap on a way up to
/// 0.01 mm
const SLACK: f64 = 1e-3;

/// How much further than told the judge goes to find a contact, in mm. Where a corner meets a side,
/// the ball that it looks for fits only a little later
const LATER: f64 = 0.15;

/// The share of the gap of a thread that the judge proves for the whole way in. It looks for all of the
/// gap at places along that way
const THREAD_PROVEN: f64 = 0.5;

/// How far around the place of a contact that is told the judge has to find it, in degrees or mm
const AROUND: f64 = 0.5;

pub(in super::super) fn judge_joint(kind: JointKind, seed: u64) -> MechanismVerdict {
    let mut v = MechanismVerdict::default();
    match kind.make(seed) {
        Ok(made) => judge_parts(&mut v, &made),
        Err(e) => v.refused = Some(e.to_string()),
    }
    v
}

/// The parts print without support, and are as far apart in place as told
fn judge_parts(v: &mut MechanismVerdict, made: &Made) {
    let j = &made.joint;
    let extra = j.extra().filter(|_| !made.is_extra_bought);
    let extra = extra.map(|e| &e.solid);
    let printed: Vec<_> = [("first", j.first()), ("second", j.second())]
        .into_iter()
        .chain(extra.map(|e| ("extra", e)))
        .collect();
    let mut facts = String::new();
    for (name, _) in &printed {
        let _ = writeln!(facts, "part {name}\nbodies 1\nbed min 1");
        // slopes of 45 degrees print, and small holes are bridged
        let _ = writeln!(facts, "overhang max {} angle 45.5", made.roofs + 1e-3);
    }
    let parts: Vec<_> = printed.iter().map(|(name, s)| (*name, &***s)).collect();
    Placed::of(&parts).hold(v, &facts);
    let bent = j.forced().into_iter();
    let bent = bent.flat_map(|f| [("bent first", &*f.first), ("bent second", &*f.second)]);
    for (name, s) in parts.iter().copied().chain(bent) {
        judge_file(v, name, s);
    }
    for (name, s) in &parts {
        let low = s.bounds().low.z;
        v.check(low.abs() < 1e-9, || format!("{name} starts at {low}"));
    }
    if let Some(f) = j.forced() {
        let bent = Placed::of(&[("first", &f.first), ("second", &f.second)]);
        bent.hold(v, "part first, second\nbodies 1\n");
    }
    // what melts or presses itself in is not apart
    if j.forced().is_some() && j.bend().is_none() {
        return;
    }
    match j.second().moved(j.place().map()) {
        Ok(second) => {
            let placed = Placed::of(&[("first", j.first()), ("second", &second)]);
            placed.hold(
                v,
                &format!("gap first second min {}\n", j.clearance() - SLACK),
            );
        }
        Err(e) => v.check(false, || e.to_string()),
    }
}

/// The file of a part is closed, and no surface crosses or touches itself
fn judge_file(v: &mut MechanismVerdict, name: &str, s: &Solid) {
    let wrong = match in_file(s) {
        Filed::Sound => None,
        Filed::TouchesItself => Some("touches itself".into()),
        Filed::TooThin => Some("is too thin for a file".into()),
        Filed::Wrong(faults) => Some(format!("is wrong: {faults:?}")),
    };
    let is_sound = wrong.is_none();
    v.check(is_sound, || format!("{name} {}", wrong.unwrap_or_default()));
}

/// A way of a part beside others that stay
struct Way<'a> {
    going: &'a Solid,
    t: &'a JointTravel,
    others: Vec<(&'a str, &'a Solid)>,
}

impl Way<'_> {
    /// The parts where the way starts, and the move over a part of it
    fn over(&self, from: f64, to: f64) -> Result<(Placed, Move), ShapeError> {
        let start = self.going.moved(self.t.at(from).map())?;
        let mut parts = self.others.clone();
        parts.push(("moving", &start));
        let way = Move::of("moving", &self.t.moves, to - from);
        let way = way.expect("the axes of joints do not lean");
        Ok((Placed::of(&parts), way))
    }

    /// The whole way is free, with this gap
    fn is_free(&self, v: &mut MechanismVerdict, gap: f64) {
        let least = (gap - SLACK).max(0.0);
        match self.over(self.t.from, self.t.to) {
            // the flanks of a thread stay beside each other for several turns, and the judge has to
            // look at the more places the closer they are to what it proves
            Ok((parts, way)) if self.t.moves.len() > 1 && least > 0.0 => {
                parts.clone().keep_at_places(v, &way, least);
                parts.are_free(v, &[&way], THREAD_PROVEN * gap);
            }
            Ok((parts, way)) => parts.are_free(v, &[&way], least),
            Err(e) => v.check(false, || e.to_string()),
        }
    }

    /// Somewhere on a part of the way, the parts come closer than the gap. For a gap below 0, they
    /// are in each other
    fn is_closed(&self, v: &mut MechanismVerdict, gap: f64, from: f64, to: f64) {
        let (parts, way) = match self.over(from, to) {
            Ok(over) => over,
            Err(e) => return v.check(false, || e.to_string()),
        };
        // the judge lets 0.01 mm pass
        let least = gap + 0.0101;
        let keep = if least > 0.0 {
            format!(" min {least}")
        } else {
            String::new()
        };
        match parts.measure(&format!("free {}{keep}\n", way.written(1.0))) {
            Ok(told) if !told.untold.is_empty() => v.refused = Some(told.told),
            Ok(told) => v.check(!told.holds(), || {
                format!("nothing is in the way from {from} to {to}: {}", told.told)
            }),
            Err(e) => v.check(false, || e),
        }
    }
}

/// The verdict of the check of a joint as it is, and with a bar or a cut of its own
pub(in super::super) fn judge_checked(kind: JointKind, seed: u64) -> MechanismVerdict {
    let mut v = MechanismVerdict::default();
    let made = match kind.make(seed) {
        Ok(made) => made,
        Err(e) => {
            v.refused = Some(e.to_string());
            return v;
        }
    };
    judge_verdict(&mut v, &made.joint);
    match with_own_part(&made.joint, seed) {
        Ok(own) => judge_verdict(&mut v, &own),
        Err(e) => v.refused = Some(e.to_string()),
    }
    v
}

fn judge_verdict(v: &mut MechanismVerdict, j: &Joint) {
    let extra = j.extra().map(|e| e.solid.moved(e.place.map()));
    let extra = match extra.transpose() {
        Ok(extra) => extra,
        Err(e) => return v.check(false, || e.to_string()),
    };
    let extra = extra.as_ref();
    match j.check() {
        Ok(()) => judge_promise(v, j, extra),
        Err(JointFault::Blocked { step, .. }) if step < j.way_in().len() => {
            let (first, second, gap) = going_in(j);
            let t = &j.way_in()[step];
            let way = Way {
                going: second,
                t,
                others: vec![("first", first)],
            };
            way.is_closed(v, gap, t.from, t.to);
        }
        // the arm of a latch is everywhere on its way at once there, which no file shows
        Err(JointFault::Jams { value, .. }) if std::ptr::eq(&**j.pulled(), &**j.first()) => {
            let t = j.travel().expect("a joint that jams moves");
            let (low, high) = (t.from.min(t.to), t.from.max(t.to));
            let from = (value - AROUND).max(low);
            let way = Way {
                going: j.second(),
                t,
                others: around(j.first(), extra),
            };
            way.is_closed(v, j.clearance(), from, (value + AROUND).min(high));
        }
        // another family judges where these stand
        Err(e @ (JointFault::SwingJams { .. } | JointFault::SwingUnclear { .. })) => {
            v.refused = Some(e.to_string());
        }
        Err(JointFault::InPieces { half }) => {
            let count = j.half(half).bodies().expect("nobody stops it").len();
            let name = if half == JointHalf::First {
                "first"
            } else {
                "second"
            };
            Placed::of(&[(name, j.half(half))]).hold(v, &format!("part {name}\nbodies {count}\n"));
        }
        Err(JointFault::Slips { hold }) => {
            let way = Way {
                going: j.second(),
                t: &pull(j, hold),
                others: around(j.first(), extra),
            };
            way.is_free(v, 0.0);
        }
        Err(JointFault::Motion(e @ MotionError::Unproven { .. })) => {
            v.refused = Some(e.to_string())
        }
        Err(JointFault::Motion(e)) => v.check(false, || e.to_string()),
        // no file shows what these are about
        Err(e) => v.refused = Some(e.to_string()),
    }
}

/// The halves on their way in, and the gap that they keep there
fn going_in(j: &Joint) -> (&Solid, &Solid, f64) {
    match j.forced() {
        Some(f) => (&f.first, &f.second, 0.0),
        None => (j.pulled(), j.second(), j.clearance()),
    }
}

/// The way along which a hold stops the second half
fn pull(j: &Joint, hold: usize) -> JointTravel {
    let h = j.holds()[hold];
    JointTravel {
        place: j.place(),
        from: 0.0,
        to: h.play,
        moves: vec![feruscad_kernel::PartMove::Slide {
            along: h.along,
            ratio: 1.0,
        }],
    }
}

/// The parts that the second half can meet once it is in place
fn around<'a>(first: &'a Solid, extra: Option<&'a Solid>) -> Vec<(&'a str, &'a Solid)> {
    let first = [("first", first)].into_iter();
    first.chain(extra.map(|e| ("extra", e))).collect()
}

/// All ways that a good joint promises
fn judge_promise(v: &mut MechanismVerdict, j: &Joint, extra: Option<&Solid>) {
    let (first, second, gap) = going_in(j);
    for t in j.way_in() {
        let way = Way {
            going: second,
            t,
            others: vec![("first", first)],
        };
        way.is_free(v, gap);
    }
    // two of all swings, as a file tells about one way at a time
    let swings = j.swing().map(|s| [-90.0, 0.0].map(|side| s.toward(side)));
    for t in j.travel().into_iter().chain(swings.iter().flatten()) {
        let way = Way {
            going: j.second(),
            t,
            others: around(j.pulled(), extra),
        };
        way.is_free(v, j.clearance());
    }
    if let Some(e) = j.extra()
        && let Some(t) = &e.way_in
    {
        // it may cut its thread into the first half, or press itself in there
        let other = j.second().moved(j.place().map());
        match other {
            Ok(other) => {
                let way = Way {
                    going: e.on_way(),
                    t,
                    others: vec![("second", &other)],
                };
                way.is_free(v, 0.0);
            }
            Err(e) => v.check(false, || e.to_string()),
        }
    }
    for hold in 0..j.holds().len() {
        let t = pull(j, hold);
        let way = Way {
            going: j.second(),
            t: &t,
            others: around(j.first(), extra),
        };
        way.is_closed(v, -0.0101, t.from, t.to + LATER);
    }
}
