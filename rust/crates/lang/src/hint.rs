//! What the SDK advises, in the words of the language

use bloodcad::Fault;

/// What the SDK says to those who write Rust, and what works in a model or on the command line
const HERE: [(&str, &str); 5] = [
    (
        "take one of `solids`, or join them with `Solid::join_all`",
        "`parts()` gives its parts, and `solids()?` the bodies of a part. Take one of them, or join them with `join_all(solids)?`",
    ),
    ("`Brightness`", "`channel: .Brightness`"),
    ("`FrameBodies::Several`", "`bodies: .Several`"),
    ("`Off`", "`.Off`"),
    ("`export_anew`", "`--anew`"),
];

/// A hint of the SDK as it holds in a model
pub fn said_here(hint: &str) -> String {
    HERE.iter().fold(hint.to_string(), |hint, (rust, here)| {
        hint.replace(rust, here)
    })
}

/// All hints of a fault, if it has any
pub fn hint_of(fault: &Fault) -> Option<String> {
    let hints: Vec<String> = fault.hints.iter().map(|own| said_here(own)).collect();
    (!hints.is_empty()).then(|| hints.join(". "))
}
