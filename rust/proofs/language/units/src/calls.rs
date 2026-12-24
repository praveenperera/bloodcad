//! Every call of the SDK without a single name, to see which values could change places without a word

use std::collections::BTreeSet;

use bloodcad_lang::diagnostic::Diagnostic;

use crate::model;

/// Calls of values that go in order without a name. Their docs say so, or they are the same both ways
const IN_ORDER: &[&str] = &[
    "atan2",
    "clamp",
    "distance_to",
    "div",
    "hypot",
    "max",
    "min",
    "pow",
    "rgb",
    "side",
    "within",
];

/// Open faults: calls that should ask for names and do not. Each has a test of its own that is left out until it is mended
const OPEN: &[&str] = &["DrillHead.Counterbore"];

/// Types that are numbers, sizes or places. Two shapes in one call are told apart by the dot, as in `body.cut(hole)`
const VALUES: &[&str] = &[
    "Angle",
    "Area",
    "Density",
    "Force",
    "Int",
    "Length",
    "Mass",
    "Number",
    "Point2",
    "Point3",
    "Pressure",
    "Temperature",
    "Time",
    "Torque",
    "Volume",
];

/// A call as `bloodcad calls` shows it
struct Call {
    text: String,
    name: String,
    /// What each parameter takes, without the `Option` around it
    types: Vec<String>,
}

/// Which calls take two values that fit each other's places
#[derive(Debug, Default)]
pub struct Swaps {
    /// Calls with such a pair that ask for a name
    pub refused: usize,
    /// Calls with such a pair that ask for none, and are not known to go in order
    pub taken: Vec<String>,
    /// Calls with such a pair that have another problem, so nothing is said about them
    pub unclear: Vec<String>,
}

/// Tries all calls with these signatures
pub fn swaps<'a>(signatures: impl Iterator<Item = &'a str>) -> Swaps {
    let calls: Vec<Call> = signatures
        .filter_map(Call::read)
        .filter(Call::has_pair)
        .collect();
    let mut found = Swaps::default();
    for call in &calls {
        // one model for each, as a wrong text or a limit of errors would hide what comes behind it
        let (_, errors) = model::refusals(&call.around());
        let codes: BTreeSet<&str> = errors.iter().map(Diagnostic::code_text).collect();
        if codes.contains("unnamed_argument") {
            found.refused += 1;
        } else if codes.is_empty() {
            let name = call.name.as_str();
            if !IN_ORDER.contains(&name) && !OPEN.contains(&name) {
                found.taken.push(call.text.clone());
            }
        } else {
            found.unclear.push(format!("{}: {codes:?}", call.text));
        }
    }
    found
}

impl Call {
    /// Takes `name(first: Length, second: Option<Angle>) -> Drawing` apart. A `T` or a `Q` stands for any type, so a length does
    fn read(signature: &str) -> Option<Self> {
        let (name, rest) = signature.split_once('(')?;
        let mut depth = 0_usize;
        let mut parameters = vec![String::new()];
        let mut last = ' ';
        for now in rest.chars() {
            match now {
                '(' | '<' => depth += 1,
                ')' if depth == 0 => break,
                ')' => depth -= 1,
                '>' if last != '-' => depth -= 1,
                ',' if depth == 0 => {
                    parameters.push(String::new());
                    last = now;
                    continue;
                }
                _ => {}
            }
            last = now;
            parameters.last_mut()?.push(now);
        }
        let types = parameters.iter().filter_map(|parameter| {
            let (_, ty) = parameter.split_once(": ")?;
            // a value and what stands for it when it is gone are told apart by their types
            if ty == "Option<T>" {
                return Some("Option<Length>".to_string());
            }
            let ty = ty
                .strip_prefix("Option<")
                .map_or(ty, |own| &own[..own.len() - 1]);
            Some(ty.replace("<T>", "<Length>").replace("(T", "(Length"))
        });
        let types = types.map(|ty| {
            if ty == "T" || ty == "Q" {
                "Length".to_string()
            } else {
                ty
            }
        });
        Some(Self {
            text: signature.to_string(),
            name: name.to_string(),
            types: types.collect(),
        })
    }

    /// Whether a value of one parameter fits another one
    fn has_pair(&self) -> bool {
        let fits =
            |a: &str, b: &str| VALUES.contains(&a) && (a == b || (a == "Int" && b == "Number"));
        self.types.iter().enumerate().any(|(at, a)| {
            self.types[at + 1..]
                .iter()
                .any(|b| fits(a, b) || fits(b, a))
        })
    }

    fn is_case(&self) -> bool {
        self.name.contains('.')
    }

    /// A function that makes the call with values whose names say nothing
    fn around(&self) -> String {
        let given = self.types.iter().enumerate();
        let given: Vec<String> = given.map(|(own, ty)| format!("v{own}: {ty}")).collect();
        let mut values: Vec<String> = (0..self.types.len()).map(|own| format!("v{own}")).collect();
        // a case of an enum has nothing before its dot, and its first value could be any other one too
        let start = if self.is_case() {
            self.name.clone()
        } else {
            format!("{}.{}", values.remove(0), self.name)
        };
        format!(
            "fn call({}) -> Int {{ let _ = {start}({})\n1 }}\n",
            given.join(", "),
            values.join(", ")
        )
    }
}
