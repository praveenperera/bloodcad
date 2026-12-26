//! Sizes from a file, as strict as those on the command line

use std::fmt;
use std::path::{Path, PathBuf};

use feruscad::Name;
use feruscad_lang::diagnostic::{Code, Diagnostic};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use crate::Answer;
use crate::file::read;
use crate::show::failure;

/// More than the sizes of any model need
const MOST_BYTES: usize = 1_000_000;

/// The field with the sizes of every build
const SIZES: &str = "sizes";

/// The field with a name and sizes for each of several builds
const VARIANTS: &str = "variants";

/// Folders that an export makes for itself, and names that Windows keeps for devices
const TAKEN: [&str; 7] = ["parts", "assembled", "pictures", "con", "prn", "aux", "nul"];

/// A file with sizes, whose names and values the model has not seen yet
#[derive(PartialEq)]
pub struct Values {
    pub path: PathBuf,
    /// Those of every build
    pub sizes: Sizes,
    /// Those that only one variant has, by its name. There is none if the file is about one build
    pub variants: Vec<(Name, Sizes)>,
}

/// Each name once, with the text that somebody would write on the command line
pub type Sizes = Vec<(String, String)>;

impl Values {
    pub fn read(path: &Path, json: bool) -> Result<Self, Answer> {
        let name = path.display();
        let refuse = |code: Code, message: String| {
            let hint = r#"write {"sizes": {"width": "80mm", "count": 3}} with names and values as in width=80mm, and {"variants": {"small": {"width": "40mm"}}} for several builds"#;
            failure(code, &message, hint, json)
        };
        let bytes = read(path).map_err(|error| {
            refuse(Code::MissingFile, format!("{name} cannot be read: {error}"))
        })?;
        let Parsed { sizes, variants } = parse(&bytes)
            .map_err(|why| refuse(Code::BadValues, format!("{name} holds no sizes: {why}")))?;
        Ok(Self {
            path: path.into(),
            sizes,
            variants,
        })
    }

    /// The sizes of a run. The command line wins over a variant, and that over what the file has for all
    pub fn under(&self, variant: Option<&Sizes>, given: &[(String, String)]) -> Sizes {
        let mut out = given.to_vec();
        for sizes in variant.into_iter().chain([&self.sizes]) {
            let is_there = |own: &str| out.iter().any(|(name, _)| name == own);
            let more: Sizes = sizes
                .iter()
                .filter(|(name, _)| !is_there(name))
                .cloned()
                .collect();
            out.extend(more);
        }
        out
    }

    /// What is wrong with a size of this file, so that nobody looks for it on the command line
    pub fn blamed(&self, variant: Option<&Name>, mut problem: Diagnostic) -> Diagnostic {
        let file = self.path.display();
        let place = match variant {
            Some(name) => format!("variant {name} of {file}"),
            None => file.to_string(),
        };
        problem.argument = problem.argument.map(|own| format!("{own} in {place}"));
        problem.hint = problem.hint.map(|own| in_json(&own).unwrap_or(own));
        problem
    }
}

/// A hint that says what to write on the command line, for somebody who writes JSON
fn in_json(hint: &str) -> Option<String> {
    let (before, written) = hint.split_once("rite ")?;
    let (name, value) = written.split_once('=')?;
    let is_one = !written.contains(char::is_whitespace);
    is_one.then(|| format!("{before}rite {name:?}: {value:?}"))
}

/// What a file holds
#[derive(Debug, Default, PartialEq, Eq)]
struct Parsed {
    sizes: Sizes,
    variants: Vec<(Name, Sizes)>,
}

