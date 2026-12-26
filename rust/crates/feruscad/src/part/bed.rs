//! The named face that a part stands on

use feruscad_kernel::trig::{atan2, hypot};
use feruscad_kernel::{self as kernel, FaceName, FaceNameErrorKind, V3, v3};
use feruscad_units::Angle;

use super::{Body, Make, Part, PartOptions};
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::name::Name;
use crate::place::{Direction, Move};
use crate::text::{plain, settled};

#[cfg(test)]
mod tests;

/// How far a part may reach below its face on the bed, in mm. The facets of a rounded edge beside it
/// need a little
const SLACK: f64 = 1e-3;

impl Part {
    /// Lays its flat face with this name on the bed, in place of a turn from
    /// [`with_print`](Self::with_print). The last call counts
    ///
    /// The face has its name from [`Solid::named`](crate::Solid::named), and keeps it when sizes
    /// change. Only its plane counts, so it may be in several pieces or flush with a neighbor.
    /// Nothing of the part may reach below it. In a part of several bodies it may be a face of any of
    /// them
    ///
    /// Each piece of a split part has to have some of the face. Only the design knows the pieces, so
    /// its report says when one has none
    pub fn with_bed(&self, face: &FaceName) -> Result<Self> {
        self.printed("bed")?;
        let o = self.options();
        if o.bed.is_none() && o.print != Move::NONE {
            return Err(self.two_ways());
        }
        let bodies = self.bodies();
        let laid = Ground::of(&bodies, face).and_then(|ground| {
            let turn = turned_down(ground.outward)?;
            if let Make::Bodies(_) = self.0.make {
                ground.check(&bodies, turn)?;
            }
            Ok(turn)
        });
        let turn = laid.map_err(|e| e.about(format!("part {}, bed", self.name())))?;
        Ok(self.with(|o| {
            o.print = turn;
            o.bed = Some(face.clone());
        }))
    }

    /// The fault of a part that is told twice how to lie
    pub(super) fn two_ways(&self) -> Fault {
        let reason = "give `print` or `bed`, as each says which way the part prints";
        self.refused(FaultCode::BadOptions, reason)
    }
}

/// Requires that a piece, turned as its options say, lies on the face for the bed if they name one
pub(crate) fn check_bed(piece: &Name, bodies: &[Body], options: &PartOptions) -> Result<()> {
    let Some(face) = &options.bed else {
        return Ok(());
    };
    Ground::of(bodies, face)
        .and_then(|ground| ground.check(bodies, options.print))
        .map_err(|e| e.about(format!("part {piece}, bed")))
}

/// The plane of the face for the bed, where the part was modeled
struct Ground<'a> {
    face: &'a FaceName,
    through: V3,
    outward: V3,
}

impl<'a> Ground<'a> {
    fn of(bodies: &[Body], face: &'a FaceName) -> Result<Self> {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        enum Miss {
            Unknown,
            NoParts,
            Gone,
        }

        let mut found: Vec<kernel::Surface> = Vec::new();
        let mut lost: Option<(Miss, Fault)> = None;
        for body in bodies {
            match body.solid.0.named_surface(face) {
                Ok(surface) => {
                    if !found.iter().any(|f| f.is_flush_with(surface)) {
                        found.push(surface);
                    }
                }
                Err(e) => {
                    let miss = match e.kind {
                        FaceNameErrorKind::Unknown { .. } => Some(Miss::Unknown),
                        FaceNameErrorKind::NoParts => Some(Miss::NoParts),
                        FaceNameErrorKind::Gone => Some(Miss::Gone),
                        _ => None,
                    };
                    let fault = body.solid.lost_name("bed", e);
                    let Some(miss) = miss else {
                        return Err(no_face(&fault));
                    };
                    // a body that knew the feature tells more than one that never did
                    if lost.as_ref().is_none_or(|(kind, _)| miss > *kind) {
                        lost = Some((miss, fault));
                    }
                }
            }
        }
        let refused = |code, reason: String| Err(Fault::new(code, "bed", reason));
        match (&found[..], lost) {
            (&[kernel::Surface::Flat { through, outward }], _) => Ok(Self {
                face,
                through,
                outward: outward.vector(),
            }),
            ([_], _) => {
                let reason = format!("the face for the bed, {face}, is not flat");
                refused(FaultCode::NotFlat, reason)
            }
            ([], Some((Miss::Unknown, _))) if bodies.len() > 1 => Err(unknown(bodies, face)),
            ([], Some((_, lost))) => Err(no_face(&lost)),
            ([], None) => refused(FaultCode::BadCount, "a part has at least one body".into()),
            _ => {
                let reason = format!(
                    "no face for the bed: {face} is {} different faces of its bodies",
                    found.len()
                );
                refused(FaultCode::Several, reason)
            }
        }
    }

    /// Requires that nothing reaches below the plane after the turn
    fn check(&self, bodies: &[Body], turn: Move) -> Result<()> {
        let height = |p: V3| turn.0.point(p).z;
        let points = bodies.iter().flat_map(|b| b.solid.0.points().iter());
        let lowest = points
            .copied()
            .min_by(|&a, &b| height(a).total_cmp(&height(b)));
        let Some(lowest) = lowest else {
            return Ok(());
        };
        let below = height(self.through) - height(lowest);
        if below <= SLACK {
            return Ok(());
        }
        let reason = format!(
            "the part reaches {} mm below the face for the bed, {}",
            plain(settled(below)),
            self.face
        );
        let fault = Fault::new(FaultCode::BadPlace, "bed", reason);
        Err(fault
            .at(FaultPlace::Space(lowest.into()))
            .hint("name a face that nothing reaches below, or turn the part with `print`"))
    }
}

/// The same fault in words that also tell what the face is for
fn no_face(e: &Fault) -> Fault {
    let reason = format!("no face for the bed: {}", e.reason);
    let mut out = Fault::new(e.code, "bed", reason);
    if let Some(place) = e.place {
        out = out.at(place);
    }
    e.hints.iter().fold(out, |out, hint| out.hint(hint))
}

/// The fault of a name that none of several bodies has
fn unknown(bodies: &[Body], face: &FaceName) -> Fault {
    let mut known: Vec<String> = bodies.iter().flat_map(|b| b.solid.face_names()).collect();
    known.sort_unstable();
    known.dedup();
    let known = match &known[..] {
        [] => "its bodies have no names".to_owned(),
        known => format!("its bodies have no such name, only {}", known.join(", ")),
    };
    let reason = format!("no face for the bed: {face}: {known}");
    Fault::new(FaultCode::UnknownFaceName, "bed", reason)
        .hint("give a solid its name with `named` before it is joined or cut")
}

/// The shortest turn that points a direction at the bed. One that points straight up goes over along
/// the x axis
fn turned_down(d: V3) -> Result<Move> {
    let across = hypot(d.x, d.y);
    if across <= 1e-12 {
        return Ok(if d.z < 0.0 {
            Move::NONE
        } else {
            Move::turn(Angle::degrees(180.0), Direction::X)
        });
    }
    // the axis lies level, at a right angle to the way that the direction leans
    let axis = kernel::Direction::new(v3(-d.y, d.x, 0.0)).step("bed")?;
    let lean = atan2(across, -d.z).to_degrees();
    Ok(Move::turn(Angle::degrees(lean), Direction(axis)))
}
