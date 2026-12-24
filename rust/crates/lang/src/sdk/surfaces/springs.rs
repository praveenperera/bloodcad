//! Springs that are pushed, pulled or turned

use bloodcad::{
    CompressionSpring, ExtensionSpring, Hand, Length, Result, Solid, SpringEnds, SpringRise,
    SpringShape, SpringWire, TorsionSpring, Wire,
};

use crate::host::Registry;

/// What is at an end of a spring that is pulled
///
/// The SDK has an `Option` there. Here an argument that is left out means the usual hook, so an end without one needs a name
enum SpringHook {
    Loop {
        across: Option<Length>,
        opening: Option<Length>,
    },
    Off,
}

impl SpringHook {
    fn over(self, usual: Option<bloodcad::SpringHook>) -> Option<bloodcad::SpringHook> {
        match self {
            Self::Loop { across, opening } => {
                let usual = usual.unwrap_or_default();
                Some(bloodcad::SpringHook {
                    across,
                    opening: opening.unwrap_or(usual.opening),
                })
            }
            Self::Off => None,
        }
    }
}

/// A spring that is wound, with its solid made already, so that one `?` answers for all of it
struct Spring {
    solid: Solid,
    free_length: Length,
    solid_length: Length,
    pitch: Length,
    path: Wire,
}

impl Spring {
    fn made(spring: Result<bloodcad::Spring>) -> Result<Self> {
        let spring = spring?;
        Ok(Self {
            solid: spring.solid()?,
            free_length: spring.free_length(),
            solid_length: spring.solid_length(),
            pitch: spring.pitch(),
            path: spring.path(),
        })
    }
}

choices! {
    // the SDK calls the second one `Flat`. A model that writes `.Flat` alone means the joint of two pieces, and goes on to do so
    SpringWire {
        "round wire of this diameter" Round(diameter: Length) [Self::Round(diameter)];
        "flat wire, with its size across the axis of the spring and along it" Strip(width: Length, height: Length) [Self::Flat { width, height }];
    }
    SpringRise {
        "from the middle of a coil to the middle of the next one" Pitch(pitch: Length) [Self::Pitch(pitch)];
        "the length without a load, from end to end" Length(length: Length) [Self::Length(length)];
    }
    SpringShape {
        "the same width all the way" Even() [Self::Even];
        "a cone, with the diameter of the coil at its top" Cone(top: Length) [Self::Cone { top }];
        "a barrel, or an hourglass if this diameter halfway up is less than that at the ends" Barrel(middle: Length) [Self::Barrel { middle }];
    }
    SpringEnds {
        "the coils run out at their pitch" Open() [Self::Open];
        "open, and cut flat through the middle of the wire at its tip" OpenGround() [Self::OpenGround];
        "one more turn at each end lies on its neighbor and is joined to it" Closed() [Self::Closed];
        "closed, and cut flat, so that the spring stands on its own" ClosedGround() [Self::ClosedGround];
    }
    SpringHook {
        "a loop that stands upright over the axis, `across` in diameter or as wide as the coil without it. It is hung in through the gap `opening`, of 3 mm if nothing else is said"
            Loop(across: Option<Length>, opening: Option<Length>) [Self::Loop { across, opening }];
        "none, and the wire ends where the coil does" Off() [Self::Off];
    }
}

records! {
    Spring {
        "the spring as one body" solid: Solid;
        "the length without a load, from end to end. With hooks it is between their insides" free_length: Length;
        "the length once all coils touch, measured in the same way" solid_length: Length;
        "from the middle of a coil to the middle of the next one, away from closed ends" pitch: Length;
        "the middle of the wire, from the bottom to the top" path: Wire;
    }
}

pub(super) fn register(all: &mut Registry) {
    all.open::<SpringWire>();
    all.open::<SpringRise>();
    all.open::<SpringShape>();
    all.open::<SpringEnds>();
    all.open::<SpringHook>();
    all.open::<Spring>();
    all.function(
        "compression_spring",
        "a spring that is pushed together. It stands on the ground around the z axis, as in `compression_spring(wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Length(40mm))?.solid`. `coil` is the diameter at the bottom, from the middle of the wire to the middle of the wire. `turns` are those that move, and closed ends add one each. It is right-handed and has ends that are closed and cut flat, if nothing else is said",
        ["!wire", "!coil", "!turns", "!rise", "!shape", "!ends", "!hand"],
        |wire: SpringWire, coil: Length, turns: f64, rise: SpringRise, shape: Option<SpringShape>, ends: Option<SpringEnds>, hand: Option<Hand>| {
            let usual = CompressionSpring::new(wire, coil, turns, rise);
            let sizes = CompressionSpring {
                shape: shape.unwrap_or(usual.shape),
                ends: ends.unwrap_or(usual.ends),
                hand: hand.unwrap_or(usual.hand),
                ..usual
            };
            Spring::made(sizes.wind())
        },
    );
    all.function(
        "extension_spring",
        "a spring that is pulled apart, of round wire around the z axis, with its lowest point on the ground. `wire` and `coil` are diameters. `gap` is the space between its coils, of 0.4 mm if nothing else is said, as printed coils that touch would fuse. It has a hook at each end, unless `lower` or `upper` is `.Off`",
        ["!wire", "!coil", "!turns", "!gap", "!lower", "!upper", "!hand"],
        |wire: Length, coil: Length, turns: f64, gap: Option<Length>, lower: Option<SpringHook>, upper: Option<SpringHook>, hand: Option<Hand>| {
            let usual = ExtensionSpring::new(wire, coil, turns);
            let sizes = ExtensionSpring {
                gap: gap.unwrap_or(usual.gap),
                lower: lower.map_or(usual.lower, |own| own.over(usual.lower)),
                upper: upper.map_or(usual.upper, |own| own.over(usual.upper)),
                hand: hand.unwrap_or(usual.hand),
                ..usual
            };
            Spring::made(sizes.wind())
        },
    );
    all.function(
        "torsion_spring",
        "a spring that is wound up by its two straight legs, around the z axis, with its lowest point on the ground. The turns decide the angle between the legs: after 5.25 turns they stand at a right angle. A leg of zero is left out. `gap` is the space between its coils, of 0.4 mm if nothing else is said",
        ["!wire", "!coil", "!turns", "!lower_leg", "!upper_leg", "!gap", "!hand"],
        |wire: SpringWire, coil: Length, turns: f64, lower_leg: Length, upper_leg: Length, gap: Option<Length>, hand: Option<Hand>| {
            let usual = TorsionSpring::new(wire, coil, turns, lower_leg);
            let sizes = TorsionSpring {
                upper_leg,
                gap: gap.unwrap_or(usual.gap),
                hand: hand.unwrap_or(usual.hand),
                ..usual
            };
            Spring::made(sizes.wind())
        },
    );
}
