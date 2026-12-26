//! The models of the page about the language and of the repository have no problems, and are formatted

use feruscad::Exceptions;
use feruscad_lang::source::Source;
use feruscad_lang::{check_only, format};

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

/// The models on a page
fn models_of(page: &str) -> Vec<&str> {
    page.split("```fcad\n")
        .skip(1)
        .map(|rest| rest.split("```").next().expect("its end"))
        .collect()
}

#[test]
fn the_page_about_motion_shows_models_that_hold() {
    let models = models_of(include_str!("../../../../docs/motion.md"));
    assert_eq!(models.len(), 2);
    for model in models {
        assert_right("motion.md", model);
        let source = Source::new("motion.md", model);
        let outcome = run_with(&source, &[]);
        assert!(outcome.design.is_some(), "{:#?}", errors(&outcome));
        let done = outcome.design.map(|own| own.verify(&Exceptions::none()));
        assert!(matches!(done, Some(Ok(_))), "{done:#?}");
    }
}

#[test]
fn the_page_shows_a_right_model() {
    let models = models_of(include_str!("../../../../docs/language.md"));
    assert_eq!(models.len(), 5);
    for model in models {
        assert_right("language.md", model);
        let source = Source::new("language.md", model);
        let outcome = run_with(&source, &[]);
        assert!(outcome.design.is_some(), "{:#?}", errors(&outcome));
    }
}

#[test]
fn the_page_about_play_shows_a_model_that_holds() {
    let page = include_str!("../../../../docs/displacement.md");
    let (_, model) = page.split_once("```fcad\n").expect("a model");
    let model = model.split("```").next().expect("its end");
    assert_right("displacement.md", model);
    for (worn, holds) in [("worn=0.1mm", true), ("worn=0.3mm", false)] {
        let source = Source::new("displacement.md", model);
        let outcome = run_with(&source, &[worn]);
        let design = outcome.design.expect("a design");
        let found = design.verify(&feruscad::Exceptions::none());
        assert_eq!(found.is_ok(), holds, "{worn}");
    }
}

#[test]
fn the_models_are_right() {
    for (folder, least) in [("models", 15), ("models/ladder", 47)] {
        let path = format!("{}/../../{folder}", env!("CARGO_MANIFEST_DIR"));
        let mut models = 0;
        for entry in std::fs::read_dir(path).expect("the models") {
            let path = entry.expect("a model").path();
            if path.extension().is_none_or(|end| end != "fcad") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a text");
            assert_right(&path.display().to_string(), &text);
            models += 1;
        }
        assert!(models >= least, "{models} models in {folder}");
    }
}
