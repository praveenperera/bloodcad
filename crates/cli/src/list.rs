//! What a caller may change in a model, without building it

use std::fmt::Write as _;

use feruscad_lang::json::Json;
use feruscad_lang::{Checked, InputInfo, check_only};

use crate::args::ListArgs;
use crate::model::read_model;
use crate::show::{counted, input_json, line, rules_json};
use crate::{Answer, End};

/// Every size of a model with its default, what it takes, and what it is for, and the rules between them
pub fn list(args: &ListArgs) -> Answer {
    let source = match read_model(&args.file, args.json) {
        Ok(source) => source,
        Err(answer) => return answer,
    };
    let checked = check_only(&source);
    let is_refused = checked.is_refused();
    let text = if args.json {
        let problems = checked.problems.iter().map(|own| own.to_json(&source));
        line(vec![
            ("ok", Json::Bool(!is_refused)),
            ("file", source.name().into()),
            ("about", checked.about.as_str().into()),
            (
                "inputs",
                Json::List(checked.inputs.iter().map(input_json).collect()),
            ),
            ("rules", rules_json(&source, &checked.rules)),
            ("problems", Json::List(problems.collect())),
        ])
    } else {
        let mut out = String::new();
        for problem in &checked.problems {
            let _ = writeln!(out, "{}", problem.render(&source));
        }
        if is_refused {
            let errors = checked.problems.iter().filter(|own| own.is_error()).count();
            let _ = writeln!(
                out,
                "refused: {errors} {}",
                counted(errors, "error", "errors")
            );
        } else {
            out.push_str(&inputs_text(&checked));
        }
        out
    };
    let end = if is_refused { End::Refused } else { End::Done };
    Answer { text, end }
}

fn inputs_text(checked: &Checked) -> String {
    let Checked {
        about,
        inputs,
        rules,
        ..
    } = checked;
    let mut out = String::new();
    if !about.is_empty() {
        let _ = writeln!(out, "{about}");
    }
    if inputs.is_empty() {
        out.push_str("  it has no inputs, so there is nothing to change from outside\n");
    }
    for input in inputs {
        // as somebody would write it behind `check`
        let default = shell_word(&input.default);
        let _ = writeln!(
            out,
            "  {}={default}  {}, {}. {}",
            input.name,
            input.ty,
            takes(input),
            // one line for each input, however its text is broken
            input.doc.split_whitespace().collect::<Vec<_>>().join(" ")
        );
    }
    for rule in rules {
        let _ = writeln!(out, "  {rule}");
    }
    out
}

/// What an input takes, in words
fn takes(input: &InputInfo) -> String {
    const LETTERS: &str = " characters";
    match (&input.range, input.choices.as_slice(), &*input.edges) {
        // the unit of a count once is enough
        (Some((low, high)), ..) => {
            format!("{} to {high}", low.strip_suffix(LETTERS).unwrap_or(low))
        }
        (None, [], []) => "a file, whose default lies beside the model".into(),
        (None, [], values) | (None, values, _) => one_of(values),
    }
}

fn one_of(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

/// A value as one word of a shell command
pub fn shell_word(text: &str) -> String {
    // these mean nothing to a shell
    let is_plain =
        |c: char| c.is_alphanumeric() || matches!(c, '+' | ',' | '-' | '.' | '/' | ':' | '@' | '_');
    if !text.is_empty() && text.chars().all(is_plain) {
        text.into()
    } else {
        // a single quote ends the quoted part, so it goes between two such parts
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::shell_word;

    #[test]
    fn a_value_can_be_copied_into_a_shell() {
        for (text, word) in [
            ("Ada", "Ada"),
            ("80mm", "80mm"),
            ("1.24g/cm3", "1.24g/cm3"),
            ("Øé-1.5/2", "Øé-1.5/2"),
            ("", "''"),
            ("A \"B\"", "'A \"B\"'"),
            ("O'Reilly", r"'O'\''Reilly'"),
            ("a;b", "'a;b'"),
            ("~", "'~'"),
            ("$HOME", "'$HOME'"),
        ] {
            assert_eq!(shell_word(text), word);
        }
    }
}
