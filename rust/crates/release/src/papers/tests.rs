use std::fs;

use tempfile::TempDir;

use super::*;

const MIT: &str = "Copyright Somebody\n\nPermission is hereby granted, free of charge, to any person obtaining a copy";
const APACHE: &str = "Apache License\nVersion 2.0, January 2004\n\nTERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION";

/// A repository with one program that uses the package `used`, which is built with `builds` and tested with `tests`
struct Repository(TempDir);

impl Repository {
    fn new() -> Self {
        let own = Self(tempfile::tempdir().expect("a folder"));
        own.put("LICENSE", "our own licence");
        own.put("rust/release/archive.md", "{product} {version}\n");
        own.put("rust/release/texts/musl.txt", &format!("musl\n{MIT}"));
        own.put("rust/crates/program/Cargo.toml", "");
        own.put("rust/crates/program/LICENSE", "our own licence");
        own.put("used/LICENSE", MIT);
        own.put("builds/Cargo.toml", "");
        own.put("tests/Cargo.toml", "");
        own
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.0.path().join(name);
        fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        fs::write(path, text).expect("a file");
    }

    fn take(&self, name: &str) -> String {
        fs::read_to_string(self.0.path().join(name)).expect(name)
    }

    /// What Cargo says, with the licences of the three packages
    fn packages(&self, used: &str, builds: &str, tests: &str) -> Packages {
        let at = |name: &str| self.0.path().join(name).join("Cargo.toml");
        let other = |name: &str, licence: &str| {
            let licence = (!licence.is_empty()).then_some(licence);
            serde_json::json!({
                "id": name, "name": name, "version": "1.0.0", "source": "crates.io",
                "license": licence, "repository": null, "manifest_path": at(name),
            })
        };
        let json = serde_json::json!({
            "workspace_root": self.0.path().join("rust"),
            "workspace_members": ["ours"],
            "packages": [
                {
                    "id": "ours", "name": "program", "version": "0.1.0", "source": null, "license": "Apache-2.0",
                    "repository": null, "manifest_path": at("rust/crates/program"),
                },
                other("used", used), other("builds", builds), other("tests", tests),
            ],
            "resolve": { "nodes": [
                { "id": "ours", "deps": [
                    { "pkg": "used", "dep_kinds": [{ "kind": null }, { "kind": "dev" }] },
                    { "pkg": "builds", "dep_kinds": [{ "kind": "build" }] },
                    { "pkg": "tests", "dep_kinds": [{ "kind": "dev" }] },
                ] },
                { "id": "used", "deps": [] },
                { "id": "builds", "deps": [] },
                { "id": "tests", "deps": [] },
            ] },
        });
        Packages::read(json.to_string().as_bytes()).expect("packages")
    }

    fn papers(&self, used: &str, target: &str) -> Result<String, String> {
        let values = [("product", "Product"), ("version", "0.1.0")];
        let release = Release {
            target: target.to_owned(),
            packages: vec!["program".to_owned()],
            values: values.map(|(a, b)| (a.to_owned(), b.to_owned())).into(),
        };
        let packages = self.packages(used, "MIT", "MIT");
        write_papers(&packages, &release, &self.0.path().join("out")).map_err(|e| e.to_string())
    }

    /// The papers are refused, with these words, and none of them is there
    fn refuses(&self, used: &str, words: &str) {
        let said = self
            .papers(used, "x86_64-unknown-linux-musl")
            .expect_err(words);
        assert!(said.contains(words), "no {words:?} in {said}");
        assert!(!self.0.path().join("out").exists(), "{words}");
    }
}

#[test]
fn each_paper_is_there() {
    let own = Repository::new();
    let said = own
        .papers("MIT", "aarch64-unknown-linux-musl")
        .expect("papers");
    // the missing file is said, and never passed over
    assert!(
        said.starts_with("1 packages of others, there is no NOTICES.md"),
        "{said}"
    );
    assert!(
        own.take("out/NOTICES.md")
            .contains("No data that others made")
    );
    assert_eq!(own.take("out/LICENSE"), "our own licence");
    assert_eq!(own.take("out/README.md"), "Product 0.1.0\n");
    let texts = own.take("out/LICENSES.txt");
    for part in [
        "used 1.0.0: MIT, crates.io",
        "musl: MIT",
        "Copyright Somebody",
    ] {
        assert!(texts.contains(part), "no {part:?} in {texts}");
    }
    assert!(
        !texts.contains("builds") && !texts.contains("tests"),
        "{texts}"
    );
    assert!(
        own.take("out/RUST-LIBRARY.html")
            .contains("Rust Standard Library")
    );

    own.papers("MIT", "aarch64-apple-darwin").expect("papers");
    assert!(!own.take("out/LICENSES.txt").contains("musl"));
}

#[test]
fn a_licence_counts_also_where_it_only_builds_or_tests() {
    let own = Repository::new();
    let said = |used, builds, tests| {
        check_licences(&own.packages(used, builds, tests)).map_err(|e| e.to_string())
    };
    assert_eq!(said("MIT", "MIT OR GPL-3.0-only", "Zlib"), Ok(3));
    let refused = said("GPL-3.0-only", "", "MIT AND").expect_err("three faults");
    for part in [
        "used 1.0.0: GPL-3.0-only\n",
        "builds 1.0.0: names no licence\n",
        "tests 1.0.0: MIT AND\n",
        "allowed are MIT, ",
    ] {
        assert!(refused.contains(part), "no {part:?} in {refused}");
    }
    own.put("tests/COPYING.OTHERS", "Mozilla Public License Version 2.0");
    let refused = said("MIT", "MIT", "MIT").expect_err("a file of others");
    let words = "tests 1.0.0: MIT, but a file of it has the mozilla public license\n";
    assert!(refused.contains(words), "{refused}");
}

