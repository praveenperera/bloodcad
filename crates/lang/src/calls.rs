//! What a model can call, for a reader who looks something up

use crate::check::{CORE, CoreFunction};
use feruscad::FaultCode;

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
    /// The parameters whose names a call always writes, unless the value stands before a dot
    pub always_named: Vec<String>,
    /// Whether the values without names go by their order
    pub in_order: bool,
}

impl CallInfo {
    /// Something without parameters that need a word
    fn plain(signature: String, doc: String) -> Self {
        Self {
            signature,
            doc,
            always_named: Vec::new(),
            in_order: false,
        }
    }

    fn of(function: &Function, signature: String) -> Self {
        let named = function.parameters.iter().filter(|own| own.name_needed);
        Self {
            always_named: named.map(|own| own.name.to_string()).collect(),
            in_order: function.in_order,
            ..Self::plain(signature, function.doc.into())
        }
    }

    /// The functions of the language itself all go by their order
    fn of_core(own: &CoreFunction) -> Self {
        Self {
            in_order: own.names().count() > 1,
            ..Self::plain(own.signature.into(), own.doc.into())
        }
    }

    /// Which values need their names, if there is something to say about it
    pub fn names_text(&self) -> Option<String> {
        let named = self.always_named.join(", ");
        match (self.in_order, self.always_named.is_empty()) {
            (false, true) => None,
            (false, false) => Some(format!("always by name: {named}")),
            (true, true) => Some("values without names go in this order".into()),
            (true, false) => Some(format!(
                "values without names go in this order, and always by name: {named}"
            )),
        }
    }
}

/// Everything that a model can use, or what fits a search
///
/// The name of a type finds the calls that work on it and those that make it. Any other word is searched in names, and
/// [`calls_that_tell`] has the others whose text has it. A call can also stand as a model writes it, such as `printer.hole`
pub fn calls(search: Option<&str>) -> Vec<CallInfo> {
    let registry = sdk::registry();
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
            .map(|case| CallInfo::of(case, format!("{word}{}", case_text(case))));
        // too many to list beside all calls, so they come with their type only
        let is_fault = ty == WhichFault::ty();
        let faults = FaultCode::ALL
            .iter()
            .filter(|_| is_fault)
            .map(|code| CallInfo::plain(format!("{word}.{code:?}"), code.meaning().into()))
            .chain(is_fault.then(|| {
                CallInfo::plain(
                    format!("{word}.Refused"),
                    "The model refused something by itself, with `fault(..)` or `ensure(..)`"
                        .into(),
                )
            }));
        let parts = registry.open_parts().filter(|(own, ..)| **own == ty);
        let parts = parts.map(|(_, _, signature, doc)| CallInfo::plain(signature, doc.into()));
        let on = registry.functions().iter().filter(|own| works(own));
        let core = CORE.iter().filter(|own| own.takes(&ty));
        let core = core.map(CallInfo::of_core);
        return makes
            .map(|own| CallInfo::of(own, own.signature()))
            .chain(cases)
            .chain(faults)
            .chain(parts)
            .chain(on.map(|own| CallInfo::of(own, own.signature())))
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

/// Every call with its name
fn everything() -> Vec<(String, CallInfo)> {
    let registry = sdk::registry();
    let functions = registry
        .functions()
        .iter()
        .map(|own| (own.name.to_string(), CallInfo::of(own, own.signature())));
    let cases = registry.cases().map(|(ty, case)| {
        let call = CallInfo::of(case, format!("{ty}{}", case_text(case)));
        (case.name.to_string(), call)
    });
    let parts = registry.open_parts().map(|(_, name, signature, doc)| {
        let call = CallInfo::plain(signature, doc.into());
        (name.to_string(), call)
    });
    let constants = registry.constants().map(|(name, doc, ty)| {
        let call = CallInfo::plain(format!("{name}: {ty}"), doc.into());
        (name.to_string(), call)
    });
    let core = CORE
        .iter()
        .map(|own| (own.name.to_string(), CallInfo::of_core(own)));
    let print = CallInfo::plain(
        "dbg(value: T) -> T".into(),
        "prints a value with its place in the text, and gives it back".into(),
    );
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
            "`feruscad calls` leaves out {missing:?}"
        );
    }
}
