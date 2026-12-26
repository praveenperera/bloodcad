//! Commands that build nothing: the formatter, the explanations, the list of calls and what is in a file

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use feruscad::{Budget, Fault, StepFile};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;
use feruscad_lang::source::Source;
use feruscad_lang::{
    CallInfo, Explanation, Limits, calls as calls_of, calls_that_tell, codes,
    explain as explanation_of, format, known_elsewhere,
};

use crate::file::{read, replace};
use crate::show::{failure, failure_of, file_hint, line};
use crate::{Answer, End};

/// What came of one file
enum Formatted {
    Same,
    Changed,
    /// It has errors, so it stays as it is
    Refused(Vec<Json>, String),
    /// The file cannot be read or written
    Failed(Code, String),
}

pub fn fmt(files: &[PathBuf], only_check: bool, json: bool) -> Answer {
    let mut text = String::new();
    let mut rows = Vec::new();
    let mut end = End::Done;
    for path in files {
        let name = path.display().to_string();
        let (state, problems) = match format_file(path, &name, only_check) {
            Formatted::Same => ("same", Vec::new()),
            Formatted::Changed => {
                let words = if only_check {
                    "would change"
                } else {
                    "formatted"
                };
                let _ = writeln!(text, "{words}: {name}");
                if only_check {
                    end = worse(end, End::Refused);
                }
                ("changed", Vec::new())
            }
            Formatted::Refused(problems, shown) => {
                text += &shown;
                end = worse(end, End::Refused);
                ("refused", problems)
            }
            Formatted::Failed(code, why) => {
                let code = code.text();
                let _ = writeln!(text, "error[{code}]: {name}: {why}");
                end = worse(end, End::Failed);
                (
                    "failed",
                    vec![Json::Object(vec![
                        ("code", code.into()),
                        ("severity", "error".into()),
                        ("message", why.into()),
                    ])],
                )
            }
        };
        rows.push(Json::Object(vec![
            ("file", name.into()),
            ("state", state.into()),
            ("problems", Json::List(problems)),
        ]));
    }
    if json {
        text = line(vec![
            ("ok", Json::Bool(end == End::Done)),
            ("files", Json::List(rows)),
        ]);
    }
    Answer { text, end }
}

fn worse(a: End, b: End) -> End {
    if a as u8 >= b as u8 { a } else { b }
}

fn format_file(path: &Path, name: &str, only_check: bool) -> Formatted {
    let text = match read(path).map(String::from_utf8) {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => return Formatted::Failed(Code::MissingFile, "it is no text in UTF-8".into()),
        Err(error) => return Formatted::Failed(Code::MissingFile, error.to_string()),
    };
    let source = Source::new(name, text.as_str());
    match format(&source) {
        Err(problems) => {
            let shown = problems
                .iter()
                .map(|problem| problem.render(&source) + "\n")
                .collect();
            let rows = problems.iter().map(|problem| problem.to_json(&source));
            Formatted::Refused(rows.collect(), shown)
        }
        Ok(formatted) if formatted == text => Formatted::Same,
        Ok(_) if only_check => Formatted::Changed,
        Ok(formatted) => match replace(path, formatted.as_bytes()) {
            Ok(()) => Formatted::Changed,
            Err(error) => Formatted::Failed(Code::UnwritableFile, error.to_string()),
        },
    }
}

/// The same for a caller that reads JSON
pub fn explanation_fields(own: &Explanation) -> Vec<(&'static str, Json)> {
    vec![
        ("code", own.code.into()),
        ("text", own.text.into()),
        ("wrong", Json::text_or_null(own.wrong)),
        ("right", Json::text_or_null(own.right)),
    ]
}

