//! Commands that build nothing: the formatter, the explanations and the list of calls

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use bloodcad_lang::diagnostic::Code;
use bloodcad_lang::json::Json;
use bloodcad_lang::source::Source;
use bloodcad_lang::{calls as calls_of, codes, explain as explanation_of, format, known_elsewhere};

use crate::file::{read, replace};
use crate::show::{failure, line};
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
        Ok(formatted) => match replace(path, &formatted) {
            Ok(()) => Formatted::Changed,
            Err(error) => Formatted::Failed(Code::UnwritableFile, error.to_string()),
        },
    }
}

pub fn explain(code: Option<&str>, json: bool) -> Answer {
    let Some(code) = code else {
        let all: Vec<_> = codes().filter_map(explanation_of).collect();
        let text = if json {
            let row = |own: &bloodcad_lang::Explanation| {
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
        let hint = "`bloodcad explain` lists all codes";
        return failure(
            Code::UnknownCode,
            &format!("there is no code {word}"),
            hint,
            json,
        );
    };
    let text = if json {
        line(vec![
            ("code", own.code.into()),
            ("text", own.text.into()),
            ("wrong", Json::text_or_null(own.wrong)),
            ("right", Json::text_or_null(own.right)),
        ])
    } else {
        let mut text = format!("{}: {}\n", own.code, own.text);
        for (title, lines) in [("wrong", own.wrong), ("right", own.right)] {
            let Some(lines) = lines else { continue };
            let _ = writeln!(text, "\n{title}:");
            for line in lines.lines() {
                let _ = writeln!(text, "    {line}");
            }
        }
        text
    };
    Answer {
        text,
        end: End::Done,
    }
}

pub fn calls(word: Option<&str>, json: bool) -> Answer {
    let found = calls_of(word);
    if found.is_empty() {
        let message = format!("no call has {:?} in it", word.unwrap_or_default());
        return failure(
            Code::UnknownCall,
            &message,
            word.and_then(known_elsewhere)
                .unwrap_or("`bloodcad calls` lists all"),
            json,
        );
    }
    let text = if json {
        let rows = found.into_iter().map(|own| {
            Json::Object(vec![
                ("signature", own.signature.into()),
                ("doc", own.doc.into()),
            ])
        });
        line(vec![("calls", Json::List(rows.collect()))])
    } else {
        found
            .iter()
            .map(|own| format!("{}\n    {}\n", own.signature, own.doc))
            .collect()
    };
    Answer {
        text,
        end: End::Done,
    }
}
