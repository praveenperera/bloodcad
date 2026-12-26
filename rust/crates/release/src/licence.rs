//! Which licences a dependency may have, and whether its files hold the text of one

/// A licence that a dependency may have
struct Allowed {
    /// Its name in the list of SPDX
    name: &'static str,
    /// Words that every copy of its text has, in small letters and with single spaces
    words: &'static str,
}

/// The licences that let anyone pass on a program, and only ask that their text goes along. Whoever adds one reads it first: a
/// licence that also asks for the source code, or that forbids a use, has no place here
const ALLOWED: [Allowed; 5] = [
    Allowed {
        name: "MIT",
        words: "permission is hereby granted, free of charge, to any person obtaining",
    },
    Allowed {
        name: "Apache-2.0",
        words: "terms and conditions for use, reproduction, and distribution",
    },
    Allowed {
        name: "BSD-2-Clause",
        words: "redistribution and use in source and binary forms",
    },
    Allowed {
        name: "Zlib",
        words: "this software is provided 'as-is', without any express or implied warranty",
    },
    Allowed {
        name: "Unicode-3.0",
        words: "permission is hereby granted, free of charge, to any person obtaining a copy of data files and any associated documentation",
    },
];

/// Words of licences that ask for more than their text, such as for the source code, each with a part of their names in the list of SPDX. A
/// package can bring a file of others under one of them and still name only its own licence
const DEMANDING: [(&str, &str); 8] = [
    ("mozilla public license", "MPL-"),
    // the lesser ones speak of the general one too
    ("gnu general public license", "GPL-"),
    ("gnu lesser general public license", "GPL-"),
    ("gnu library general public license", "GPL-"),
    ("gnu affero general public license", "AGPL-"),
    ("eclipse public license", "EPL-"),
    ("common development and distribution license", "CDDL-"),
    ("european union public licence", "EUPL-"),
];

/// Packages with such a text for which somebody has read what it asks for, and NOTICES.md does that
const CLEARED: [&str; 1] = ["faer"];

/// Parentheses in parentheses. No package has more than one, and each takes a step of the stack
const DEEPEST: usize = 16;

/// What a package says about its licence, such as `(MIT OR Apache-2.0) AND Unicode-3.0`
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Licence {
    One(String),
    /// One of them is enough
    Any(Vec<Self>),
    /// Each of them counts
    All(Vec<Self>),
}

impl Licence {
    /// Nothing if it is not written as SPDX asks, or in the older form with a slash for OR
    pub(crate) fn read(text: &str) -> Option<Self> {
        // Cargo's older `/` syntax is only a flat OR of bare licence names; mixing it with SPDX
        // operators such as AND would invert precedence
        if text.contains('/') {
            let parts: Vec<&str> = text.split('/').map(str::trim).collect();
            let valid = |part: &&str| {
                !part.is_empty()
                    && !part
                        .chars()
                        .any(|c| c.is_whitespace() || matches!(c, '(' | ')'))
                    && !matches!(*part, "OR" | "AND" | "WITH")
            };
            return parts.iter().all(valid).then(|| {
                Self::Any(
                    parts
                        .into_iter()
                        .map(|part| Self::One(part.to_owned()))
                        .collect(),
                )
            });
        }
        let spaced = text.replace('(', " ( ").replace(')', " ) ");
        let words: Vec<&str> = spaced.split_whitespace().collect();
        let mut rest = words.as_slice();
        let licence = any(&mut rest, DEEPEST)?;
        rest.is_empty().then_some(licence)
    }

    pub(crate) fn is_allowed(&self) -> bool {
        self.holds(&|name| ALLOWED.iter().any(|allowed| allowed.name == name))
    }

    /// Whether these texts are enough to pass it on: of allowed licences only, and with the text of each that counts
    pub(crate) fn is_met_by(&self, texts: &[String]) -> bool {
        let texts: Vec<String> = texts.iter().map(|text| plain(text)).collect();
        self.holds(&|name| {
            ALLOWED
                .iter()
                .filter(|allowed| allowed.name == name)
                .any(|allowed| texts.iter().any(|text| text.contains(allowed.words)))
        })
    }

