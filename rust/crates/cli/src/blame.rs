//! Which of the changed sizes keeps a model from being built

use std::time::{Duration, Instant};

use bloodcad::FaultCode;
use bloodcad_lang::diagnostic::{Code, Diagnostic};
use bloodcad_lang::json::Json;

use crate::values::Sizes;

/// The most time to look for it
const MOST_TIME: Duration = Duration::from_secs(60);

/// What building with sizes at their defaults tells about a step that failed
#[derive(Debug, PartialEq, Eq)]
pub enum Blame {
    /// It works when any one of these has its default
    One(Vec<AtDefault>),
    /// It works with none of them alone at its default, and with all of them
    Together(Vec<String>),
    /// It fails with every size at its default too
    Model,
    /// A limit was used up before anything was found
    Unknown,
}

/// What came of one build with other sizes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tried {
    Built,
    Refused,
    /// It used up its time or another limit, so nobody knows whether these sizes work
    Unknown,
}

/// A size with the default that the model gives it
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtDefault {
    pub name: String,
    pub default: String,
}

/// Whether a limit ended a run
pub fn is_of_a_limit(problem: &Diagnostic) -> bool {
    match problem.code {
        Code::Geometry => problem.code_text() == FaultCode::OverBudget.as_str(),
        Code::TooManySteps | Code::TooMuchMemory | Code::ListTooLong | Code::TextTooLong => true,
        _ => false,
    }
}

/// Whether a size can be the cause, as the geometry or a number went wrong while the model ran
///
/// Words of the model itself tell their own reason, and a limit that is used up says nothing about a size
pub fn is_blamable(problems: &[Diagnostic]) -> bool {
    let mut errors = problems.iter().filter(|own| own.is_error());
    let is_of_a_number = |own: &Diagnostic| match own.code {
        Code::Geometry => !is_of_a_limit(own),
        Code::BadIndex | Code::NotFinite | Code::WholeTooLarge => true,
        _ => false,
    };
    matches!((errors.next(), errors.next()), (Some(own), None) if is_of_a_number(own))
}

/// Tries each changed size at its default, and then all of them. `build` says whether sizes give a design in some time
///
/// Nothing when no size is changed, as the model fails by itself then
pub fn blame(
    sizes: &Sizes,
    changed: &[AtDefault],
    build: &mut dyn FnMut(&Sizes, Duration) -> Tried,
) -> Option<Blame> {
    if changed.is_empty() {
        return None;
    }
    let start = Instant::now();
    let mut is_known = true;
    let mut is_built = |sizes: &Sizes| {
        let left = MOST_TIME.saturating_sub(start.elapsed());
        let tried = if left.is_zero() {
            Tried::Unknown
        } else {
            build(sizes, left)
        };
        is_known &= tried != Tried::Unknown;
        tried == Tried::Built
    };
    let mut found = Vec::new();
    for own in changed {
        let mut others = sizes.clone();
        others.retain(|(name, _)| *name != own.name);
        if is_built(&others) {
            found.push(own.clone());
        }
    }
    if !found.is_empty() {
        return Some(Blame::One(found));
    }
    // the only one that is changed was tried just now
    let is_together = changed.len() > 1 && {
        let mut none = sizes.clone();
        none.retain(|(name, _)| changed.iter().all(|own| own.name != *name));
        is_built(&none)
    };
    Some(if !is_known {
        Blame::Unknown
    } else if is_together {
        Blame::Together(changed.iter().map(|own| own.name.clone()).collect())
    } else {
        Blame::Model
    })
}

impl Blame {
    pub fn text(&self) -> String {
        match self {
            Self::One(sizes) => {
                let all: Vec<String> = sizes
                    .iter()
                    .map(|own| format!("{} at its default, {}", own.name, own.default))
                    .collect();
                format!(
                    "it works with {}. The cause may still be another number of that step, such as its tolerance",
                    all.join(", or with ")
                )
            }
            Self::Together(names) => format!(
                "several of the changed sizes do not go together: {}",
                names.join(", ")
            ),
            Self::Model => {
                "it fails with all sizes at their defaults too, so the model is wrong, or a file or a printer that it uses".into()
            }
            Self::Unknown => {
                "nobody knows which size it is, as builds with the defaults used up their time or another limit".into()
            }
        }
    }

