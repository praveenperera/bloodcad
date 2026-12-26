//! The pages of the guide, cut into sections at their headings

/// Every page of rust/docs by its name, as build.rs finds them
const PAGES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/pages.rs"));

/// What may come one day, which must not pass for something that works
const ROADMAP: &str = "roadmap.md";

/// The page to start with
const LANGUAGE: &str = "language.md";

/// A heading with the text up to the next one
#[derive(Debug, PartialEq, Eq)]
pub struct Section {
    page: &'static str,
    pub about: About,
    /// The number of # in front of it
    level: usize,
    pub title: &'static str,
    /// How a reader asks for it, such as `faces.md#names`. The first one of a page is called as the page
    pub name: String,
    /// With its heading, and with links as names to ask for
    pub text: String,
}

/// Which readers a page is for
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum About {
    /// Somebody who writes a model
    Models,
    /// Somebody who calls the library from Rust
    Library,
    /// Nobody yet
    Plans,
}

impl About {
    /// A page tells by its examples: models in the language, or programs in Rust. One without either is about using the command
    fn of(page: &str, text: &str) -> Self {
        let has = |fence: &str| {
            text.lines().any(|own| {
                own.strip_prefix(fence)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            })
        };
        if page == ROADMAP {
            Self::Plans
        } else if has("```rust") && !has("```fcad") {
            Self::Library
        } else {
            Self::Models
        }
    }
}

impl Section {
    /// Whether the answer for this page includes the other section
    pub fn covers(&self, other: &Self) -> bool {
        self.is_page() && self.page == other.page
    }

    pub fn is_page(&self) -> bool {
        self.name == self.page
    }
}

/// Every section of every page, those for models first
pub struct Pages(Vec<Section>);

impl Pages {
    pub fn read() -> Self {
        Self::of(PAGES)
    }

    pub fn of(pages: &[(&'static str, &'static str)]) -> Self {
        let mut pages: Vec<(About, &str, &str)> = pages
            .iter()
            .map(|&(name, text)| (About::of(name, text), name, text))
            .collect();
        pages.sort_by_key(|&(about, name, _)| (about, name != LANGUAGE, name));
        let sections = pages
            .into_iter()
            .flat_map(|(about, name, text)| sections(name, about, text));
        Self(sections.collect())
    }

    pub fn all(&self) -> &[Section] {
        &self.0
    }

    /// A section by its name
    pub fn named(&self, name: &str) -> Option<&Section> {
        self.0.iter().find(|own| own.name == name)
    }

    /// The sections that stand below this one, at any depth
    pub fn below(&self, section: &Section) -> impl Iterator<Item = &Section> {
        let after = self.0.iter().skip_while(move |own| *own != section).skip(1);
        after.take_while(|own| own.page == section.page && own.level > section.level)
    }
}

fn sections(page: &'static str, about: About, text: &'static str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    let mut is_code = false;
    for line in text.lines() {
        if line.starts_with("```") {
            is_code = !is_code;
        }
        // a comment of a shell looks like a heading
        if let Some((level, title)) = heading(line).filter(|_| !is_code) {
            let anchor = anchor(title);
            let same = out.iter().filter(|own| self::anchor(own.title) == anchor);
            let name = match (out.is_empty(), same.count()) {
                (true, _) => page.to_string(),
                (false, 0) => format!("{page}#{anchor}"),
                // as GitHub does with a title that is there twice
                (false, count) => format!("{page}#{anchor}-{count}"),
            };
            out.push(Section {
                page,
                about,
                level,
                title,
                name,
                text: String::new(),
            });
        }
        if let Some(last) = out.last_mut() {
            if is_code {
                last.text.push_str(line);
            } else {
                last.text.push_str(&with_names(line, page));
            }
            last.text.push('\n');
        }
    }
    out
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let title = line.trim_start_matches('#');
    let level = line.len() - title.len();
    let title = title.strip_prefix(' ')?;
    (level > 0).then_some((level, title))
}

/// The name of a heading in a link, as GitHub makes it
fn anchor(title: &str) -> String {
    let kept = title.to_lowercase();
    let kept = kept.chars().filter_map(|own| match own {
        ' ' => Some('-'),
        own if own.is_alphanumeric() || own == '-' || own == '_' => Some(own),
        _ => None,
    });
    kept.collect()
}

/// A line with each link as its text and the name of the section to ask for
fn with_names(line: &str, page: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some((before, text, target, after)) = link(rest) {
        let target = target.trim_start_matches("../");
        let target = if target.starts_with('#') {
            format!("{page}{target}")
        } else {
            target.to_string()
        };
        out.push_str(before);
        if text == target {
            out.push_str(text);
        } else {
            out.push_str(&format!("{text} ({target})"));
        }
        rest = after;
    }
    out + rest
}

