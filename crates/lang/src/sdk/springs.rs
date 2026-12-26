//! Screw threads and springs

use feruscad::{
    CompressionSpring, ExtensionSpring, Hand, Length, Quantity, RidgeOptions, Solid, Spring,
    SpringEnds, SpringHook, SpringRise, SpringShape, SpringWire, ThreadOptions, ThreadSize,
    TorsionSpring,
};

use super::Describe;
use crate::host::Registry;

/// How an extension spring ends
#[derive(Clone, Copy, Debug)]
pub enum SpringTip {
    /// A loop that stands upright over the axis
    Loop(SpringHook),
    /// The wire ends where the coil does
    Plain,
}

impl SpringTip {
    fn hook(wish: Option<Self>) -> Option<SpringHook> {
        match wish {
            None => Some(SpringHook::default()),
            Some(Self::Loop(hook)) => Some(hook),
            Some(Self::Plain) => None,
        }
    }
}

impl Describe for SpringTip {
    fn describe(&self) -> String {
        match self {
            Self::Loop(hook) => format!("Loop(opening: {})", Quantity::from(hook.opening)),
            Self::Plain => "Plain".into(),
        }
    }
}

impl Describe for SpringWire {
    fn describe(&self) -> String {
        match *self {
            Self::Round(across) => format!("Round({})", Quantity::from(across)),
            Self::Flat { width, height } => {
                format!(
                    "Flat({}, {})",
                    Quantity::from(width),
                    Quantity::from(height)
                )
            }
        }
    }
}

impl Describe for SpringRise {
    fn describe(&self) -> String {
        match *self {
            Self::Pitch(pitch) => format!("Pitch({})", Quantity::from(pitch)),
            Self::Length(length) => format!("Length({})", Quantity::from(length)),
        }
    }
}

impl Describe for SpringShape {
    fn describe(&self) -> String {
        match *self {
            Self::Even => "Even".into(),
            Self::Cone { top } => format!("Cone({})", Quantity::from(top)),
            Self::Barrel { middle } => format!("Barrel({})", Quantity::from(middle)),
        }
    }
}

impl Describe for Spring {
    fn describe(&self) -> String {
        format!("Spring({} long)", Quantity::from(self.free_length()))
    }
}

pub(super) fn register(all: &mut Registry) {
    all.case::<Hand, _, _>(
        "Right",
        "as common screws turn: counterclockwise on the way up, seen from above",
        [],
        || Hand::Right,
    );
    all.case::<Hand, _, _>("Left", "the other way", [], || Hand::Left);
    threads(all);
    wires(all);
    springs(all);
}

/// A thread by the sizes that a model names
#[expect(
    clippy::too_many_arguments,
    reason = "each is a named parameter of a call"
)]
fn thread(
    diameter: Length,
    pitch: Length,
    length: Length,
    clearance: Length,
    crest: Option<f64>,
    root: Option<f64>,
    depth: Option<Length>,
    hand: Option<Hand>,
    lead_in: Option<bool>,
) -> (ThreadSize, ThreadOptions) {
    let usual = ThreadOptions::default();
    let size = ThreadSize {
        diameter,
        pitch,
        length,
        clearance,
    };
    let options = ThreadOptions {
        crest: crest.unwrap_or(usual.crest),
        root: root.unwrap_or(usual.root),
        depth,
        hand: hand.unwrap_or(usual.hand),
        lead_in: lead_in.unwrap_or(usual.lead_in),
    };
    (size, options)
}

const THREAD: [&str; 9] = [
    "!diameter",
    "!pitch",
    "!length",
    "!clearance",
    "!crest",
    "!root",
    "!depth",
    "!hand",
    "!lead_in",
];

