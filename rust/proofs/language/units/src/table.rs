//! The table of all pairs of types in all places, from the real checker, beside what the rules say

use std::collections::BTreeMap;

use feruscad_lang::diagnostic::Diagnostic;

use crate::model;
use crate::places::Place;
use crate::rules::{Type, types};

/// How many functions stand in one model, so that a wrong one is soon found
const AT_ONCE: usize = 200;

/// One place with types for its values
struct Case {
    place: &'static Place,
    names: [&'static str; 2],
    types: [Type; 2],
}

/// What the function of a case declares as its type
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// Nothing: the value is dropped, so that all errors are about the place itself
    Nothing,
    /// The type that the rules give
    Right,
    /// Another type
    Wrong,
}

impl Case {
    fn gives(&self) -> Option<Type> {
        (self.place.gives)(self.types[0], self.types[1])
    }

    /// The function around the place, in one line, with the types that only this case needs
    fn text(&self, at: usize, asked: Asked) -> String {
        let [a, b] = self.names;
        let body = self.body(at);
        let (gives, body) = match (asked, self.gives()) {
            (Asked::Nothing, _) | (_, None) => ("Int".to_string(), format!("let _ = {body}\n1")),
            (Asked::Right, Some(own)) => (own.to_string(), body),
            (Asked::Wrong, Some(own)) => (wrong_for(own).to_string(), body),
        };
        let parameter = |name: &str, own: Type, ty: &str| match own {
            Type::Zero => String::new(),
            _ => format!("{name}: {ty}, "),
        };
        let given = format!(
            "{}{}yes: Bool",
            parameter("a", self.types[0], a),
            parameter("b", self.types[1], b)
        );
        let mut items = String::new();
        if self.place.text.contains("same(") {
            items += &format!("fn same_{at}(first: {a}, second: {a}) -> {a} {{ second }}\n");
        }
        if self.place.text.contains("Held(") {
            items += &format!("struct Held{at} {{ first: {a}, second: {a} }}\n");
        }
        if self.place.text.contains("Case.") {
            items += &format!(
                "enum Case{at} {{ Both(first: {a}, second: {a}), Neither }}\nfn taken_{at}(own: Case{at}) -> Int {{ 1 }}\n"
            );
        }
        format!("{items}fn case_{at}({given}) -> {gives} {{ {body} }}\n")
    }

    /// The text of the place with its names of this case
    fn body(&self, at: usize) -> String {
        let text = self
            .place
            .text
            .replace("same(", &format!("same_{at}("))
            .replace("taken(", &format!("taken_{at}("))
            .replace("Held(", &format!("Held{at}("))
            .replace("Case.", &format!("Case{at}."));
        let mut body = String::new();
        let mut last = ' ';
        let mut rest = text.chars().peekable();
        while let Some(now) = rest.next() {
            let is_alone = !last.is_alphanumeric()
                && last != '_'
                && !rest
                    .peek()
                    .is_some_and(|next| next.is_alphanumeric() || *next == '_');
            match now {
                'A' if is_alone => body += self.names[0],
                'a' if is_alone && self.types[0] == Type::Zero => body.push('0'),
                'b' if is_alone && self.types[1] == Type::Zero => body.push('0'),
                _ => body.push(now),
            }
            last = now;
        }
        body
    }
}

/// A type that the value does not have, and that it also does not fit
fn wrong_for(own: Type) -> Type {
    match own {
        // a whole number would fit a fraction, but not the other way round
        Type::Of(powers) if Type::Of(powers) == Type::NUMBER => Type::Whole,
        Type::Whole => Type::ANGLE,
        // a zero fits all quantities
        Type::Zero => Type::Truth,
        _ => Type::NUMBER,
    }
}

/// How a table came out
#[derive(Debug, Default)]
pub struct Found {
    /// Cases of each place: taken, and refused
    pub counts: BTreeMap<&'static str, (usize, usize)>,
    /// Where the checker and the rules do not agree
    pub differences: Vec<String>,
    /// How often each code of an error stood at a refusal
    pub codes: BTreeMap<String, usize>,
}

/// Every place with every pair of types, and with a bare zero on either side
pub fn compare(pairs: &'static [Place], singles: &'static [Place]) -> Found {
    let mut own = types();
    own.push(("0", Type::Zero));
    let mut cases = Vec::new();
    for place in pairs {
        for a in &own {
            for b in &own {
                // two zeros have no unit, and a declared type cannot be a zero
                let is_named = place.text.contains(['A', 'H', 'C']) || place.text.contains("same(");
                if a.1 == Type::Zero && (is_named || b.1 == Type::Zero) {
                    continue;
                }
                cases.push(case(place, a, b));
            }
        }
    }
    for place in singles {
        cases.extend(own.iter().map(|a| case(place, a, a)));
    }

    let mut found = Found::default();
    for some in cases.chunks(AT_ONCE) {
        for asked in [Asked::Nothing, Asked::Right, Asked::Wrong] {
            look(some, asked, &mut found);
        }
    }
    found
}

fn case(place: &'static Place, a: &(&'static str, Type), b: &(&'static str, Type)) -> Case {
    Case {
        place,
        names: [a.0, b.0],
        types: [a.1, b.1],
    }
}

fn look(cases: &[Case], asked: Asked, found: &mut Found) {
    let mut items = String::new();
    let mut ends = Vec::new();
    for (at, case) in cases.iter().enumerate() {
        items += &case.text(at, asked);
        ends.push(items.len());
    }
    let (source, errors) = model::refusals(&items);
    let before = source.text().find(&items).unwrap_or_default();
    let mut of_case: Vec<Vec<&Diagnostic>> = cases.iter().map(|_| Vec::new()).collect();
    for error in &errors {
        let start = error.span.start as usize;
        let at = ends.partition_point(|end| before + end <= start);
        match of_case.get_mut(at) {
            Some(own) => own.push(error),
            None => found
                .differences
                .push(format!("an error outside of all cases: {}", error.message)),
        }
    }

    for ((at, case), errors) in cases.iter().enumerate().zip(of_case) {
        let is_sound = case.gives().is_some();
        let has_to_pass = is_sound && asked != Asked::Wrong;
        if has_to_pass != errors.is_empty() {
            let said = errors
                .first()
                .map_or("taken", |error| error.message.as_str());
            found.differences.push(format!(
                "{} with {} and {}, {asked:?}: rules give {:?}, checker says: {said}",
                case.body(at),
                case.names[0],
                case.names[1],
                case.gives().map(|own| own.to_string()),
            ));
        }
        if asked == Asked::Nothing {
            let (taken, refused) = found.counts.entry(case.place.text).or_default();
            *(if errors.is_empty() { taken } else { refused }) += 1;
            for error in &errors {
                *found
                    .codes
                    .entry(error.code_text().to_string())
                    .or_default() += 1;
            }
        }
    }
}