/// The first link: what stands before it, its text, its target and what stands behind it
fn link(line: &str) -> Option<(&str, &str, &str, &str)> {
    let middle = line.find("](")?;
    let start = line[..middle].rfind('[')?;
    let end = middle + line[middle..].find(')')?;
    Some((
        &line[..start],
        &line[start + 1..middle],
        &line[middle + 2..end],
        &line[end + 1..],
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::super::MOST;
    use super::{About, PAGES, Pages};

    const PAGE: &str = "# Models

A `Peg` goes into a hole. See [here](#sizes), [faces.md](faces.md) and [the box](../models/box.fcad).

```sh
# this is no heading
```

## Sizes, and more

They have ranges.

### Deep

## Parts
";

    #[test]
    fn every_section_has_room_in_one_answer() {
        let pages = Pages::read();
        let long: Vec<&str> = pages
            .all()
            .iter()
            .filter(|own| own.text.len() > MOST)
            .map(|own| own.name.as_str())
            .collect();
        assert!(
            pages.all().len() > 60 && long.is_empty(),
            "give these more headings: {long:?}"
        );
    }

    #[test]
    fn a_page_is_cut_at_its_headings_and_its_links_can_be_asked_for() {
        let pages = Pages::of(&[("models.md", PAGE), ("other.md", "# Other\n")]);
        let names: Vec<_> = pages.all().iter().map(|own| own.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "models.md",
                "models.md#sizes-and-more",
                "models.md#deep",
                "models.md#parts",
                "other.md"
            ]
        );
        let whole = pages.named("models.md").unwrap();
        assert_eq!(
            whole.text,
            "# Models\n\nA `Peg` goes into a hole. See here (models.md#sizes), faces.md and the box (models/box.fcad).\n\n```sh\n# this is no heading\n```\n\n"
        );
        let below = |name: &str| -> Vec<_> {
            let section = pages.named(name).unwrap();
            pages.below(section).map(|own| own.title).collect()
        };
        assert_eq!(below("models.md"), ["Sizes, and more", "Deep", "Parts"]);
        assert_eq!(below("models.md#sizes-and-more"), ["Deep"]);
        assert_eq!(below("models.md#parts"), [""; 0]);
    }

    #[test]
    fn a_page_is_for_those_whose_language_its_examples_are_in() {
        let model = "# A\n\n```fcad\n```\n\n```rust\n```\n";
        let named = "# Named\n\n```fcad example.fcad\n```\n\n```rust\n```\n";
        let pages = Pages::of(&[
            ("a.md", "# A\n\n```rust\n```\n"),
            ("b.md", model),
            ("named.md", named),
            ("lib.md", "# Lib\n\n```rust example.rs\n```\n"),
            ("language.md", "# L\n"),
            ("roadmap.md", "# R\n"),
            ("c.md", "# C\n\nThe word rust alone says nothing\n"),
        ]);
        let all: Vec<_> = pages
            .all()
            .iter()
            .map(|own| (own.name.as_str(), own.about))
            .collect();
        assert_eq!(
            all,
            [
                ("language.md", About::Models),
                ("b.md", About::Models),
                ("c.md", About::Models),
                ("named.md", About::Models),
                ("a.md", About::Library),
                ("lib.md", About::Library),
                ("roadmap.md", About::Plans),
            ]
        );
    }

    #[test]
    fn every_page_is_in_the_guide_and_every_link_between_them_leads_somewhere() {
        let folder = Path::new(env!("FERUSCAD_RUST_DIR")).join("docs");
        let beside = |name: &str| {
            [&folder.join(".."), &folder.join("../..")]
                .iter()
                .any(|own| own.join(name).is_file())
        };
        let mut there: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|own| own.unwrap().file_name().into_string().unwrap())
            .collect();
        let mut given: Vec<&str> = PAGES.iter().map(|(name, _)| *name).collect();
        there.sort_unstable();
        given.sort_unstable();
        assert_eq!(given, there);

        let pages = Pages::read();
        for section in pages.all() {
            for (at, _) in section.text.match_indices(".md") {
                let start = section.text[..at]
                    .rfind(|own: char| !own.is_alphanumeric() && own != '-' && own != '/')
                    .map_or(0, |own| own + 1);
                let rest = &section.text[at..];
                let end = rest
                    .find([')', ' ', ',', ']', '\n', '`'])
                    .unwrap_or(rest.len());
                let name = section.text[start..at + end].trim_end_matches('.');
                // a heading of a file outside of the guide is not looked up, only the file
                let file = name.split('#').next().unwrap_or_default();
                assert!(
                    pages.named(name).is_some() || beside(file),
                    "{}: {name}",
                    section.name
                );
            }
        }
    }
}
