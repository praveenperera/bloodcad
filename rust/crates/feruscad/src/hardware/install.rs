//! A screw in its place, with everything that has to hold around it

mod look;

use feruscad_units::Length;

use super::fastener::{DriveTool, Fastener, checked_access};
use super::nut::{HeatSetInsert, HexNut};
use super::size::checked;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;
use crate::place::{Direction, Move};
use crate::point::Point3;
use crate::report::Answer;
use crate::require::Requirement;
use crate::solid::Solid;

/// What a screw finds its thread in
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Medium {
    /// A hole in printed plastic, with a thread or for a screw that cuts its own
    Plastic,
    /// A tapped hole in metal
    Metal,
    /// A brass insert in the last part. `grip` is the way from where the screw is measured to the top
    /// of the insert
    HeatSetInsert {
        /// The insert
        insert: HeatSetInsert,
        /// How far down its top is
        grip: Length,
    },
    /// A nut behind or inside of the last part. `grip` is the way from where the screw is measured to
    /// the face of the nut that it reaches first
    Nut {
        /// The nut
        nut: HexNut,
        /// How far down it is
        grip: Length,
    },
}

/// What the check of a screw asks for. What is left out follows the size of the screw
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FastenerRules {
    /// The least length of thread that holds. When left out it is 1.5 times the diameter in plastic,
    /// 1 time in metal, and all of an insert or a nut
    pub engagement: Option<Length>,
    /// The least material around the hole and its recess, and below both. When left out it is 1.6 mm,
    /// and around an insert as much as its maker asks for
    pub wall: Option<Length>,
    /// The least room between the tip of the screw and the end of its hole. A pitch when left out
    pub tip_room: Option<Length>,
    /// What turns the screw. When left out it is a socket for a bolt and a hex key for all others
    pub tool: Option<DriveTool>,
    /// How far the tool goes straight up from the head
    pub access: Length,
    /// Whether the head may stand out of its counterbore or countersink. One that lies on a face
    /// without a recess always may
    pub may_stand_out: bool,
}

impl Default for FastenerRules {
    /// 40 mm of room for the tool, and a recessed head that lies flush or lower
    fn default() -> Self {
        Self {
            engagement: None,
            wall: None,
            tip_room: None,
            tool: None,
            access: Length::mm(40.0),
            may_stand_out: false,
        }
    }
}

/// A screw in its place in the finished object, as something that a design has to hold
///
/// It gives an answer to each of these questions:
///
/// - `head`: the head rests on its face, has room, and is flush where it has a recess
/// - `hole`: the screw goes freely through the parts that it clamps
/// - `thread`: enough of the thread holds
/// - `tip`: the screw does not meet the end of its hole before it clamps
/// - `wall`: there is enough material around it
/// - `floor`: there is enough material under its head and below its hole
///
/// One more, `tool-access`, is about the way of the tool to the head, which no part of the design may
/// block.
///
/// ```
/// use feruscad::{
///     Design, Direction, Exceptions, Fastener, FastenerInstall, FastenerKind, HoleOptions, Medium, MetricSize,
///     Move, Part, Point3, Printer, Solid, mm,
/// };
///
/// let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M3, mm(16.0))?;
/// // a block with one hole for the head, the shank and the thread
/// let block = Solid::block(mm(16.0), mm(16.0), mm(24.0), Point3::new(mm(0.0), mm(0.0), mm(12.0)))?;
/// let options = HoleOptions { grip: Some(mm(8.0)), ..HoleOptions::default() };
/// let face = Point3::new(mm(0.0), mm(0.0), mm(24.0));
/// let seat = screw.seat_below(face, -Direction::Z, &options);
/// let part = Part::new("block", &block.cut(&screw.hole(&options)?.moved(seat)?)?)?;
/// let install = FastenerInstall::new(screw, seat, -Direction::Z, &part, &part, Medium::Plastic)?;
/// let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![install.into()])?;
/// assert!(design.verify(&Exceptions::none()).is_ok());
/// # Ok::<(), feruscad::Fault>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct FastenerInstall {
    fastener: Fastener,
    at: Point3,
    into: Direction,
    /// The part under the head, those between, and the one with the thread
    stack: Vec<Name>,
    medium: Medium,
    rules: FastenerRules,
    /// Parts that are not there yet when the screw goes in
    without: Vec<Name>,
}

