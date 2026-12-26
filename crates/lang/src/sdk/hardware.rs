//! Standard screws, nuts, motors, bearings and springs, and the checks for how they sit

use feruscad::{
    Angle, BallBearing, Direction, DriveTool, Fastener, FastenerInstall, FastenerKind,
    FastenerRules, Head, HeatSetInsert, HexNut, HoleFit, HoleOptions, Length, Medium, MetricSize,
    NemaFrame, NemaMotor, Part, Point3, Quantity, Requirement, Result, SpringInstall,
    StandardSpring, Washer,
};

use super::Describe;
use crate::asks::{About, Hardware, Sort};
use crate::host::{List, Registry};

impl Describe for Fastener {
    fn describe(&self) -> String {
        self.to_string()
    }
}

impl Describe for HexNut {
    fn describe(&self) -> String {
        format!("nut {} ISO 4032", self.size())
    }
}

impl Describe for Washer {
    fn describe(&self) -> String {
        format!("washer {} ISO 7089", self.size())
    }
}

impl Describe for HeatSetInsert {
    fn describe(&self) -> String {
        format!("heat-set insert {}", self.size())
    }
}

impl Describe for NemaMotor {
    fn describe(&self) -> String {
        let length = Quantity::from(self.body_length);
        format!("{:?} motor, {length} long", self.frame)
    }
}

impl Describe for BallBearing {
    fn describe(&self) -> String {
        format!("ball bearing {}", self.as_str())
    }
}

impl Describe for StandardSpring {
    fn describe(&self) -> String {
        let sizes = [self.outer_diameter(), self.wire(), self.free_length()];
        let [outer, wire, long] = sizes.map(Quantity::from);
        format!("spring, {outer} wide, of {wire} wire, {long} long")
    }
}

impl Describe for Medium {
    fn describe(&self) -> String {
        match self {
            Self::Plastic => "Plastic".into(),
            Self::Metal => "Metal".into(),
            Self::HeatSetInsert { insert, grip } => {
                let grip = Quantity::from(*grip);
                format!("HeatSetInsert({}, grip: {grip})", insert.describe())
            }
            Self::Nut { nut, grip } => {
                let grip = Quantity::from(*grip);
                format!("Nut({}, grip: {grip})", nut.describe())
            }
        }
    }
}

impl Describe for DriveTool {
    fn describe(&self) -> String {
        match self {
            Self::HexKey => "HexKey".into(),
            Self::Socket => "Socket".into(),
            Self::Round(diameter) => format!("Round({})", Quantity::from(*diameter)),
        }
    }
}

/// The cases of the sizes and kinds, which are listed with a text each
fn add_cases(all: &mut Registry) {
    all.case::<FastenerKind, _, _>(
        "SocketHeadCap",
        "a screw with a cylinder as its head and a hex socket, ISO 4762",
        [],
        || FastenerKind::SocketHeadCap,
    );
    all.case::<FastenerKind, _, _>(
        "ButtonHead",
        "a screw with a low round head and a hex socket, ISO 7380-1, from M3 on",
        [],
        || FastenerKind::ButtonHead,
    );
    all.case::<FastenerKind, _, _>(
        "Countersunk",
        "a flat screw whose head is a cone of 90 degrees with a hex socket, ISO 10642",
        [],
        || FastenerKind::Countersunk,
    );
    all.case::<FastenerKind, _, _>(
        "HexBolt",
        "a screw with a hexagon as its head, ISO 4014, or ISO 4017 with a thread up to the head",
        [],
        || FastenerKind::HexBolt,
    );
    all.case::<MetricSize, _, _>(
        "M2",
        "a thread 2 mm wide with a pitch of 0.4 mm",
        [],
        || MetricSize::M2,
    );
    all.case::<MetricSize, _, _>(
        "M2_5",
        "a thread 2.5 mm wide with a pitch of 0.45 mm",
        [],
        || MetricSize::M2_5,
    );
    all.case::<MetricSize, _, _>(
        "M3",
        "a thread 3 mm wide with a pitch of 0.5 mm",
        [],
        || MetricSize::M3,
    );
    all.case::<MetricSize, _, _>(
        "M4",
        "a thread 4 mm wide with a pitch of 0.7 mm",
        [],
        || MetricSize::M4,
    );
    all.case::<MetricSize, _, _>(
        "M5",
        "a thread 5 mm wide with a pitch of 0.8 mm",
        [],
        || MetricSize::M5,
    );
    all.case::<MetricSize, _, _>("M6", "a thread 6 mm wide with a pitch of 1 mm", [], || {
        MetricSize::M6
    });
    all.case::<MetricSize, _, _>(
        "M8",
        "a thread 8 mm wide with a pitch of 1.25 mm",
        [],
        || MetricSize::M8,
    );
    all.case::<MetricSize, _, _>(
        "M10",
        "a thread 10 mm wide with a pitch of 1.5 mm",
        [],
        || MetricSize::M10,
    );
    all.case::<HoleFit, _, _>(
        "Fine",
        "the closest clearance hole of ISO 273, for parts that have to line up",
        [],
        || HoleFit::Fine,
    );
    all.case::<HoleFit, _, _>("Medium", "the usual clearance hole of ISO 273", [], || {
        HoleFit::Medium
    });
    all.case::<HoleFit, _, _>(
        "Coarse",
        "the widest clearance hole of ISO 273, for parts that are far off",
        [],
        || HoleFit::Coarse,
    );
    all.case::<NemaFrame, _, _>(
        "Nema14",
        "a motor 35.2 mm wide, with screws 26 mm apart",
        [],
        || NemaFrame::Nema14,
    );
    all.case::<NemaFrame, _, _>(
        "Nema17",
        "a motor 42.3 mm wide, with screws 31 mm apart",
        [],
        || NemaFrame::Nema17,
    );
    all.case::<NemaFrame, _, _>(
        "Nema23",
        "a motor 57 mm wide, with screws 47.14 mm apart",
        [],
        || NemaFrame::Nema23,
    );
}

