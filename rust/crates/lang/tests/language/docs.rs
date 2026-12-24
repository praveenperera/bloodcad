//! The models of the page about the language and of the repository have no problems, and are formatted

use bloodcad_lang::source::Source;
use bloodcad_lang::{check_only, format};

use crate::model::{errors, run_with};

fn assert_right(name: &str, text: &str) {
    let source = Source::new(name, text);
    let checked = check_only(&source);
    let told: Vec<String> = checked
        .problems
        .iter()
        .map(|own| own.render(&source))
        .collect();
    assert!(told.is_empty(), "{}", told.join("\n"));
    assert!(!checked.inputs.is_empty(), "{name} has inputs");
    assert_eq!(format(&source).as_deref(), Ok(text), "{name}");
}

#[test]
fn the_page_shows_a_right_model() {
    let page = include_str!("../../../../docs/language.md");
    let models: Vec<&str> = page
        .split("```bcad\n")
        .skip(1)
        .map(|rest| rest.split("```").next().expect("its end"))
        .collect();
    assert_eq!(models.len(), 5);
    for model in models {
        assert_right("language.md", model);
        let source = Source::new("language.md", model);
        let outcome = run_with(&source, &[]);
        assert!(outcome.design.is_some(), "{:#?}", errors(&outcome));
    }
}

#[test]
fn the_models_are_right() {
    for (name, text) in [
        ("starter", include_str!("../../../../models/starter.bcad")),
        (
            "nameplate",
            include_str!("../../../../models/nameplate.bcad"),
        ),
        ("channel", include_str!("../../../../models/channel.bcad")),
        ("bassinet", include_str!("../../../../models/bassinet.bcad")),
        ("funnel", include_str!("../../../../models/funnel.bcad")),
        ("screw", include_str!("../../../../models/screw.bcad")),
    ] {
        assert_right(name, text);
    }

    let ladder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/ladder");
    let mut parts = 0;
    for entry in std::fs::read_dir(ladder).expect("the parts of the ladder") {
        let path = entry.expect("a part").path();
        if path.extension().is_none_or(|end| end != "bcad") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a text");
        assert_right(&path.display().to_string(), &text);
        parts += 1;
    }
    assert!(parts >= 39, "{parts} parts");
}
