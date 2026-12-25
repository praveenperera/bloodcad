//! Puts one mistake into a program

use crate::generate::Chance;
use crate::lexer::{Span, Token, Word, words};
use crate::units::KINDS;

/// The kinds of mistakes
pub const KINDS_OF: [&str; 11] = [
    "type", "unit", "no unit", "name", "range", "case", "failure", "argument", "sign", "line",
    "no name",
];

/// The program with one mistake of a kind. Nothing if it has no place for one
pub fn plant(text: &str, kind: &str, chance: &mut Chance) -> Option<String> {
    let tokens = words(text).ok()?;
    let is_name = |own: &Token| matches!(&own.word, Word::Name(_));
    let named = |own: &Token, name: &str| matches!(&own.word, Word::Name(own) if own == name);
    let is_sign = |own: &Token, sign: &str| matches!(&own.word, Word::Sign(own) if *own == sign);
    let replaced = |at: Span, new: &str| {
        let (before, after) = (&text[..at.start], &text[at.end..]);
        format!("{before}{new}{after}")
    };
    let mut one = |fits: &dyn Fn(usize, &Token) -> bool| {
        let all: Vec<usize> = tokens
            .iter()
            .enumerate()
            .filter(|(at, own)| fits(*at, own))
            .map(|own| own.0)
            .collect();
        (!all.is_empty()).then(|| *chance.one(&all))
    };
    Some(match kind {
        "type" => {
            let at = one(&|_, own| {
                matches!(own.word, Word::Whole(_) | Word::Number(_) | Word::Text(_))
                    || matches!(&own.word, Word::Name(own)
                        if KINDS.iter().any(|kind| kind.0 == own)
                            || ["Int", "Number", "Bool", "Text"].contains(&own.as_str()))
            })?;
            let new = match &tokens[at].word {
                Word::Name(_) => *chance.one(&["Int", "Bool", "Area", "Text", "Point2"]),
                Word::Text(_) => "7",
                _ => *chance.one(&["\"a\"", "true", "None", "[1]", "2.5", "(1mm, 2mm)"]),
            };
            replaced(tokens[at].at, new)
        }
        "unit" => {
            let at = one(&|_, own| matches!(own.word, Word::Size(..)))?;
            let new = *chance.one(&["5deg", "3mm2", "2s", "0.4kg", "3mm", "1xy", "2 mm"]);
            replaced(tokens[at].at, new)
        }
        "no unit" => {
            let at = one(&|_, own| matches!(own.word, Word::Size(..)))?;
            replaced(tokens[at].at, chance.one(&["5", "0", "0.5"]))
        }
        "name" => {
            let at = one(&|_, own| is_name(own))?;
            let all: Vec<&str> = tokens
                .iter()
                .filter(|own| is_name(own))
                .map(|own| &text[own.at.start..own.at.end])
                .collect();
            let new = if chance.percent(30) {
                "nobody"
            } else {
                chance.one(&all)
            };
            replaced(tokens[at].at, new)
        }
        "no name" => {
            let at = one(&|_, own| is_name(own))?;
            replaced(tokens[at].at, "_")
        }
        "range" => {
            let at = one(&|_, own| is_sign(own, "..") || is_sign(own, "..="))?;
            let near = if chance.percent(50) {
                at + 1
            } else {
                at.checked_sub(1)?
            };
            let new = *chance.one(&["9999", "(-3)", "0.5", "500mm", "9007199254740993"]);
            match tokens[near].word {
                Word::Whole(_) | Word::Size(..) | Word::Number(_) => replaced(tokens[near].at, new),
                _ => replaced(tokens[at].at, chance.one(&["..", "..=", ",", "..."])),
            }
        }
        "case" => {
            let at = one(&|at, own| is_sign(own, "=>") && at > 0)?;
            // an arm ends at the comma or the bracket that is no longer inside of it
            let mut open = 0;
            let end = tokens[at + 1..].iter().find(|own| {
                let Word::Sign(sign) = own.word else {
                    return false;
                };
                let ends = open == 0 && [",", "}"].contains(&sign);
                match sign {
                    "(" | "[" | "{" => open += 1,
                    ")" | "]" | "}" => open -= 1,
                    _ => {}
                }
                ends
            })?;
            let mut start = at;
            let mut open = 0;
            while start > 0 {
                let own = &tokens[start - 1].word;
                if open == 0 && matches!(own, Word::Sign("," | "{")) {
                    break;
                }
                match own {
                    Word::Sign(")") => open += 1,
                    Word::Sign("(") => open -= 1,
                    _ => {}
                }
                start -= 1;
            }
            let end = if is_sign(end, ",") {
                end.at.end
            } else {
                end.at.start
            };
            let at = Span {
                start: tokens[start].at.start,
                end,
            };
            let double = chance.percent(25);
            let arm = &text[at.start..at.end];
            if double && arm.ends_with(',') {
                replaced(at, &format!("{arm} {arm}"))
            } else {
                replaced(at, "")
            }
        }
        "failure" => {
            let at = one(&|_, own| is_sign(own, "?") || named(own, "Ok") || named(own, "Err"))?;
            match &tokens[at].word {
                Word::Sign(_) => {
                    let new = if chance.percent(80) { "" } else { "??" };
                    replaced(tokens[at].at, new)
                }
                _ => replaced(tokens[at].at, chance.one(&["Ok", "Err", "Some"])),
            }
        }
        "argument" => {
            // a name before a colon, or a comma
            let at = one(&|at, own| {
                (is_name(own) && tokens.get(at + 1).is_some_and(|own| is_sign(own, ":")))
                    || is_sign(own, ",")
            })?;
            if is_sign(&tokens[at], ",") {
                replaced(tokens[at].at, chance.one(&[", 5,", ", 5mm,", ",,", ""]))
            } else {
                let both = tokens[at].at.to(tokens[at + 1].at);
                replaced(both, chance.one(&["", "other:", "p1:", "width:"]))
            }
        }
        "sign" => {
            let at = one(&|_, own| matches!(own.word, Word::Sign(_)))?;
            let new = [
                "", "+", "-", "*", "/", "%", "==", "<", "&&", "(", ")", "{", "}", "?", ".", "!",
            ];
            replaced(tokens[at].at, chance.one(&new))
        }
        _ => {
            let lines: Vec<&str> = text.lines().collect();
            let at = chance.below(lines.len());
            let mut left = lines.clone();
            if chance.percent(70) {
                left.remove(at);
            } else {
                left.swap(at, (at + 1).min(lines.len() - 1));
            }
            left.join("\n") + "\n"
        }
    })
}

/// The same program with its inputs, types, functions and values in another order, which must not matter
pub fn shuffled(text: &str, chance: &mut Chance) -> String {
    let starts = ["input ", "struct ", "enum ", "fn ", "let "];
    let mut head = String::new();
    let mut items: Vec<String> = Vec::new();
    // the text in front of an item belongs to it
    let mut documented = false;
    for line in text.split_inclusive('\n') {
        let is_doc = line.starts_with("///");
        if (is_doc || starts.iter().any(|own| line.starts_with(own))) && !documented {
            items.push(String::new());
        }
        documented = is_doc;
        items.last_mut().unwrap_or(&mut head).push_str(line);
    }
    for at in (1..items.len()).rev() {
        items.swap(at, chance.below(at + 1));
    }
    head + &items.concat()
}