#[test]
fn a_package_without_the_text_of_its_licence_is_refused() {
    let own = Repository::new();
    own.refuses(
        "MIT AND Apache-2.0",
        "used 1.0.0: MIT AND Apache-2.0, but no file has its text",
    );
    // a licence further down in the folder counts, and so does a text that somebody took from the source
    own.put("used/vendored/COPYING", APACHE);
    own.papers("MIT AND Apache-2.0", "x86_64-pc-windows-msvc")
        .expect("papers");

    let own = Repository::new();
    own.put("used/LICENSE", "see our web page");
    own.refuses("MIT", "release/texts");
    own.put("rust/release/texts/used.txt", MIT);
    own.papers("MIT", "x86_64-pc-windows-msvc").expect("papers");

    let own = Repository::new();
    own.put("rust/release/texts/musl.txt", "see our web page");
    own.refuses("MIT", "musl: MIT, but no file has its text");
}

#[test]
fn work_of_others_in_our_packages_needs_the_notices() {
    let own = Repository::new();
    own.put(
        "rust/crates/program/data/LICENSE",
        "Copyright\n  Data People",
    );
    own.refuses(
        "MIT",
        "NOTICES.md does not have the text of \"Copyright\" in program",
    );
    own.put("rust/NOTICES.md", "# Notices\n\nnothing");
    own.refuses("MIT", "NOTICES.md does not have the text");
    let text = "# Notices\n\nThe data:\n\nCopyright Data People\n";
    own.put("rust/NOTICES.md", text);
    let said = own.papers("MIT", "x86_64-pc-windows-msvc").expect("papers");
    assert!(said.ends_with("NOTICES.md goes along"), "{said}");
    assert_eq!(own.take("out/NOTICES.md"), text);
}

#[test]
fn the_short_readme_is_filled_in_whole() {
    let own = Repository::new();
    for (text, words) in [
        ("{product} {version} {target}", "nothing fills \"{target}\""),
        ("{product} {version} }", "nothing fills \"}\""),
        ("{product}", "has no place for {version}"),
    ] {
        own.put("rust/release/archive.md", text);
        own.refuses("MIT", words);
    }
}

#[test]
fn what_cargo_does_not_describe_is_refused() {
    let own = Repository::new();
    let packages = own.packages("MIT", "MIT", "MIT");
    assert!(packages.inside(&["missing".to_owned()]).is_err());
    // a dependency is no program of ours
    assert!(packages.inside(&["used".to_owned()]).is_err());
    let json = r#"{ "workspace_root": "", "workspace_members": ["a"], "packages": [
        { "id": "a", "name": "a", "version": "1.0.0", "source": null, "license": null, "repository": null, "manifest_path": "a" }],
        "resolve": { "nodes": [{ "id": "a", "deps": [{ "pkg": "b", "dep_kinds": [{ "kind": null }] }] }] } }"#;
    let packages = Packages::read(json.as_bytes()).expect("packages");
    let said = packages
        .inside(&["a".to_owned()])
        .expect_err("b is unknown")
        .to_string();
    assert!(said.contains("nothing about b"), "{said}");
    assert!(Packages::read(b"{}").is_err());
}

#[test]
fn a_path_dependency_outside_the_workspace_is_checked_as_third_party() {
    let own = Repository::new();
    own.put("vendored/Cargo.toml", "");
    own.put("vendored/LICENSE", MIT);
    let at = |name: &str| own.0.path().join(name).join("Cargo.toml");
    let metadata = |licence: &str| {
        let json = serde_json::json!({
            "workspace_root": own.0.path().join("rust"),
            "workspace_members": ["ours"],
            "packages": [
                {
                    "id": "ours", "name": "program", "version": "0.1.0", "source": null,
                    "license": "Apache-2.0", "repository": null, "manifest_path": at("rust/crates/program"),
                },
                {
                    "id": "vendored", "name": "vendored", "version": "0.5.0", "source": null,
                    "license": licence, "repository": null, "manifest_path": at("vendored"),
                },
            ],
            "resolve": { "nodes": [
                { "id": "ours", "deps": [{ "pkg": "vendored", "dep_kinds": [{ "kind": null }] }] },
                { "id": "vendored", "deps": [] },
            ] },
        });
        Packages::read(json.to_string().as_bytes()).expect("packages")
    };

    // a non-workspace path dependency with source: null must not bypass licence checks
    let bad = metadata("GPL-3.0-only");
    let err = check_licences(&bad)
        .expect_err("GPL path dependency must be refused")
        .to_string();
    assert!(err.contains("vendored 0.5.0: GPL-3.0-only"), "{err}");
    assert!(bad.inside(&["vendored".to_owned()]).is_err());

    // an allowed non-workspace path dependency appears in LICENSES.txt
    let good = metadata("MIT");
    assert_eq!(check_licences(&good).expect("allowed"), 1);
    let values = [("product", "Product"), ("version", "0.1.0")];
    let release = Release {
        target: "aarch64-apple-darwin".to_owned(),
        packages: vec!["program".to_owned()],
        values: values.map(|(a, b)| (a.to_owned(), b.to_owned())).into(),
    };
    write_papers(&good, &release, &own.0.path().join("out")).expect("papers");
    assert!(own.take("out/LICENSES.txt").contains("vendored 0.5.0: MIT"));
}
