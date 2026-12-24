//! What a model can call, for a reader who looks something up

use crate::check::CORE;
use bloodcad::FaultCode;

use crate::host::{Function, Given as _, WhichFault};
use crate::sdk;
use crate::types::Type;

/// A call, a case or a value with a name
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallInfo {
    /// As a model would declare it, such as `extrude(drawing: Drawing, height: Length) -> Result<Solid>`
    pub signature: String,
    /// What it does
    pub doc: String,
}

/// Everything that a model can use, or what fits a search
///
/// The name of a type finds the calls that work on it and those that make it. Any other word is searched in names, and
/// [`calls_that_tell`] has the others whose text has it. A call can also stand as a model writes it, such as `printer.hole`
pub fn calls(search: Option<&str>) -> Vec<CallInfo> {
    let registry = sdk::registry();
    let of = |function: &Function, signature: String| CallInfo {
        signature,
        doc: function.doc.into(),
    };
    let Some(word) = search else {
        return everything().into_iter().map(|(_, call)| call).collect();
    };
    if let Some(ty) = Type::simple(word).or_else(|| registry.type_named(word)) {
        let gives = |result: &Type| match result {
            Type::Result(inner) | Type::List(inner) | Type::Option(inner) => **inner == ty,
            other => *other == ty,
        };
        let works = |function: &Function| {
            function
                .parameters
                .first()
                .is_some_and(|first| first.ty == ty || registry.widen(&ty, &first.ty).is_some())
        };
        let makes = registry
            .functions()
            .iter()
            .filter(|own| gives(&own.result) && !works(own));
        let cases = registry
            .cases_of(&ty)
            .map(|case| of(case, format!("{word}{}", case_text(case))));
        // too many to list beside all calls, so they come with their type only
        let is_fault = ty == WhichFault::ty();
        let faults = FaultCode::ALL
            .iter()
            .filter(|_| is_fault)
            .map(|code| CallInfo {
                signature: format!("{word}.{code:?}"),
                doc: code.meaning().into(),
            })
            .chain(
                is_fault.then(|| CallInfo {
                    signature: format!("{word}.Refused"),
                    doc: "The model refused something by itself, with `fault(..)` or `ensure(..)`"
                        .into(),
                }),
            );
        let parts = registry.open_parts().filter(|(own, ..)| **own == ty);
        let parts = parts.map(|(_, _, signature, doc)| CallInfo {
            signature,
            doc: doc.into(),
        });
        let on = registry.functions().iter().filter(|own| works(own));
        let core = CORE.iter().filter(|own| own.takes(&ty));
        let core = core.map(|own| CallInfo {
            signature: own.signature.into(),
            doc: own.doc.into(),
        });
        return makes
            .map(|own| of(own, own.signature()))
            .chain(cases)
            .chain(faults)
            .chain(parts)
            .chain(on.map(|own| of(own, own.signature())))
            .chain(core)
            .collect();
    }
    let word = word.to_lowercase();
    let all = everything();
    let named: Vec<CallInfo> = all
        .iter()
        .filter(|(name, _)| name.to_lowercase().contains(&word))
        .map(|(_, call)| call.clone())
        .collect();
    if !named.is_empty() {
        return named;
    }
    let name = bare(&word);
    all.into_iter()
        .filter(|(own, _)| own.to_lowercase() == name)
        .map(|(_, call)| call)
        .collect()
}

/// What to write for a call that has another name in other languages and CAD programs, such as `fillet`
pub fn known_elsewhere(name: &str) -> Option<&'static str> {
    crate::check::habit(&bare(name).to_lowercase())
}

/// The name in a call as a model writes it, such as `printer.hole` or `part.cut(..)`
fn bare(word: &str) -> &str {
    let name = word.split('(').next().unwrap_or_default();
    name.rsplit_once('.').map_or(name, |(_, name)| name)
}

/// Every call with its name
/// The calls with a word in their text or in their parameters, besides those that [`calls`] finds for it
///
/// There are none for a type, which would be in most of them
pub fn calls_that_tell(word: &str) -> Vec<CallInfo> {
    let is_type = Type::simple(word).is_some()
        || sdk::registry().type_named(word).is_some()
        || word.is_empty();
    if is_type {
        return Vec::new();
    }
    let found = calls(Some(word));
    let word = word.to_lowercase();
    let has = |text: &str| text.to_lowercase().contains(&word);
    everything()
        .into_iter()
        .map(|(_, call)| call)
        .filter(|call| (has(&call.doc) || has(&call.signature)) && !found.contains(call))
        .collect()
}

fn everything() -> Vec<(String, CallInfo)> {
    let registry = sdk::registry();
    let functions = registry.functions().iter().map(|own| {
        let call = CallInfo {
            signature: own.signature(),
            doc: own.doc.into(),
        };
        (own.name.to_string(), call)
    });
    let cases = registry.cases().map(|(ty, case)| {
        let call = CallInfo {
            signature: format!("{ty}{}", case_text(case)),
            doc: case.doc.into(),
        };
        (case.name.to_string(), call)
    });
    let parts = registry.open_parts().map(|(_, name, signature, doc)| {
        let call = CallInfo {
            signature,
            doc: doc.into(),
        };
        (name.to_string(), call)
    });
    let constants = registry.constants().map(|(name, doc, ty)| {
        let call = CallInfo {
            signature: format!("{name}: {ty}"),
            doc: doc.into(),
        };
        (name.to_string(), call)
    });
    let core = CORE.iter().map(|own| {
        let call = CallInfo {
            signature: own.signature.into(),
            doc: own.doc.into(),
        };
        (own.name.to_string(), call)
    });
    let print = CallInfo {
        signature: "dbg(value: T) -> T".into(),
        doc: "prints a value with its place in the text, and gives it back".into(),
    };
    functions
        .chain(cases)
        .chain(parts)
        .chain(constants)
        .chain(core)
        .chain([("dbg".to_string(), print)])
        .collect()
}

fn case_text(case: &Function) -> String {
    if case.parameters.is_empty() {
        return format!(".{}", case.name);
    }
    format!(".{}({})", case.name, case.parameters_text())
}

#[cfg(test)]
mod tests {
    use super::calls;
    use crate::sdk;
    use crate::types::Type;

    #[test]
    fn every_case_that_a_model_can_write_is_listed_with_a_text() {
        let mut seen = 0;
        let mut missing = Vec::new();
        for ty in sdk::registry().types() {
            let Type::Enum(choice) = &ty else { continue };
            let listed = calls(Some(&ty.to_string()));
            for case in &choice.cases {
                seen += 1;
                let name = format!("{ty}.{}", case.name);
                let is_listed = listed.iter().any(|call| {
                    let own = call.signature.split('(').next().unwrap_or_default();
                    own == name && !call.doc.is_empty()
                });
                if !is_listed {
                    missing.push(name);
                }
            }
        }
        assert!(seen > 100, "only {seen} cases");
        assert!(
            missing.is_empty(),
            "`bloodcad calls` leaves out {missing:?}"
        );
    }
}