fn parse(bytes: &[u8]) -> Result<Parsed, String> {
    if bytes.len() > MOST_BYTES {
        return Err(format!("it has more than {MOST_BYTES} bytes"));
    }
    let text = str::from_utf8(bytes).map_err(|_| "it is no text in UTF-8")?;
    let all = fields(text, "the file")?;
    if all.is_empty() {
        return Err(format!("it has neither {SIZES:?} nor {VARIANTS:?}"));
    }
    let mut out = Parsed::default();
    for (name, value) in all {
        match name.as_str() {
            SIZES => out.sizes = sizes(value.get(), &format!("{SIZES:?}"))?,
            VARIANTS => out.variants = variants(value.get())?,
            _ => {
                return Err(format!(
                    "it has {name:?}, and only {SIZES:?} and {VARIANTS:?} are known"
                ));
            }
        }
    }
    Ok(out)
}

fn variants(text: &str) -> Result<Vec<(Name, Sizes)>, String> {
    let all = fields(text, &format!("{VARIANTS:?}"))?;
    if all.is_empty() {
        return Err(format!("{VARIANTS:?} is empty"));
    }
    let named = |(name, value): (String, Box<RawValue>)| {
        let folder = Name::new(&name).ok().filter(|_| !TAKEN.contains(&&*name));
        let folder = folder.ok_or_else(|| {
            format!(
                "the variant {name:?} names a folder, so it has up to 60 lowercase letters, digits and single dashes, starts with a letter, and is none of {}",
                TAKEN.join(", ")
            )
        })?;
        let sizes = sizes(value.get(), &format!("the variant {name:?}"))?;
        Ok((folder, sizes))
    };
    all.into_iter().map(named).collect()
}

fn sizes(text: &str, what: &str) -> Result<Sizes, String> {
    let named = |(name, value): (String, Box<RawValue>)| {
        let text = written(value.get())
            .ok_or_else(|| format!("{name:?} in {what} is no text, number, true or false"))?;
        Ok((name, text))
    };
    let all = fields(text, what)?;
    all.into_iter().map(named).collect()
}

/// A value as somebody would write it on the command line. A number keeps its digits, so 3.0 is no whole number here either
fn written(value: &str) -> Option<String> {
    match value.as_bytes().first()? {
        b'"' => serde_json::from_str(value).ok(),
        b'-' | b'0'..=b'9' | b't' | b'f' => Some(value.into()),
        _ => None,
    }
}

/// The fields of an object, each of them there once
fn fields(text: &str, what: &str) -> Result<Vec<(String, Box<RawValue>)>, String> {
    if !text.trim_start().starts_with('{') {
        return Err(format!("{what} is no object in braces"));
    }
    let Fields(all) = serde_json::from_str(text).map_err(|error| error.to_string())?;
    for (at, (name, _)) in all.iter().enumerate() {
        if all[..at].iter().any(|(other, _)| other == name) {
            return Err(format!("{what} has {name:?} twice"));
        }
    }
    Ok(all)
}

/// The fields of an object in their order, also those that are there twice
struct Fields(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        input.deserialize_map(AnyFields)
    }
}

struct AnyFields;

impl<'de> Visitor<'de> for AnyFields {
    type Value = Fields;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object in braces")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut all: A) -> Result<Fields, A::Error> {
        let mut out = Vec::new();
        while let Some(field) = all.next_entry()? {
            out.push(field);
        }
        Ok(Fields(out))
    }
}

#[cfg(test)]
mod tests {
    use super::{Name, Parsed, parse};

    #[test]
    fn the_files_of_the_page_are_read() {
        let page = include_str!(concat!(env!("FERUSCAD_RUST_DIR"), "/docs/command.md"));
        let examples = page.split("```json\n").skip(1);
        let examples = examples.map(|own| own.split("```").next().unwrap_or_default());
        let all: Vec<Parsed> = examples
            .map(|own| parse(own.as_bytes()).unwrap_or_else(|why| panic!("{why}: {own}")))
            .collect();
        let variants: Vec<&str> = all
            .iter()
            .flat_map(|own| &own.variants)
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(variants, ["small", "large"]);
        assert!(all.iter().any(|own| !own.sizes.is_empty()));
    }

