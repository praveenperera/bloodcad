//! Lines that change with any bit of a joint, and the verdict of its check

use std::fmt::Write as _;

use feruscad_kernel::{
    BoxPosition, Joint, JointError, JointFault, JointHalf, JointTravel, MotionError, ShapeError,
    block, v3,
};

use super::JointKind;
use crate::dice::Dice;
use crate::digest::digest_of;
use crate::mechanisms::gears::{hash_of, moves_text};

/// The error as the reference prints it
fn refused(e: JointError) -> String {
    match e {
        JointError::BadSize { name } => format!("bad {name}"),
        JointError::TooSmall { name, size, least } => {
            format!("small {name} {}", hash_of([size, least]))
        }
        JointError::TooLarge { name, size, most } => {
            format!("large {name} {}", hash_of([size, most]))
        }
        // the reference has no error of its own for these, and gives the size without its sign
        JointError::BadAngle { name, angle, .. } if !angle.is_finite() => format!("bad {name}"),
        JointError::BadAngle {
            name, angle, least, ..
        } if angle < least && least > 0.0 => {
            format!("small {name} {}", hash_of([angle, least]))
        }
        JointError::BadAngle {
            name, angle, most, ..
        } => format!("large {name} {}", hash_of([angle.abs(), most])),
        JointError::BadCount { name, .. } => format!("bad {name}"),
        JointError::NoHold { overlap, least } => format!("no hold {}", hash_of([overlap, least])),
        JointError::TooMuchStrain { strain, allowed } => {
            format!("strain {}", hash_of([strain, allowed]))
        }
        JointError::WrongForce { force, least, most } => {
            format!("force {}", hash_of([force, least, most]))
        }
        JointError::Shape(_) | JointError::Thread(_) => "shape refused".into(),
    }
}

fn travel_text(t: &JointTravel) -> String {
    let place = hash_of(t.place.numbers());
    let ends = hash_of([t.from, t.to]);
    format!("{place} {ends} {}", moves_text(&t.moves))
}

fn joint_text(j: &Joint) -> String {
    let is_in_place = if j.is_in_place() { 1.0 } else { 0.0 };
    let mut out = format!(
        "{} {} {} {}",
        digest_of(j.first()),
        digest_of(j.second()),
        hash_of(j.place().numbers()),
        hash_of([
            is_in_place,
            j.bend().map_or(-1.0, |b| b.strain),
            j.clearance()
        ]),
    );
    let mut add = |text: String| out.push_str(&text);
    if let Some(e) = j.extra() {
        let place = hash_of(e.place.numbers());
        add(format!(" extra {} {place}", digest_of(&e.solid)));
        if let Some(t) = &e.way_in {
            add(format!(" {}", travel_text(t)));
        }
    }
    for t in j.way_in() {
        add(format!(" in {}", travel_text(t)));
    }
    if let Some(f) = j.forced() {
        let [first, second] = [&f.first, &f.second].map(|s| digest_of(s));
        add(format!(" forced {first} {second}"));
    }
    // the reference only knows one swing around x
    let swing = j.swing().map(|s| s.toward(-90.0));
    if let Some(t) = j.travel().or(swing.as_ref()) {
        add(format!(" moves {}", travel_text(t)));
    }
    let holds = j.holds().iter().flat_map(|h| {
        let v = h.along.vector();
        [v.x, v.y, v.z, h.play]
    });
    add(format!(" holds {}", hash_of(holds)));
    out
}

pub(in super::super) fn digest_joint(kind: JointKind, seed: u64) -> String {
    match kind.make(seed) {
        Ok(m) => {
            let mut out = joint_text(&m.joint);
            for s in &m.more {
                let _ = write!(out, " {}", digest_of(s));
            }
            format!("{out} {}", hash_of(m.numbers))
        }
        Err(e) => refused(e),
    }
}

/// What the check says about a joint
pub(super) fn verdict(j: &Joint) -> String {
    match j.check() {
        Ok(()) => "ok".into(),
        Err(e) => match e {
            JointFault::Blocked { step, .. } => format!("blocked {step}"),
            JointFault::Jams { value, .. } => format!("jams {value:.1}"),
            JointFault::SwingJams { gap, .. } => format!("jams near {gap:.2}"),
            JointFault::SwingUnclear { .. } => "swing unclear".into(),
            JointFault::Slips { hold } => format!("slips {hold}"),
            JointFault::Tight { gap, .. } => format!("tight {gap:.3}"),
            JointFault::ArmLoose => "loose".into(),
            JointFault::FallsOut => "falls out".into(),
            JointFault::InPieces { half } => match half {
                JointHalf::First => "first in pieces".into(),
                JointHalf::Second => "second in pieces".into(),
            },
            JointFault::SpringBlocked { .. } => "arm blocked".into(),
            JointFault::Unlatched { value, .. } => format!("open at {value:.0}"),
            JointFault::Motion(MotionError::Unproven { value, .. }) => {
                format!("unproven {value:.1}")
            }
            JointFault::Motion(_) => "broken".into(),
        },
    }
}

/// The joint with a bar or a cut of its own
pub(super) fn with_own_part(j: &Joint, seed: u64) -> Result<Joint, ShapeError> {
    let d = &mut Dice::new(seed + 1_000_000);
    let half = if d.one_in(2) {
        JointHalf::First
    } else {
        JointHalf::Second
    };
    let joins = d.one_in(2);
    let b = j.half(half).bounds();
    let (size, low) = (b.high - b.low, b.low);
    let own = v3(
        d.between(0.02, 0.4) * size.x,
        d.between(0.02, 0.4) * size.y,
        d.between(0.1, 1.0) * size.z,
    );
    let at = v3(
        low.x + d.between(-0.1, 0.9) * size.x,
        low.y + d.between(-0.1, 0.9) * size.y,
        low.z,
    );
    let bar = block(own, BoxPosition::Corner(at))?;
    if joins {
        j.join(half, &bar)
    } else {
        j.cut(half, &bar)
    }
}

/// The verdict of a joint, and of the same with a bar or a cut of its own
pub(in super::super) fn digest_checked(kind: JointKind, seed: u64) -> String {
    let Ok(m) = kind.make(seed) else {
        return "refused".into();
    };
    match with_own_part(&m.joint, seed) {
        Ok(own) => format!("{} / {}", verdict(&m.joint), verdict(&own)),
        Err(_) => "refused".into(),
    }
}
