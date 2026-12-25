//! What the guide answers, and what it says when it has no answer

#[path = "shared/folder.rs"]
mod folder;

use std::sync::atomic::{AtomicUsize, Ordering};

use folder::{Folder, assert_has};
use serde_json::Value;

/// The most bytes of one command, so that nobody reads a whole page by accident
const MOST: usize = 12_300;

fn asked(words: &[&str]) -> (i32, String) {
    // tests run side by side, and each removes its folder
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let own = COUNT.fetch_add(1, Ordering::Relaxed);
    let folder = Folder::new(&format!("guide-{own}"), &[]);
    let words: Vec<&str> = [&["guide"], words].concat();
    folder.told(&words)
}

fn asked_json(words: &[&str]) -> (i32, Value) {
    let (exit, text) = asked(&[words, &["--json"]].concat());
    (exit, serde_json::from_str(&text).expect("one JSON object"))
}

#[test]
fn a_call_comes_with_its_signature_and_the_sections_that_use_it() {
    for name in ["extrude", "extrude(5mm)", "drawing.extrude"] {
        let (exit, answer) = asked_json(&[name]);
        assert_eq!(exit, 0, "{answer}");
        let topic = &answer["topics"][0];
        let signature = topic["calls"][0]["signature"].as_str().expect("a call");
        assert!(signature.starts_with("extrude("), "{signature}");
        // which pages use it changes with the pages, and that they do does not
        let section = topic["sections"][0]["name"].as_str().expect("a section");
        let (_, text) = asked(&[section]);
        assert_has(&text, &[section, "extrude("]);
    }
    // a type has its calls, of which only some have room
    let (exit, text) = asked(&["Solid"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[" more, see feruscad calls Solid\n", "SweepWall.Solid\n"],
    );
    let (_, text) = asked(&["Countersink"]);
    assert_has(&text, &[".Countersink("]);
    assert!(!text.contains(" more, see"), "{text}");
}

#[test]
fn an_error_leads_to_its_meaning_by_its_code_or_its_whole_text() {
    for words in [
        "open_path",
        "error[open_path]: the path does not end where it starts",
    ] {
        let (exit, text) = asked(&[words]);
        assert_eq!(exit, 0, "{text}");
        assert!(text.starts_with("open_path: "), "{text}");
    }
    let (exit, answer) = asked_json(&["unknown_size"]);
    assert_eq!(exit, 0);
    assert_eq!(answer["ok"], true);
    assert_eq!(answer["topics"][0]["found"], true);
    assert_eq!(answer["topics"][0]["codes"][0]["code"], "unknown_size");
}

#[test]
fn a_section_comes_whole_by_any_spelling_of_its_name() {
    let (exit, whole) = asked(&["faces.md#names"]);
    assert_eq!(exit, 0);
    assert!(whole.starts_with("(faces.md#names)\n## Names\n"), "{whole}");
    assert!(!whole.contains("## Descriptions"), "{whole}");
    for name in ["docs/faces.md#names", "../rust/docs/faces.md#names"] {
        assert_eq!(asked(&[name]), (0, whole.clone()));
    }
    // a page has all of its sections, or their names when it is long
    let (_, page) = asked(&["faces.md"]);
    assert_has(&page, &["(faces.md)\n# Faces and edges\n", "\n## Names\n"]);
    let (exit, page) = asked(&["language.md"]);
    assert_eq!(exit, 0);
    assert_has(
        &page,
        &[
            "Everything is checked before anything runs",
            "  language.md#limits   Limits\n",
        ],
    );
    assert!(page.len() < MOST, "{}", page.len());
    let (_, page) = asked_json(&["language.md"]);
    let sections = page["topics"][0]["sections"].as_array().expect("a list");
    assert!(sections[0]["text"].is_string() && sections.len() > 10);
    assert!(sections[1..].iter().all(|own| own["text"].is_null()));
}

#[test]
fn loose_words_are_one_topic_and_find_the_section_about_it() {
    for (words, wanted) in [
        (&["round", "edges"][..], "language.md#rounds-and-chamfers"),
        (
            &["how", "do", "I", "make", "a", "gear"],
            "language.md#gears",
        ),
        (&["step", "file"], "step.md"),
        (
            &["holes", "for", "screws"],
            "language.md#holes-bosses-and-slots",
        ),
        (&["lattice"], "language.md#blends-and-lattices"),
        (&["limits"], "language.md#limits"),
        (&["exit", "codes"], "command.md#exit-codes-and-json"),
        (&["variants"], "command.md#sizes-and-variants"),
    ] {
        let (exit, text) = asked(words);
        assert_eq!(exit, 0, "{words:?}: {text}");
        assert!(text.contains(wanted), "{words:?}: {text}");
    }
}

#[test]
fn a_topic_without_an_answer_fails_and_names_the_nearest() {
    let (exit, text) = asked(&["drawing.extrud_"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &[
            "nothing about \"drawing.extrud_\". The nearest:\n",
            "extrude(",
        ],
    );
    let (exit, text) = asked(&["faces.md#nope"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["nothing about", "  faces.md#names   Names\n"]);
    let (exit, text) = asked(&["zzqxv"]);
    assert_eq!(exit, 2);
    assert_eq!(
        text,
        "nothing about \"zzqxv\". All there is: feruscad guide\n"
    );

    // one of two is not all
    let (exit, answer) = asked_json(&["faces.md#names", "faces.md#nope"]);
    assert_eq!(exit, 2);
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["topics"][0]["found"], true);
    assert_eq!(answer["topics"][1]["found"], false);
    assert_eq!(answer["problems"][0]["code"], "unknown_topic");

    // a word that nothing has does not pass for one that was found
    let (_, text) = asked(&["round", "edges", "zzqxv"]);
    assert_has(
        &text,
        &["nothing here has the word zzqxv, so this is about the rest:\n"],
    );
}

#[test]
fn what_has_no_room_is_named_and_is_no_answer() {
    let pages = [
        "faces.md",
        "edges.md",
        "shells.md",
        "detail.md",
        "editing.md",
        "editing.md#pieces-sizes-and-roofs",
    ];
    let (exit, text) = asked(&pages);
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &[
            // short, so it still goes along
            "(editing.md#pieces-sizes-and-roofs)\n",
            "There was no room for the rest, so ask again: feruscad guide ",
        ],
    );
    assert!(text.len() < MOST, "{}", text.len());
    let (_, answer) = asked_json(&pages);
    let left = answer["left_out"].as_array().expect("a list").len();
    assert!(left > 0, "{answer}");
    assert_eq!(answer["ok"], false);
}

#[test]
fn without_a_topic_it_says_what_there_is() {
    let (exit, text) = asked(&[]);
    assert_eq!(exit, 0);
    assert_has(
        &text,
        &[
            "feruscad guide round edges",
            "  language.md   The FerusCAD language\n",
            "  faces.md#names   Names\n",
        ],
    );
    let (exit, answer) = asked_json(&[]);
    assert_eq!(exit, 0);
    assert!(answer["sections"].as_array().expect("a list").len() > 60);
}