    #[test]
    fn values_are_what_somebody_would_write_on_the_command_line() {
        let text = r#" {"sizes": {"a": "80mm", "b": 3, "c": 3.0, "d": -1e-2, "e": true, "f": "A \"B\" \u00e9", "g": ""}} "#;
        let wanted = [
            ("a", "80mm"),
            ("b", "3"),
            ("c", "3.0"),
            ("d", "-1e-2"),
            ("e", "true"),
            ("f", "A \"B\" é"),
            ("g", ""),
        ];
        let wanted = wanted.map(|(name, value)| (name.to_string(), value.to_string()));
        let wanted = Parsed {
            sizes: wanted.into(),
            variants: Vec::new(),
        };
        assert_eq!(parse(text.as_bytes()), Ok(wanted));
        assert_eq!(parse(br#"{"sizes": {}}"#), Ok(Parsed::default()));
    }

    #[test]
    fn a_file_that_is_not_understood_whole_is_refused() {
        let deep = format!("{}1{}", "[".repeat(100_000), "]".repeat(100_000));
        let deep = format!(r#"{{"sizes": {{"a": {deep}}}}}"#);
        let long = format!(r#"{{"sizes": {{"a": "{}"}}}}"#, "m".repeat(1_000_000));
        for (text, why) in [
            ("", "no object"),
            ("[]", "the file is no object in braces"),
            ("{", "EOF"),
            ("{}", "it has neither \"sizes\" nor \"variants\""),
            (r#"{"sizes": 3}"#, "\"sizes\" is no object"),
            (
                r#"{"size": {}}"#,
                "it has \"size\", and only \"sizes\" and \"variants\"",
            ),
            (r#"{"sizes": {}, "more": 1}"#, "it has \"more\""),
            (r#"{"sizes": {}, "sizes": {}}"#, "has \"sizes\" twice"),
            (
                r#"{"sizes": {"a": 1, "a": 1}}"#,
                "\"sizes\" has \"a\" twice",
            ),
            // the same name in other letters of JSON
            (r#"{"sizes": {"a": 1, "\u0061": 2}}"#, "has \"a\" twice"),
            (r#"{"sizes": {"a": null}}"#, "\"a\" in \"sizes\" is no text"),
            (r#"{"sizes": {"a": [1]}}"#, "is no text"),
            (r#"{"sizes": {"a": {"b": 1}}}"#, "is no text"),
            (r#"{"sizes": {"a": 01}}"#, "at line 1"),
            (r#"{"variants": {}}"#, "\"variants\" is empty"),
            (r#"{"variants": []}"#, "\"variants\" is no object"),
            (
                r#"{"variants": {"a": {}, "a": {}}}"#,
                "\"variants\" has \"a\" twice",
            ),
            (
                r#"{"variants": {"a": {"b": null}}}"#,
                "\"b\" in the variant \"a\" is no text",
            ),
            (
                r#"{"variants": {"a": {"b": 1, "b": 1}}}"#,
                "the variant \"a\" has \"b\" twice",
            ),
            (r#"{"sizes": {"a": 1,}}"#, "at line 1"),
            (r#"{"sizes": {"a": 1}} {}"#, "trailing"),
            (&deep, "is no text, number"),
            (&long, "more than 1000000 bytes"),
        ] {
            let told = parse(text.as_bytes()).expect_err(why);
            assert!(told.contains(why), "{told:?} without {why:?}");
        }
        assert!(parse(&[0xff]).is_err());
    }

    #[test]
    fn a_variant_has_the_name_of_a_folder() {
        let read = |name: &str| parse(format!(r#"{{"variants": {{"{name}": {{}}}}}}"#).as_bytes());
        for name in ["small", "m3-long", "a", "part"] {
            let wanted = Parsed {
                sizes: Vec::new(),
                variants: vec![(Name::new(name).expect("a name"), Vec::new())],
            };
            assert_eq!(read(name), Ok(wanted));
        }
        let long = "a".repeat(61);
        let bad = [
            "", "../up", "Small", "3mm", "a b", "a--b", "-a", "a-", "a_b", "é", "parts", "nul",
            &long,
        ];
        for name in bad {
            let told = read(name).expect_err(name);
            assert!(told.contains("names a folder"), "{told}");
        }
    }
}