pub fn explain(code: Option<&str>, json: bool) -> Answer {
    let Some(code) = code else {
        let all: Vec<_> = codes().filter_map(explanation_of).collect();
        let text = if json {
            let row = |own: &Explanation| {
                Json::Object(vec![("code", own.code.into()), ("text", own.text.into())])
            };
            line(vec![("codes", Json::List(all.iter().map(row).collect()))])
        } else {
            all.iter()
                .map(|own| format!("{}: {}\n", own.code, own.text))
                .collect()
        };
        return Answer {
            text,
            end: End::Done,
        };
    };
    // a reader may copy the brackets of the message too
    let word = code
        .trim_start_matches("error")
        .trim_start_matches("warning")
        .trim_matches(['[', ']', ':']);
    let Some(own) = explanation_of(word) else {
        let hint = "`feruscad explain` lists all codes";
        return failure(
            Code::UnknownCode,
            &format!("there is no code {word}"),
            hint,
            json,
        );
    };
    let text = if json {
        line(explanation_fields(&own))
    } else {
        explanation_text(&own)
    };
    Answer {
        text,
        end: End::Done,
    }
}

/// The meaning of a code with a mistake and its cure
pub fn explanation_text(own: &Explanation) -> String {
    let mut text = format!("{}: {}\n", own.code, own.text);
    for (title, lines) in [("wrong", own.wrong), ("right", own.right)] {
        let Some(lines) = lines else { continue };
        let _ = writeln!(text, "\n{title}:");
        for line in lines.lines() {
            let _ = writeln!(text, "    {line}");
        }
    }
    text
}

pub fn listing(path: &Path, body: Option<&str>, json: bool) -> Answer {
    let name = path.display().to_string();
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            let message = format!("{name}: {error}");
            let hint = "name a STEP file, such as motor.step";
            return failure(Code::MissingFile, &message, hint, json);
        }
    };
    // a file comes from elsewhere, so it gets no more than a model does
    let limits = Limits::default();
    let budget = Budget::new().time(limits.time).triangles(limits.triangles);
    let told = budget.run(|| {
        let file = StepFile::read(&bytes)?;
        match body {
            Some(body) => file.listing_of(&name, body),
            None => Ok(file.listing(&name)),
        }
    });
    match told {
        Ok(text) if json => Answer {
            text: line(vec![("ok", Json::Bool(true)), ("listing", text.into())]),
            end: End::Done,
        },
        Ok(text) => Answer {
            text,
            end: End::Done,
        },
        Err(fault) => unread(&fault, &name, json),
    }
}

fn unread(fault: &Fault, name: &str, json: bool) -> Answer {
    let hint = file_hint(fault, "a STEP file is a text that starts with ISO-10303-21");
    let message = format!("{name}: {fault}");
    failure_of(fault.code.as_str(), &message, &hint, json)
}

pub fn calls(word: Option<&str>, json: bool) -> Answer {
    let named = calls_of(word);
    let told = word.map(calls_that_tell).unwrap_or_default();
    if named.is_empty() && told.is_empty() {
        let message = format!(
            "no call has {:?} in its name or its text",
            word.unwrap_or_default()
        );
        let usual = "`feruscad guide recipes.md` lists what parts often need, each with a program to copy, and `feruscad calls` lists all calls";
        let hint = word.and_then(known_elsewhere).unwrap_or(usual);
        return failure(Code::UnknownCall, &message, hint, json);
    }
    let text = if json {
        let rows = |all: Vec<CallInfo>| {
            let rows = all.into_iter().map(|own| {
                Json::Object(vec![
                    ("signature", own.signature.into()),
                    ("doc", own.doc.into()),
                    (
                        "always_named",
                        Json::List(own.always_named.into_iter().map(Json::from).collect()),
                    ),
                    ("in_order", Json::Bool(own.in_order)),
                ])
            });
            Json::List(rows.collect())
        };
        line(vec![("calls", rows(named)), ("mentions", rows(told))])
    } else {
        let lines = |all: &[CallInfo]| -> String {
            all.iter()
                .map(|own| {
                    let names = own.names_text();
                    let names = names.map_or(String::new(), |names| format!("    {names}\n"));
                    format!("{}\n    {}\n{names}", own.signature, own.doc)
                })
                .collect()
        };
        let (named, told) = (lines(&named), lines(&told));
        match (named.is_empty(), told.is_empty()) {
            (_, true) => named,
            (true, false) => told,
            (false, false) => format!("{named}\nThe text of these has the word too:\n{told}"),
        }
    };
    Answer {
        text,
        end: End::Done,
    }
}