    pub fn json(&self) -> Json {
        let none = Vec::new();
        let (kind, sizes) = match self {
            Self::One(sizes) => (
                "one_size",
                sizes
                    .iter()
                    .map(|own| {
                        Json::Object(vec![
                            ("name", own.name.as_str().into()),
                            ("default", own.default.as_str().into()),
                        ])
                    })
                    .collect(),
            ),
            Self::Together(names) => (
                "together",
                names
                    .iter()
                    .map(|own| Json::Object(vec![("name", own.as_str().into())]))
                    .collect(),
            ),
            Self::Model => ("the_model", none),
            Self::Unknown => ("unknown", none),
        };
        Json::Object(vec![
            ("cause", kind.into()),
            ("sizes", Json::List(sizes)),
            ("text", self.text().into()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::{AtDefault, Blame, Tried, blame};
    use crate::values::Sizes;

    fn sizes(all: &[&str]) -> Sizes {
        all.iter()
            .map(|own| ((*own).into(), "9mm".into()))
            .collect()
    }

    fn at_default(all: &[&str]) -> Vec<AtDefault> {
        all.iter()
            .map(|own| AtDefault {
                name: (*own).into(),
                default: "2mm".into(),
            })
            .collect()
    }

    fn built_if(is_built: bool) -> Tried {
        if is_built {
            Tried::Built
        } else {
            Tried::Refused
        }
    }

    /// What is blamed for sizes that build only without the ones of a rule
    fn blamed(all: &[&str], is_built: impl Fn(&[&str]) -> Tried) -> (Option<Blame>, usize) {
        let mut builds = 0;
        let found = blame(&sizes(all), &at_default(all), &mut |own, _| {
            builds += 1;
            let names: Vec<&str> = own.iter().map(|(name, _)| name.as_str()).collect();
            is_built(&names)
        });
        (found, builds)
    }

    #[test]
    fn a_size_that_works_at_its_default_is_named_with_it() {
        let (found, builds) = blamed(&["wall", "width"], |own| built_if(!own.contains(&"wall")));
        assert_eq!(builds, 2);
        assert_eq!(
            found.unwrap().text(),
            "it works with wall at its default, 2mm. The cause may still be another number of that step, such as its tolerance"
        );
        // either of two is enough
        let (found, _) = blamed(&["wall", "width"], |own| built_if(own.len() < 2));
        assert_eq!(found, Some(Blame::One(at_default(&["wall", "width"]))));
    }

    #[test]
    fn sizes_that_only_fail_together_are_told_apart_from_a_broken_model() {
        let (found, builds) = blamed(&["a", "b", "c"], |own| built_if(own.is_empty()));
        assert_eq!(builds, 4);
        assert_eq!(
            found.unwrap().text(),
            "several of the changed sizes do not go together: a, b, c"
        );
        let (found, builds) = blamed(&["a", "b"], |_| Tried::Refused);
        assert_eq!((found, builds), (Some(Blame::Model), 3));
        let (found, builds) = blamed(&["a"], |_| Tried::Refused);
        assert_eq!((found, builds), (Some(Blame::Model), 1));
        assert_eq!(blamed(&[], |_| Tried::Built), (None, 0));
    }

    #[test]
    fn a_build_that_a_limit_ended_never_blames_the_model() {
        for all in [&["a"][..], &["a", "b"]] {
            let (found, _) = blamed(all, |_| Tried::Unknown);
            assert_eq!(found, Some(Blame::Unknown));
        }
        // a size that works is still named
        let (found, _) = blamed(&["a", "b"], |own| match own {
            ["b"] => Tried::Built,
            _ => Tried::Unknown,
        });
        assert_eq!(found, Some(Blame::One(at_default(&["a"]))));
        // and without that, sizes that work together do not say that each alone fails
        let (found, _) = blamed(&["a", "b"], |own| match own {
            [] => Tried::Built,
            _ => Tried::Unknown,
        });
        assert_eq!(found, Some(Blame::Unknown));
    }
}