impl FastenerInstall {
    /// A screw that is measured from a point and goes `into` the object. The point is under its head,
    /// or at the top of a countersunk one, see [`Fastener::seat_below`]
    ///
    /// `under_head` is the part that the head rests on and `last` the one with the thread, the insert
    /// or the nut, which may be the same
    pub fn new(
        fastener: Fastener,
        at: impl Into<Point3>,
        into: Direction,
        under_head: &Part,
        last: &Part,
        medium: Medium,
    ) -> Result<Self> {
        let size = fastener.size();
        let held_by = match medium {
            Medium::Plastic | Medium::Metal => None,
            Medium::HeatSetInsert { insert, grip } => Some(("insert", insert.size(), grip)),
            Medium::Nut { nut, grip } => Some(("nut", nut.size(), grip)),
        };
        if let Some((what, own, grip)) = held_by {
            let subject = format!("{fastener} in {}", last.name());
            if own != size {
                let reason = format!("the {what} is for {own}, and the screw is {size}");
                return Err(Fault::new(FaultCode::BadOptions, subject, reason));
            }
            // it goes around the shank, which begins below a countersunk head
            let (neck, tip) = (fastener.head_depth(), fastener.length());
            let is_on_shank = grip >= neck && grip < tip;
            if !is_on_shank {
                let (place, limit) = if grip < neck {
                    ("above the shank of the screw", neck)
                } else {
                    ("beyond the tip of the screw", tip)
                };
                let reason = format!("the {what} lies {place}");
                let fault = Fault::new(FaultCode::OutOfRange, subject, reason);
                return Err(fault.measured(grip, limit));
            }
        }
        let mut stack = vec![under_head.name().clone()];
        if last.name() != under_head.name() {
            stack.push(last.name().clone());
        }
        Ok(Self {
            fastener,
            at: at.into(),
            into,
            stack,
            medium,
            rules: FastenerRules::default(),
            without: Vec::new(),
        })
    }

    /// The same through more parts, which lie between the one under the head and the last one
    pub fn through(mut self, parts: &[&Part]) -> Result<Self> {
        for part in parts {
            self.is_new(part)?;
            let last = self.stack.len() - 1;
            if last == 0 {
                let reason =
                    "nothing lies between the head and the thread, as both are in one part";
                let name = part.name().as_str();
                return Err(Fault::new(FaultCode::BadOptions, name, reason));
            }
            self.stack.insert(last, part.name().clone());
        }
        Ok(self)
    }

    /// The same without parts that are not in the way, such as a lid that closes later or the screw
    /// itself where the design has it as a part
    pub fn without(mut self, parts: &[&Part]) -> Result<Self> {
        for part in parts {
            self.is_new(part)?;
            self.without.push(part.name().clone());
        }
        Ok(self)
    }

    fn is_new(&self, part: &Part) -> Result<()> {
        if self.names().any(|own| own == part.name()) {
            let reason = "it is named twice for one screw";
            return Err(Fault::new(
                FaultCode::NameTaken,
                part.name().as_str(),
                reason,
            ));
        }
        Ok(())
    }

    /// The same with other limits
    pub fn with_rules(self, rules: FastenerRules) -> Result<Self> {
        let limits = [
            ("least engagement of a screw", rules.engagement),
            ("least wall around a screw", rules.wall),
            ("least room at the tip of a screw", rules.tip_room),
        ];
        for (what, own) in limits {
            own.map(|own| checked(what, own)).transpose()?;
        }
        checked_access(rules.access)?;
        if let Some(tool) = rules.tool {
            self.fastener.tool_diameter(tool)?;
        }
        Ok(Self { rules, ..self })
    }

    /// The screw
    pub fn fastener(&self) -> Fastener {
        self.fastener
    }

    /// The move that brings the solids of the [`Fastener`] into their place here
    pub fn place(&self) -> Result<Move> {
        self.fastener.place(self.at, self.into)
    }

    /// The screw in its place
    pub fn solid(&self) -> Result<Solid> {
        self.fastener.solid()?.moved(self.place()?)
    }

    /// The room for its tool in its place
    pub fn tool_room(&self) -> Result<Solid> {
        let room = self.fastener.tool_room(self.tool(), self.rules.access)?;
        room.moved(self.place()?)
    }

    fn tool(&self) -> DriveTool {
        self.rules.tool.unwrap_or_else(|| self.fastener.tool())
    }

    /// All parts that it names
    pub(crate) fn names(&self) -> impl Iterator<Item = &Name> {
        self.stack.iter().chain(&self.without)
    }

    /// One answer to each question, for a design that has all of its parts
    pub(crate) fn answers(&self, parts: &[Part]) -> Vec<Answer> {
        look::answers(self, parts)
    }
}

impl From<FastenerInstall> for Requirement {
    fn from(install: FastenerInstall) -> Self {
        Self::of_fastener(install)
    }
}

impl Digested for Medium {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Plastic => d.text("plastic"),
            Self::Metal => d.text("metal"),
            Self::HeatSetInsert { insert, grip } => {
                d.text("heat-set insert");
                d.all(&[insert, grip]);
            }
            Self::Nut { nut, grip } => {
                d.text("nut");
                d.all(&[nut, grip]);
            }
        }
    }
}

impl Digested for FastenerRules {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            engagement,
            wall,
            tip_room,
            tool,
            access,
            may_stand_out,
        } = self;
        d.all(&[engagement, wall, tip_room, tool, access, may_stand_out]);
    }
}

impl Digested for FastenerInstall {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            fastener,
            at,
            into,
            stack,
            medium,
            rules,
            without,
        } = self;
        d.all(&[fastener, at, into, stack, medium, rules, without]);
    }
}
