//! Whose work the program has in it, which their licences want to go along with every copy

use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;

use crate::show::line;
use crate::{Answer, End};

/// NOTICES.md at the root of the repository, if it was there when the program was built
const NOTICES: Option<&str> = include!(concat!(env!("OUT_DIR"), "/notices.rs"));

pub fn notices(json: bool) -> Answer {
    told(NOTICES, json)
}

fn told(notices: Option<&str>, json: bool) -> Answer {
    let (text, end) = match notices {
        Some(text) => (format!("{}\n\n{LIBRARIES}\n", text.trim_end()), End::Done),
        // no list is no word that there is nothing to list
        None => (
            format!("error[{}]: {MISSING}\n  hint: {HINT}\n", CODE.text()),
            End::Failed,
        ),
    };
    if !json {
        return Answer { text, end };
    }
    let problem = Json::Object(vec![
        ("code", CODE.text().into()),
        ("severity", "error".into()),
        ("message", MISSING.into()),
        ("hint", HINT.into()),
    ]);
    let problems = if notices.is_some() {
        vec![]
    } else {
        vec![problem]
    };
    let text = line(vec![
        ("ok", Json::Bool(notices.is_some())),
        ("notices", Json::text_or_null(notices)),
        ("libraries", LIBRARIES.into()),
        ("problems", Json::List(problems)),
    ]);
    Answer { text, end }
}

/// The file is about data and texts, and a release brings the licences of its libraries as files
const LIBRARIES: &str = "The program also has libraries of others in it. In a release, the texts of their licences lie beside the program in its archive, in LICENSES.txt and RUST-LIBRARY.html.";
const CODE: Code = Code::MissingFile;
const MISSING: &str =
    "this program was built without its notices, so it cannot say whose work is in it";
const HINT: &str = "build it from a folder that has NOTICES.md";

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{NOTICES, told};
    use crate::End;

    #[test]
    fn the_notices_are_those_of_the_file_and_are_told_whole() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../NOTICES.md");
        assert_eq!(fs::read_to_string(file).ok().as_deref(), NOTICES);

        let answer = told(Some("# Notices\n\nCopyright © \"them\"\n\n"), false);
        assert_eq!(
            (answer.text.as_str(), answer.end),
            (
                "# Notices\n\nCopyright © \"them\"\n\nThe program also has libraries of others in it. In a release, the texts of their licences lie beside the program in its archive, in LICENSES.txt and RUST-LIBRARY.html.\n",
                End::Done
            )
        );
        let answer = told(Some("Copyright © \"them\"\n"), true);
        let read: serde_json::Value = serde_json::from_str(&answer.text).unwrap();
        assert_eq!(read["ok"], true);
        assert_eq!(read["notices"], "Copyright © \"them\"\n");
        assert!(
            read["libraries"]
                .as_str()
                .unwrap()
                .contains("beside the program")
        );
    }

    #[test]
    fn a_program_without_notices_does_not_say_that_there_are_none() {
        let answer = told(None, false);
        assert_eq!(answer.end, End::Failed);
        assert_eq!(
            answer.text,
            "error[missing_file]: this program was built without its notices, so it cannot say whose work is in it\n  hint: build it from a folder that has NOTICES.md\n"
        );
        let answer = told(None, true);
        assert_eq!(answer.end, End::Failed);
        let read: serde_json::Value = serde_json::from_str(&answer.text).unwrap();
        assert_eq!(read["ok"], false);
        assert!(read["notices"].is_null());
        assert_eq!(read["problems"][0]["code"], "missing_file");
    }
}