pub(super) fn register(all: &mut Registry) {
    add_cases(all);
    screws(all);
    nuts(all);
    machines(all);
    standard_springs(all);
    checks(all);
}

/// A screw by what a model names of it
fn screw(
    kind: FastenerKind,
    size: MetricSize,
    length: Length,
    thread: Option<Length>,
) -> Result<Fastener> {
    let own = Fastener::new(kind, size, length)?;
    thread.map_or(Ok(own), |thread| own.with_thread(thread))
}

fn screws(all: &mut Registry) {
    all.open::<Head>();
    all.function(
        "screw",
        "a metric screw with the sizes of its standard, as in `screw(.SocketHeadCap, .M3, 12mm)?`. `.SocketHeadCap` is ISO 4762, `.ButtonHead` ISO 7380 from M3 on, `.Countersunk` ISO 10642 with its head inside of the length, and `.HexBolt` ISO 4014. `thread` is counted from the tip, twice the diameter and 12mm if it is not named. Its solids stand around z with the head up, and the origin is under the head, or at the top of a countersunk one",
        ["kind", "size", "length", "!thread"],
        screw,
    )
    .in_order();
    all.function(
        "bolt",
        "a hex bolt after ISO 4014, the same as `screw(.HexBolt, ..)`. With `thread` as long as the bolt it is one after ISO 4017",
        ["size", "length", "!thread"],
        |size: MetricSize, length: Length, thread: Option<Length>| {
            screw(FastenerKind::HexBolt, size, length, thread)
        },
    )
    .in_order();
    all.function(
        "head",
        "the sizes of its head, the largest that the standard allows",
        ["screw"],
        |own: Fastener| own.head(),
    );
    all.function(
        "solid",
        "the screw with a smooth shank, for an assembly or a picture",
        ["screw"],
        |own: Fastener| own.solid(),
    );
    all.function(
        "hole",
        "what to cut from the parts for this screw: a clearance hole after ISO 273, and a counterbore or a countersink of 90deg for its head. `recessed: false` leaves the head on the face. `head_gap` is the room around the head, 0.5mm if it is not named, and `sink` is how far the head lies below the face. Below `grip`, counted from where the screw is measured, the hole is narrow for the thread. It ends `tip` below the screw, 1mm if that is not named. Bring it into its place with `place`",
        ["screw", "!fit", "!recessed", "!head_gap", "!sink", "!grip", "!tip"],
        |own: Fastener,
         fit: Option<HoleFit>,
         recessed: Option<bool>,
         head_gap: Option<Length>,
         sink: Option<Length>,
         grip: Option<Length>,
         tip: Option<Length>| {
            let usual = HoleOptions::default();
            own.hole(&HoleOptions {
                fit: fit.unwrap_or(usual.fit),
                is_recessed: recessed.unwrap_or(usual.is_recessed),
                head_gap: head_gap.unwrap_or(usual.head_gap),
                sink: sink.unwrap_or(usual.sink),
                grip,
                tip: tip.unwrap_or(usual.tip),
            })
        },
    );
    all.function(
        "seat_below",
        "where the screw is measured from if its hole starts at this point of a face and it goes `into` the part: at the bottom of the counterbore, at the face for a countersunk head, or on it with `recessed: false`. Take it for `place` and `check_fastener`",
        ["screw", "face", "into", "!recessed", "!sink"],
        |own: Fastener,
         face: Point3,
         into: Direction,
         recessed: Option<bool>,
         sink: Option<Length>| {
            let usual = HoleOptions::default();
            let options = HoleOptions {
                is_recessed: recessed.unwrap_or(usual.is_recessed),
                sink: sink.unwrap_or(usual.sink),
                ..usual
            };
            own.seat_below(face, into, &options)
        },
    );
    all.function(
        "place",
        "the move for its solids, to the point that the screw is measured from, with the shank `into` the part. As in `s.hole().moved(s.place(at, -Z)?)?`",
        ["screw", "at", "into"],
        |own: Fastener, at: Point3, into: Direction| own.place(at, into),
    );
    all.function(
        "tool_room",
        "the room for the tool from the head to `length` above it, as a cylinder. The tool is a hex key, or a socket for a bolt, if it is not named",
        ["screw", "length", "!tool"],
        |own: Fastener, length: Length, tool: Option<DriveTool>| {
            own.tool_room(tool.unwrap_or(own.tool()), length)
        },
    );
    all.function(
        "clearance_hole",
        "the diameter of a hole that a screw of this size goes through, after ISO 273",
        ["size", "fit"],
        |size: MetricSize, fit: Option<HoleFit>| size.clearance_hole(fit.unwrap_or_default()),
    );
    all.function(
        "thread_hole",
        "the diameter of a hole that a screw of this size cuts its thread into: its own one less the pitch",
        ["size"],
        |size: MetricSize| size.thread_hole(),
    );
    all.case::<DriveTool, _, _>("HexKey", "a straight hex key or bit", [], || {
        DriveTool::HexKey
    });
    all.case::<DriveTool, _, _>(
        "Socket",
        "a socket around the head of a bolt, after ISO 2725",
        [],
        || DriveTool::Socket,
    );
    all.case::<DriveTool, _, _>(
        "Round",
        "anything round of this diameter, such as the handle of a driver",
        ["diameter"],
        |diameter: Length| DriveTool::Round(diameter),
    );
}

