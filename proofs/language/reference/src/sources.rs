//! Finds programs in the repository: models, examples of the documentation, and the texts in tests

use std::path::Path;

use crate::answer::Case;

/// A program with the place that it comes from
#[derive(Clone, Debug)]
pub struct Found {
    /// The file, and the number of the text in it
    pub name: String,
    /// The program
    pub case: Case,
}

/// Steps in a function that can fail, around which a design is made that always works
pub fn around(items: &str, steps: &str) -> String {
    format!(
        "//! An example

/// Along x
input width: Length = 20mm in 1mm..=90mm

{items}

fn example() -> Result<()> {{
{steps}
}}

fn build() -> Result<Design> {{
    example()?
    design(parts: [part(\"block\", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?])
}}
"
    )
}

/// All programs of a file, or of the files in a folder
pub fn all_in(path: &Path) -> std::io::Result<Vec<Found>> {
    let mut all = Vec::new();
    if path.is_dir() {
        let mut inside: Vec<_> = std::fs::read_dir(path)?
            .map(|own| own.map(|own| own.path()))
            .collect::<Result<_, _>>()?;
        inside.sort();
        for own in inside {
            all.extend(all_in(&own)?);
        }
        return Ok(all);
    }
    let end = path.extension().and_then(|own| own.to_str());
    if !matches!(end, Some("fcad" | "md" | "rs")) {
        return Ok(all);
    }
    let text = std::fs::read_to_string(path)?;
    let mut add = |name: String, text: String| {
        all.push(Found {
            name,
            case: Case {
                text,
                ..Case::default()
            },
        });
    };
    let name = path.display();
    match end {
        Some("fcad") => add(name.to_string(), text),
        Some("md") => {
            for (at, own) in text.split("```fcad\n").skip(1).enumerate() {
                let own = own.split("```").next().unwrap_or_default();
                add(format!("{name} example {at}"), own.into());
            }
        }
        _ => {
            for (at, own) in rust_texts(&text).into_iter().enumerate() {
                if own.contains("fn build") {
                    add(
                        format!("{name} text {at}"),
                        own.replace("{{", "{").replace("}}", "}"),
                    );
                } else if own.contains(['(', '=', '.']) && own.len() < 5000 {
                    add(format!("{name} steps {at}"), around("", &own));
                    let has_items = ["fn ", "struct ", "enum ", "let ", "input ", "require "];
                    if has_items.iter().any(|word| own.contains(word)) {
                        add(format!("{name} items {at}"), around(&own, "dbg(1)"));
                    }
                }
            }
        }
    }
    Ok(all)
}

/// The texts in quotes of a file in Rust
fn rust_texts(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        if rest.starts_with("//") {
            rest = rest.split_once('\n').map_or("", |own| own.1);
            continue;
        }
        if let Some(own) = rest.strip_prefix("r#\"") {
            let (inside, after) = own.split_once("\"#").unwrap_or((own, ""));
            all.push(inside.to_string());
            rest = after;
            continue;
        }
        if rest.starts_with("'\"'") || rest.starts_with("'\\") {
            rest = rest.get(3..).unwrap_or_default();
            continue;
        }
        if letter != '"' {
            rest = &rest[letter.len_utf8()..];
            continue;
        }
        let mut own = String::new();
        let mut letters = rest[1..].char_indices();
        let mut end = rest.len();
        while let Some((at, letter)) = letters.next() {
            match letter {
                '"' => {
                    end = at + 2;
                    break;
                }
                '\\' => match letters.next() {
                    Some((_, 'n')) => own.push('\n'),
                    Some((_, 't')) => own.push('\t'),
                    Some((_, '\n')) => {
                        // the line goes on behind the spaces of the next one
                        let ahead = letters.clone();
                        let spaces = ahead.take_while(|own| own.1.is_whitespace()).count();
                        for _ in 0..spaces {
                            letters.next();
                        }
                    }
                    Some((_, other)) => own.push(other),
                    None => {}
                },
                other => own.push(other),
            }
        }
        all.push(own);
        rest = &rest[end..];
    }
    all
}
