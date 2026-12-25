//! Why gears are refused, and what would work

use feruscad_kernel::{AtLeast, GearError, JointError};
use feruscad_units::{Force, Length, Quantity};

use super::GearOptions;
use crate::fault::{Fault, FaultCode};

impl Fault {
    /// The fault for a gear. The sizes that only the caller knows are checked before
    pub(super) fn of_gear(step: &str, e: GearError) -> Self {
        use FaultCode as Code;
        use GearError as Kind;
        let reason = e.to_string();
        let plain = |code: Code| Self::new(code, step, reason.clone());
        match e {
            Kind::TooFewTeeth => plain(Code::BadTeeth),
            Kind::TooFewPlanets => {
                plain(Code::BadCount).hint("use two planets or more, or a plain pair of gears")
            }
            Kind::BadModule
            | Kind::BadShift
            | Kind::BadClearance
            | Kind::BadTipCut
            | Kind::BadFootRelief
            | Kind::BadBacklash
            | Kind::BadThickness
            | Kind::BadBore
            | Kind::BadWall
            | Kind::BadTorque => plain(Code::OutOfRange),
            Kind::BadPressureAngle | Kind::BadHelix | Kind::BadShaftAngle => plain(Code::BadAngle),
            Kind::PointedTooth => plain(Code::BadTeeth)
                .hint("use a smaller shift, a `tip_cut`, less backlash or more teeth"),
            Kind::ClosedRoot => {
                plain(Code::BadTeeth).hint("use a smaller pressure angle or less `root_clearance`")
            }
            Kind::CutOffTooth | Kind::NoFlank => {
                plain(Code::BadTeeth).hint("use more teeth or a larger shift")
            }
            Kind::BadWorm => plain(Code::BadSize).hint("use a thicker worm, or fewer starts"),
            Kind::BadFace => plain(Code::BadSize).hint("use shorter teeth"),
            Kind::BoreTooLarge { most } => plain(Code::ThinRim).hint(format!(
                "the hole reaches the teeth at {}",
                Length::mm(AtLeast(most).number())
            )),
            Kind::WallTooThin { .. } => plain(Code::ThinRim),
            Kind::ShiftOutOfRange => {
                plain(Code::BadTeeth).hint("use shifts whose sum is nearer to 0")
            }
            Kind::Mismatch => plain(Code::BadPair)
                .hint("make the second gear with `mate`, or the ring with `ring_around`"),
            Kind::NoMesh => plain(Code::BadPair),
            Kind::TeethTooTall { tip_cut } => {
                let fault = plain(Code::TeethCollide);
                match tip_cut {
                    Some(cut) => {
                        fault.hint(format!("give both gears {} more `tip_cut`", AtLeast(cut)))
                    }
                    None => fault,
                }
            }
            Kind::RingTooSmall { teeth } => {
                let fault = plain(Code::TeethCollide);
                match teeth {
                    Some(least) => fault.hint(format!("give the ring {least} teeth")),
                    None => fault,
                }
            }
            Kind::RingTooTight { shift } => plain(Code::TeethCollide).hint(format!(
                "give the ring a shift of {} modules",
                AtLeast(shift)
            )),
            Kind::RingTooTall => plain(Code::TeethCollide)
                .hint("give all teeth a `tip_cut`, or let the tips of the ring give way"),
            Kind::ShallowRoot { clearance } => {
                let needed = AtLeast(clearance);
                plain(Code::TeethCollide)
                    .hint(format!("give all gears a `root_clearance` of {needed}"))
            }
            Kind::FallsOut => plain(Code::BadOptions).hint("use `ToothLean::Herringbone`"),
            Kind::UnevenPlanets => plain(Code::BadCount)
                .hint("change the teeth so that sun and ring together divide by the planets"),
            Kind::PlanetsCollide => {
                plain(Code::TeethCollide).hint("use fewer planets, or more teeth on the sun")
            }
            Kind::Shape(e) => Self::of_shape(step, e),
        }
    }

    /// The fault for two gears that do not run together, with the size that would, as far as the
    /// second gear alone can change it
    pub(super) fn of_pair(step: &str, e: GearError, second: &GearOptions) -> Self {
        let number = Quantity::number;
        let fault = Self::of_gear(step, e);
        match e {
            GearError::TeethTooTall { tip_cut: Some(cut) } => {
                fault.at_least(number(second.tip_cut), number(second.tip_cut + cut))
            }
            GearError::RingTooSmall { teeth: Some(least) } => {
                fault.measured(number(second.teeth as f64), number(least as f64))
            }
            _ => fault,
        }
    }

    /// The fault for a size of a joint or a step drive
    pub(crate) fn of_joint(step: &str, e: JointError) -> Self {
        let reason = e.to_string();
        let plain = |code: FaultCode| Self::new(code, step, reason.clone());
        match e {
            JointError::BadSize { .. } => plain(FaultCode::BadSize),
            JointError::TooSmall { name, size, least } => plain(FaultCode::OutOfRange)
                .at_least(Length::mm(size), Length::mm(least))
                .hint(format!("make the {name} larger")),
            JointError::TooLarge { name, size, most } => plain(FaultCode::OutOfRange)
                .at_most(Length::mm(size), Length::mm(most))
                .hint(format!("make the {name} smaller")),
            JointError::NoHold { overlap, least } => {
                plain(FaultCode::NoHold).at_least(Length::mm(overlap), Length::mm(least))
            }
            JointError::TooMuchStrain { strain, allowed } => plain(FaultCode::TooMuchStrain)
                .measured(Quantity::number(strain), Quantity::number(allowed)),
            JointError::WrongForce { force, least, most } => {
                let nearest = force.clamp(least, most);
                plain(FaultCode::WrongForce)
                    .measured(Force::newtons(force), Force::newtons(nearest))
            }
            JointError::Shape(e) => Self::of_shape(step, e),
        }
    }
}