fn nuts(all: &mut Registry) {
    all.function(
        "nut",
        "a hex nut after ISO 4032, which stands on the origin around z",
        ["size"],
        |size: MetricSize| HexNut(size),
    );
    all.function("solid", "the nut", ["nut"], |own: HexNut| own.solid());
    all.function(
        "pocket",
        "what to cut from a part for the nut: a hexagon with a `gap` on each side, up from the ground",
        ["nut", "!gap", "!height"],
        |own: HexNut, gap: Length, height: Length| own.pocket(gap, height),
    );
    all.function(
        "across_flats",
        "the size of its wrench",
        ["nut"],
        |own: HexNut| own.across_flats(),
    );
    all.function("height", "how high it is", ["nut"], |own: HexNut| {
        own.height()
    });
    all.function(
        "washer",
        "a plain washer after ISO 7089, which lies on the ground around z",
        ["size"],
        |size: MetricSize| Washer(size),
    );
    all.function("solid", "the washer", ["washer"], |own: Washer| own.solid());
    all.function(
        "diameter",
        "around its outside",
        ["washer"],
        |own: Washer| own.diameter(),
    );
    all.function("thickness", "how thick it is", ["washer"], |own: Washer| {
        own.thickness()
    });
    all.function(
        "heat_set_insert",
        "a brass insert with a thread that melts into a printed hole, from M2 to M8. It hangs below the ground around z, with its top at the origin",
        ["size"],
        HeatSetInsert::new,
    );
    all.function(
        "solid",
        "the insert, as wide as its knurls",
        ["insert"],
        |own: HeatSetInsert| own.solid(),
    );
    all.function(
        "hole",
        "what to cut from a part for the insert, deeper than it by `spare` for the plastic that it pushes down and for the tip of the screw",
        ["insert", "!spare"],
        |own: HeatSetInsert, spare: Length| own.hole(spare),
    );
    all.function(
        "diameter",
        "around its knurls",
        ["insert"],
        |own: HeatSetInsert| own.diameter(),
    );
    all.function(
        "length",
        "how long it is",
        ["insert"],
        |own: HeatSetInsert| own.length(),
    );
    all.function(
        "hole_diameter",
        "the diameter of the hole that it melts into",
        ["insert"],
        |own: HeatSetInsert| own.hole_diameter(),
    );
    all.function(
        "boss_diameter",
        "the least diameter of a round boss that holds it",
        ["insert"],
        |own: HeatSetInsert| own.boss_diameter(),
    );
}