fn threads(all: &mut Registry) {
    all.function(
        "threaded_rod",
        "a rod with a screw thread that stands on the origin, as in `threaded_rod(diameter: 12mm, pitch: 1.75mm, length: 20mm, clearance: 0.4mm)?` for M12. `clearance` is the gap to the hole on each side, and the rod gives up half of it. `crest` and `root` are the flats as parts of the pitch. `lead_in` slopes both ends, so that a nut finds its way. Threads print best upright, with a pitch of 1.5mm or more",
        THREAD,
        |diameter: Length,
         pitch: Length,
         length: Length,
         clearance: Length,
         crest: Option<f64>,
         root: Option<f64>,
         depth: Option<Length>,
         hand: Option<Hand>,
         lead_in: Option<bool>| {
            let (size, options) = thread(
                diameter, pitch, length, clearance, crest, root, depth, hand, lead_in,
            );
            Solid::threaded_rod(size, &options)
        },
    );
    all.function(
        "thread_cutter",
        "the solid to cut from a part for a threaded hole, standing on the origin. Give it the same sizes and the same `clearance` as the rod, and it adds the other half of the gap",
        THREAD,
        |diameter: Length,
         pitch: Length,
         length: Length,
         clearance: Length,
         crest: Option<f64>,
         root: Option<f64>,
         depth: Option<Length>,
         hand: Option<Hand>,
         lead_in: Option<bool>| {
            let (size, options) = thread(
                diameter, pitch, length, clearance, crest, root, depth, hand, lead_in,
            );
            Solid::thread_cutter(size, &options)
        },
    );
    all.function(
        "thread_ridge",
        "only the ridge of a thread on a round wall of this radius, for a cap or a jar. Join it to the wall, or cut it with `inward: true`. The middle of the tooth starts on x at the ground and climbs to `height`. `depth` is the height of the tooth, which is 0.6 of the pitch if it is not named, `half_width` half its width at the wall and `crest` half the width of its flat top",
        [
            "!radius", "!pitch", "!height", "!depth", "!half_width", "!crest", "!hand", "!inward",
        ],
        |radius: Length,
         pitch: Length,
         height: Length,
         depth: Option<Length>,
         half_width: Option<Length>,
         crest: Option<Length>,
         hand: Option<Hand>,
         inward: Option<bool>| {
            let usual = RidgeOptions::default();
            let options = RidgeOptions {
                depth,
                half_width,
                crest: crest.unwrap_or(usual.crest),
                hand: hand.unwrap_or(usual.hand),
                inward: inward.unwrap_or(usual.inward),
            };
            Solid::thread_ridge(radius, pitch, height, &options)
        },
    );
}

fn wires(all: &mut Registry) {
    all.widening(SpringWire::Round);
    all.case::<SpringWire, _, _>(
        "Round",
        "round wire of this diameter. A plain length means this",
        ["diameter"],
        |diameter: Length| SpringWire::Round(diameter),
    );
    all.case::<SpringWire, _, _>(
        "Flat",
        "rectangular wire, `width` across the axis of the spring and `height` along it",
        ["width", "height"],
        |width: Length, height: Length| SpringWire::Flat { width, height },
    );
    all.case::<SpringRise, _, _>(
        "Pitch",
        "from the middle of a coil to the middle of the next one",
        ["pitch"],
        |pitch: Length| SpringRise::Pitch(pitch),
    );
    all.case::<SpringRise, _, _>(
        "Length",
        "the length without a load, from end to end",
        ["length"],
        |length: Length| SpringRise::Length(length),
    );
    all.case::<SpringShape, _, _>("Even", "as wide all the way", [], || SpringShape::Even);
    all.case::<SpringShape, _, _>(
        "Cone",
        "a cone, with the diameter of the coil at its top",
        ["top"],
        |top: Length| SpringShape::Cone { top },
    );
    all.case::<SpringShape, _, _>(
        "Barrel",
        "a barrel, or an hourglass if the diameter halfway up is less than that at both ends",
        ["middle"],
        |middle: Length| SpringShape::Barrel { middle },
    );
    all.case::<SpringEnds, _, _>("Open", "the coils run out at their pitch", [], || {
        SpringEnds::Open
    });
    all.case::<SpringEnds, _, _>(
        "OpenGround",
        "open, and cut flat through the middle of the wire at its tip",
        [],
        || SpringEnds::OpenGround,
    );
    all.case::<SpringEnds, _, _>(
        "Closed",
        "one more turn at each end lies on its neighbor and is joined to it",
        [],
        || SpringEnds::Closed,
    );
    all.case::<SpringEnds, _, _>(
        "ClosedGround",
        "closed, and cut flat, so that the spring stands on its own",
        [],
        || SpringEnds::ClosedGround,
    );
    all.case::<SpringTip, _, _>(
        "Loop",
        "a loop that stands upright over the axis. It is as wide as the coil and has a gap of 3mm if nothing else is named",
        ["!across", "!opening"],
        |across: Option<Length>, opening: Option<Length>| {
            SpringTip::Loop(SpringHook {
                across,
                opening: opening.unwrap_or(SpringHook::default().opening),
            })
        },
    );
    all.case::<SpringTip, _, _>("Plain", "the wire ends where the coil does", [], || {
        SpringTip::Plain
    });
}

