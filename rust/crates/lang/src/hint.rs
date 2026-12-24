//! What the SDK advises, in the words of the language

use bloodcad::{Fault, FaultCode};

/// The usual reason why a drawing crosses its axis: it lies on the ground, and the axis is upright
const HALF: &str = "a turned part takes half of its section, with the distance from the axis as x and the height as y: `half.revolve(around: Z, on: FRONT)?`";

/// What the SDK says to those who write Rust, and what works in a model or on the command line
const HERE: [(&str, &str); 6] = [
    (
        "take one of `solids`, or join them with `Solid::join_all`",
        "`parts()` gives its parts, and `solids()?` the bodies of a part. Take one of them, or join them with `join_all(solids)?`",
    ),
    ("`Brightness`", "`channel: .Brightness`"),
    ("`FrameBodies::Several`", "`bodies: .Several`"),
    ("`Off`", "`.Off`"),
    ("`export_anew`", "`--anew`"),
    (
        "such as with `Seat::axis`",
        "as in `axis(through: place, along: Z).seat(of: lid)`",
    ),
];

/// A hint of the SDK as it holds in a model
pub fn said_here(hint: &str) -> String {
    HERE.iter().fold(hint.to_string(), |hint, (rust, here)| {
        hint.replace(rust, here)
    })
}

/// All hints of a fault, if it has any
pub fn hint_of(fault: &Fault) -> Option<String> {
    let mut hints: Vec<String> = fault.hints.iter().map(|own| said_here(own)).collect();
    if hints.is_empty() && fault.code == FaultCode::CrossesAxis {
        hints.push(HALF.into());
    }
    (!hints.is_empty()).then(|| hints.join(". "))
}