    fn names(&self, part: &str) -> bool {
        match self {
            Self::One(name) => name.contains(part),
            Self::Any(all) | Self::All(all) => all.iter().any(|licence| licence.names(part)),
        }
    }

    fn holds(&self, one: &impl Fn(&str) -> bool) -> bool {
        match self {
            Self::One(name) => one(name),
            Self::Any(some) => some.iter().any(|licence| licence.holds(one)),
            Self::All(all) => all.iter().all(|licence| licence.holds(one)),
        }
    }
}

/// The demanding licence that the texts of a package have, and that it does not name itself. One that an allowed licence names is a choice, and
/// whoever takes the other one owes it nothing
pub(crate) fn unnamed(package: &str, licence: &Licence, texts: &[String]) -> Option<&'static str> {
    if CLEARED.contains(&package) {
        return None;
    }
    let texts: Vec<String> = texts.iter().map(|text| plain(text)).collect();
    let held = |(words, part): &(&'static str, &str)| {
        texts.iter().any(|text| text.contains(words)) && !licence.names(part)
    };
    DEMANDING.into_iter().find(held).map(|(words, _)| words)
}

/// The names of the allowed licences, for a message
pub(crate) fn allowed() -> String {
    ALLOWED.map(|allowed| allowed.name).join(", ")
}