fn machines(all: &mut Registry) {
    all.function(
        "nema_motor",
        "a stepper motor with a face after NEMA ICS 16, as in `nema_motor(.Nema17)`. Its face lies on the ground, the shaft points up and the body hangs below. Makers choose how long both are, so name `body` and `shaft` as your motor has them. It has 28mm, 40mm or 56mm of body if you do not",
        ["frame", "!body", "!shaft"],
        |frame: NemaFrame, body: Option<Length>, shaft: Option<Length>| {
            let usual = NemaMotor::new(frame);
            NemaMotor {
                body_length: body.unwrap_or(usual.body_length),
                shaft_length: shaft.unwrap_or(usual.shaft_length),
                ..usual
            }
        },
    );
    all.function("solid", "the motor", ["motor"], |own: NemaMotor| {
        own.solid()
    });
    all.function(
        "mount",
        "what to cut from a plate that lies on the face of the motor: four holes for its screws, and one for the round pilot with a gap around it, 0.2mm if that is not named",
        ["motor", "!plate", "!fit", "!pilot_gap"],
        |own: NemaMotor, plate: Length, fit: Option<HoleFit>, pilot_gap: Option<Length>| {
            let gap = pilot_gap.unwrap_or(Length::mm(0.2));
            own.mount(plate, fit.unwrap_or_default(), gap)
        },
    );
    all.function(
        "screw_places",
        "the middles of its four screws, counterclockwise from the one at +x and +y",
        ["motor"],
        |own: NemaMotor| List(own.screw_places().to_vec()),
    );
    all.function(
        "screw_size",
        "the screws that hold it",
        ["motor"],
        |own: NemaMotor| own.screw(),
    );
    all.function(
        "width",
        "how wide its body is",
        ["motor"],
        |own: NemaMotor| own.width(),
    );
    all.function(
        "shaft_diameter",
        "how thick its shaft is",
        ["motor"],
        |own: NemaMotor| own.shaft_diameter(),
    );
    all.function(
        "ball_bearing",
        "a ball bearing by its number, as in `ball_bearing(\"608\")?`: 608, 623 to 626, 6000 to 6004 and 6800 to 6805. It lies on the ground around z",
        ["number"],
        |number: String| BallBearing::numbered(&number),
    );
    all.function("solid", "the bearing", ["bearing"], |own: BallBearing| {
        own.solid()
    });
    all.function(
        "inner",
        "the diameter of its shaft",
        ["bearing"],
        |own: BallBearing| own.bore(),
    );
    all.function(
        "outer",
        "the diameter of its outer ring",
        ["bearing"],
        |own: BallBearing| own.outer(),
    );
    all.function(
        "width",
        "how wide it is along the shaft",
        ["bearing"],
        |own: BallBearing| own.width(),
    );
}

fn standard_springs(all: &mut Registry) {
    all.function(
        "standard_spring",
        "a compression spring of round wire with closed and ground ends, by the numbers of its data sheet, as in `standard_spring(outer: 6mm, wire: 0.6mm, length: 30mm, turns: 12)?`. `length` is the one without a load, and `turns` counts those that move",
        ["!outer", "!wire", "!length", "!turns"],
        StandardSpring::new,
    );
    all.function("solid", "the spring", ["spring"], |own: StandardSpring| {
        own.solid()
    });
    all.function(
        "solid_length",
        "its length once all coils touch",
        ["spring"],
        |own: StandardSpring| own.solid_height(),
    );
    all.function(
        "slenderness",
        "its length over the middle diameter of its coil",
        ["spring"],
        |own: StandardSpring| own.slenderness(),
    );
    all.function(
        "needs_guide",
        "whether it buckles without a post or a channel, which is so above a slenderness of 4",
        ["spring"],
        |own: StandardSpring| own.needs_guide(),
    );
}

