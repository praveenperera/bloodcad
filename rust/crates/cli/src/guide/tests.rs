use super::pages::{About, Pages};
use super::{Found, Guide, MOST_NAMED, Told, calls_of};

fn guide(more: &[(&'static str, &'static str)]) -> Guide {
    let mut pages = Vec::from(include!(concat!(env!("OUT_DIR"), "/pages.rs")));
    pages.extend(more);
    Guide {
        pages: Pages::of(&pages),
        calls: calls_of(None),
    }
}

/// What a caller gets who writes a text as loose words
fn asked<'a>(guide: &'a Guide, text: &str) -> Vec<Told<'a>> {
    let words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    let topics = guide.topics(&words);
    let found = topics.iter().map(|own| guide.find(own));
    found
        .filter_map(|own| match own {
            Found::Told(told) => Some(told),
            Found::Nothing(_) => None,
        })
        .collect()
}

/// The names of all sections in an answer, the one with its text first
fn names(told: &Told) -> Vec<String> {
    let whole = told.whole.iter().map(|own| own.section);
    let all = whole.chain(told.named.iter().copied());
    all.map(|own| own.name.clone()).collect()
}

/// Letters, digits and blanks, as somebody types who has not read the title
fn plain(title: &str) -> String {
    let kept = title.to_lowercase();
    let kept = kept
        .chars()
        .map(|own| if own.is_alphanumeric() { own } else { ' ' });
    kept.collect()
}

#[test]
fn every_section_about_models_is_found_by_the_words_of_its_title() {
    let guide = guide(&[]);
    let mut count = 0;
    let sections = guide.pages.all().iter();
    for section in sections.filter(|own| own.about == About::Models && !own.is_page()) {
        count += 1;
        let told = asked(&guide, &plain(section.title));
        let [told] = &told[..] else {
            panic!("{}: {} answers", section.name, told.len());
        };
        let names = names(told);
        // the ones that share a title stand together at the start
        let same = guide.pages.all().iter();
        let same = same
            .filter(|own| own.title.eq_ignore_ascii_case(section.title))
            .count();
        let at = names.iter().position(|own| *own == section.name);
        assert!(
            at.is_some_and(|at| at < same.max(1)),
            "{}: {names:?}",
            section.name
        );
    }
    assert!(count > 35, "{count}");
}

/// A page as somebody may add it to rust/docs, without a word about it in this program
const RECIPES: &str = r#"# Recipes

What comes up in most parts.

## A clip for a cable

It opens by 0.4 mm:

```bcad
let open = outline.taper_by(two: 2)?.taper_by(two: 1)?
```

## How do I make it?

## A clip for a cable
"#;

#[test]
fn a_new_page_is_found_by_its_titles_and_by_the_calls_in_it() {
    let guide = guide(&[("clips.md", RECIPES)]);
    for words in [
        "a clip for a cable",
        "cable clip",
        "clips for cables",
        "Cable-clip",
    ] {
        let told = asked(&guide, words);
        let whole = told[0].whole.as_ref().expect("the text of the section");
        assert_eq!(whole.section.name, "clips.md#a-clip-for-a-cable", "{words}");
        assert!(whole.text.contains("It opens by 0.4 mm"), "{words}");
        // the second one with this title, by the name that GitHub gives it
        assert_eq!(told[0].named[0].name, "clips.md#a-clip-for-a-cable-1");
        assert!(told[0].named.len() <= MOST_NAMED + 1);
    }
    // a title of words that say nothing elsewhere
    let told = asked(&guide, "how do I make it");
    assert_eq!(names(&told[0]), ["clips.md#how-do-i-make-it"]);
    // a name of a call, which stands in no other section
    let told = asked(&guide, "taper_by");
    assert_eq!(names(&told[0])[0], "clips.md#a-clip-for-a-cable");
}