fn springs(all: &mut Registry) {
    all.function(
        "compression_spring",
        "a spring that is pushed together, around z on the ground, as in `compression_spring(wire: 2mm, coil: 16mm, turns: 5, rise: .Length(40mm))?`. `coil` is the diameter from the middle of the wire to the middle of the wire, at the bottom. `turns` counts those that move, and closed ends add one each. Its ends are closed and cut flat if `ends` is not named",
        [
            "!wire", "!coil", "!turns", "!rise", "!shape", "!ends", "!hand",
        ],
        |wire: SpringWire,
         coil: Length,
         turns: f64,
         rise: SpringRise,
         shape: Option<SpringShape>,
         ends: Option<SpringEnds>,
         hand: Option<Hand>| {
            let usual = CompressionSpring::new(wire, coil, turns, rise);
            CompressionSpring {
                shape: shape.unwrap_or(usual.shape),
                ends: ends.unwrap_or(usual.ends),
                hand: hand.unwrap_or(usual.hand),
                ..usual
            }
            .wind()
        },
    );
    all.function(
        "extension_spring",
        "a spring that is pulled apart, of round wire around z, with a loop at each end if nothing else is named. `gap` is the space between its coils, which is 0.4mm if it is not named, as printed coils that touch fuse",
        [
            "!wire", "!coil", "!turns", "!gap", "!lower", "!upper", "!hand",
        ],
        |wire: Length,
         coil: Length,
         turns: f64,
         gap: Option<Length>,
         lower: Option<SpringTip>,
         upper: Option<SpringTip>,
         hand: Option<Hand>| {
            let usual = ExtensionSpring::new(wire, coil, turns);
            ExtensionSpring {
                gap: gap.unwrap_or(usual.gap),
                lower: SpringTip::hook(lower),
                upper: SpringTip::hook(upper),
                hand: hand.unwrap_or(usual.hand),
                ..usual
            }
            .wind()
        },
    );
    all.function(
        "torsion_spring",
        "a spring that is wound up by two straight legs, around z on the ground. The lower leg comes in along y and meets the coil on x. The turns decide where the upper one leaves: after 5.25 turns it stands at a right angle to the lower one. A leg of 0mm is left out",
        [
            "!wire",
            "!coil",
            "!turns",
            "!lower_leg",
            "!upper_leg",
            "!gap",
            "!hand",
        ],
        |wire: SpringWire,
         coil: Length,
         turns: f64,
         lower_leg: Length,
         upper_leg: Length,
         gap: Option<Length>,
         hand: Option<Hand>| {
            let usual = TorsionSpring::new(wire, coil, turns, lower_leg);
            TorsionSpring {
                upper_leg,
                gap: gap.unwrap_or(usual.gap),
                hand: hand.unwrap_or(usual.hand),
                ..usual
            }
            .wind()
        },
    );
    all.function(
        "free_length",
        "its length without a load, from end to end, or between the insides of the loops of an extension spring",
        ["spring"],
        |own: Spring| own.free_length(),
    );
    all.function(
        "solid_length",
        "its length once all coils touch",
        ["spring"],
        |own: Spring| own.solid_length(),
    );
    all.function(
        "pitch",
        "from the middle of a coil to the middle of the next one, away from closed ends",
        ["spring"],
        |own: Spring| own.pitch(),
    );
    all.function(
        "path",
        "the middle of its wire, from the bottom to the top",
        ["spring"],
        |own: Spring| own.path(),
    );
    all.function(
        "solid",
        "the spring as a solid",
        ["spring"],
        |own: Spring| own.solid(),
    );
}