fn checks(all: &mut Registry) {
    all.case::<Medium, _, _>("Plastic", "a hole in printed plastic", [], || {
        Medium::Plastic
    });
    all.case::<Medium, _, _>("Metal", "a tapped hole in metal", [], || Medium::Metal);
    all.case::<Medium, _, _>(
        "HeatSetInsert",
        "an insert in the last part. `grip` is the way from where the screw is measured to the top of the insert",
        ["insert", "!grip"],
        |insert: HeatSetInsert, grip: Length| Medium::HeatSetInsert { insert, grip },
    );
    all.case::<Medium, _, _>(
        "Nut",
        "a nut at the last part. `grip` is the way from where the screw is measured to the face of the nut that it reaches first",
        ["nut", "!grip"],
        |nut: HexNut, grip: Length| Medium::Nut { nut, grip },
    );
    all.function(
        "check_fastener",
        "a requirement that a screw sits right: its head rests and lies flush, it clamps, enough of its thread holds, its tip has room, the material around and below it is thick enough, and no part blocks its tool. `at` is where the screw is measured from, see `seat_below`, and `into` the way that it goes. `under` is the part below the head, `last` the one with the thread, which may be the same, and `through` those between. `without` names parts that are not there yet, or the screw itself if the design has it. `thread` is the least length that holds, 1.5 diameters in plastic, 1 in metal and all of an insert or a nut. `wall` is 1.6mm, or what the maker of an insert asks for around it, `tip_room` a pitch, and `access` 40mm if they are not named",
        [
            "screw",
            "!at",
            "!into",
            "!under",
            "!last",
            "!medium",
            "!through",
            "!without",
            "!thread",
            "!wall",
            "!tip_room",
            "!tool",
            "!access",
            "!may_stand_out",
        ],
        check_fastener,
    );
    all.function(
        "check_spring",
        "a requirement that a compression spring does not buckle: it is at most 4 times as long as its coil is wide, or a post inside or a channel around it guides the rest. `at` is the middle of its foot on the part, and `up` the way to its other end, Z if it is not named. A guide may be off the coil by `play`, a tenth of its diameter if that is not named. No part may be in the room of the coil, but a flat face may hold the spring shorter. `without` names parts that do not count, such as the spring itself if the design has it",
        ["spring", "!at", "!on", "!up", "!play", "!without"],
        |own: StandardSpring,
         at: Point3,
         on: Part,
         up: Option<Direction>,
         play: Option<Length>,
         without: Option<List<Part>>| {
            let up = up.unwrap_or(Direction::Z);
            let without = without.map_or(Vec::new(), |own| own.0);
            let away: Vec<&Part> = without.iter().collect();
            let install = SpringInstall::new(own, at, up, &on).without(&away)?;
            let install = match play {
                Some(play) => install.with_play(play)?,
                None => install,
            };
            let sort = Sort::placed(Hardware::Spring, at, up);
            Ok(About::placed(Requirement::from(install), sort, &[&on]))
        },
    );
    all.function(
        "thread_flank_clearance",
        "the `clearance` for `threaded_rod` and `thread_cutter` that leaves this gap between the flanks, measured square to them: the gap over the sine of `half_angle`. That is the angle of a flank to a plane across the axis, 30deg for metric threads and if it is not named, and 15deg for trapezoidal ones",
        ["gap", "!half_angle"],
        |gap: Length, half_angle: Option<Angle>| {
            feruscad::thread_flank_clearance(gap, half_angle.unwrap_or(Angle::degrees(30.0)))
        },
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "each is a named parameter of a call"
)]
fn check_fastener(
    screw: Fastener,
    at: Point3,
    into: Direction,
    under: Part,
    last: Part,
    medium: Medium,
    through: Option<List<Part>>,
    without: Option<List<Part>>,
    thread: Option<Length>,
    wall: Option<Length>,
    tip_room: Option<Length>,
    tool: Option<DriveTool>,
    access: Option<Length>,
    may_stand_out: Option<bool>,
) -> Result<About<Requirement>> {
    let list = |own: Option<List<Part>>| own.map_or(Vec::new(), |own| own.0);
    let (through, without) = (list(through), list(without));
    let between: Vec<&Part> = through.iter().collect();
    let away: Vec<&Part> = without.iter().collect();
    let usual = FastenerRules::default();
    let rules = FastenerRules {
        engagement: thread,
        wall,
        tip_room,
        tool,
        access: access.unwrap_or(usual.access),
        may_stand_out: may_stand_out.unwrap_or(usual.may_stand_out),
    };
    let install = FastenerInstall::new(screw, at, into, &under, &last, medium)?
        .through(&between)?
        .without(&away)?
        .with_rules(rules)?;
    // the parts that hold it, and not those that it leaves out
    let mut about = vec![&under];
    about.extend(between);
    if last.name() != under.name() {
        about.push(&last);
    }
    let sort = Sort::placed(Hardware::Fastener, at, into);
    Ok(About::placed(install.into(), sort, &about))
}