/// A text as it is compared, since every package breaks its lines elsewhere
pub(crate) fn plain(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

fn any(rest: &mut &[&str], deeper: usize) -> Option<Licence> {
    several(rest, "OR", Licence::Any, |rest| {
        several(rest, "AND", Licence::All, |rest| one(rest, deeper))
    })
}

fn several(
    rest: &mut &[&str],
    between: &str,
    kind: impl Fn(Vec<Licence>) -> Licence,
    each: impl Fn(&mut &[&str]) -> Option<Licence>,
) -> Option<Licence> {
    let first = each(rest)?;
    let mut found = vec![first];
    while rest.first() == Some(&between) {
        *rest = &rest[1..];
        found.push(each(rest)?);
    }
    if found.len() == 1 {
        found.pop()
    } else {
        Some(kind(found))
    }
}

fn one(rest: &mut &[&str], deeper: usize) -> Option<Licence> {
    let (&word, after) = rest.split_first()?;
    *rest = after;
    match word {
        "(" => {
            let inside = any(rest, deeper.checked_sub(1)?)?;
            *rest = rest.strip_prefix(&[")"])?;
            Some(inside)
        }
        ")" | "OR" | "AND" | "WITH" => None,
        name => {
            // an exception makes it another licence, which has to be in the list by its whole name
            let Some(after) = rest.strip_prefix(&["WITH"]) else {
                return Some(Licence::One(name.to_owned()));
            };
            let (&exception, after) = after.split_first()?;
            *rest = after;
            (!["(", ")", "OR", "AND", "WITH"].contains(&exception))
                .then(|| Licence::One(format!("{name} WITH {exception}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIT: &str = "Permission is hereby granted, free of\n charge, to any person obtaining a copy of this software";
    const APACHE: &str = "Apache License\nVersion 2.0, January 2004\n\nTERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION";
    const UNICODE: &str = "UNICODE LICENSE V3\n\nPermission is hereby granted, free of charge, to any person obtaining a copy of data files and any associated documentation";

    #[test]
    fn only_what_the_list_names_is_allowed() {
        let cases = [
            ("MIT", true),
            ("GPL-3.0-only", false),
            ("MIT OR GPL-3.0-only", true),
            ("MIT AND GPL-3.0-only", false),
            ("MIT/Apache-2.0", true),
            ("GPL-2.0/LGPL-3.0", false),
            ("(MIT OR Apache-2.0) AND Unicode-3.0", true),
            ("(MIT OR Apache-2.0) AND OFL-1.1", false),
            // AND binds closer than OR
            ("GPL-3.0-only AND MIT OR Zlib", true),
            ("GPL-3.0-only AND (MIT OR Zlib)", false),
            ("Apache-2.0 WITH LLVM-exception OR MIT", true),
            ("Apache-2.0 WITH LLVM-exception", false),
            ("mit", false),
        ];
        for (text, wanted) in cases {
            let licence = Licence::read(text).expect(text);
            assert_eq!(licence.is_allowed(), wanted, "{text}");
        }
    }

    #[test]
    fn what_is_not_written_as_a_licence_is_none() {
        let deep = format!("{}MIT{}", "(".repeat(100_000), ")".repeat(100_000));
        for text in [
            "",
            " ",
            "OR",
            "MIT OR",
            "OR MIT",
            "MIT Zlib",
            "(MIT",
            "MIT)",
            "()",
            "MIT WITH",
            "MIT WITH OR",
            "MIT AND OR Zlib",
            "/",
            "MIT/",
            "MIT/Apache-2.0 AND GPL-3.0-only",
            "GPL-3.0-only AND MIT/Apache-2.0",
            "(MIT/Apache-2.0) AND Unicode-3.0",
            "MIT/Apache-2.0 WITH LLVM-exception",
            "MIT/OR",
            &deep,
        ] {
            assert_eq!(Licence::read(text), None, "{:.40}", text);
        }
    }

    #[test]
    fn a_licence_needs_its_text() {
        let texts = |texts: &[&str]| {
            texts
                .iter()
                .map(|&text| text.to_owned())
                .collect::<Vec<_>>()
        };
        let met =
            |text: &str, held: &[&str]| Licence::read(text).expect(text).is_met_by(&texts(held));
        assert!(met("MIT", &[MIT]));
        assert!(!met("MIT", &[]));
        assert!(!met("MIT", &["see the licence on our web page"]));
        assert!(met("MIT OR Apache-2.0", &[MIT]));
        assert!(met("Apache-2.0", &[APACHE]));
        assert!(!met("Apache-2.0", &["Apache License Version 2.0"]));
        assert!(!met("MIT AND Unicode-3.0", &[MIT]));
        assert!(!met("Unicode-3.0", &["UNICODE LICENSE V3\n\nCOPYRIGHT"]));
        assert!(!met("Unicode-3.0", &[MIT]));
        assert!(met("MIT AND Unicode-3.0", &[UNICODE, MIT]));
        // the text of a licence that is not allowed helps nobody
        assert!(!met("GPL-3.0-only", &[MIT, "GNU General Public License"]));
    }

    #[test]
    fn a_text_that_asks_for_more_than_the_package_says_is_found() {
        let found = |licence: &str, texts: &[&str]| {
            let texts: Vec<String> = texts.iter().map(|&text| text.to_owned()).collect();
            unnamed("package", &Licence::read(licence).expect(licence), &texts)
        };
        let eigen = "Mozilla Public\nLicense Version 2.0";
        assert_eq!(found("MIT", &[MIT]), None);
        assert_eq!(found("MIT", &[MIT, eigen]), Some("mozilla public license"));
        assert_eq!(
            found("MIT OR Apache-2.0", &[eigen]),
            Some("mozilla public license")
        );
        // whoever may take MIT need not follow the other one
        assert_eq!(found("MIT OR MPL-2.0", &[MIT, eigen]), None);
        let lesser =
            "GNU Lesser General Public License, a version of the GNU General Public License";
        assert_eq!(found("MIT OR LGPL-2.1-or-later", &[MIT, lesser]), None);
        let affero = "GNU Affero General Public License Version 3";
        assert_eq!(
            found("MIT OR LGPL-2.1-or-later", &[MIT, affero]),
            Some("gnu affero general public license")
        );
        assert_eq!(found("MIT OR AGPL-3.0-only", &[MIT, affero]), None);
        // but a choice between two others says nothing about a third one
        assert_eq!(
            found("Unlicense OR MIT", &[MIT, eigen]),
            Some("mozilla public license")
        );
    }
}
