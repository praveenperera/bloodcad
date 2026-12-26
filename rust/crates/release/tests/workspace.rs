//! The packages that this workspace really has

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use feruscad_release::{Packages, VERSION, check_licences, check_version};
#[cfg(unix)]
use feruscad_release::{Release, write_papers};

/// A list in `release/names.sh`
#[cfg(unix)]
fn names(list: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut shell = Command::new("sh");
    shell.args(["-c", &format!(". release/names.sh && echo ${list}")]);
    let said = shell.current_dir(root).output().expect("a shell").stdout;
    let said = String::from_utf8(said).expect("names");
    said.split_whitespace().map(str::to_owned).collect()
}

/// The Cargo that built this test
fn cargo() -> Command {
    Command::new(env!("CARGO"))
}

/// What the manifests of this workspace say, by the name of each package
fn manifests() -> serde_json::Value {
    let mut cargo = cargo();
    cargo.args(["metadata", "--format-version", "1", "--locked", "--no-deps"]);
    let said = cargo.current_dir(env!("CARGO_MANIFEST_DIR")).output();
    let read: serde_json::Value =
        serde_json::from_slice(&said.expect("cargo").stdout).expect("what Cargo knows");
    let packages = read["packages"].as_array().expect("packages").iter();
    packages
        .map(|own| {
            (
                own["name"].as_str().expect("a name").to_owned(),
                own.clone(),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[test]
fn every_dependency_has_an_allowed_licence() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let packages = Packages::of(here, None).expect("packages");
    match check_licences(&packages) {
        // a list that is suddenly short was not read whole
        Ok(count) => assert!(count > 50, "only {count} dependencies"),
        Err(fault) => panic!("{fault}"),
    }
}

/// A package without its text is found on the push that brings it, and not when somebody makes a release
#[cfg(unix)]
#[test]
fn the_programs_have_their_papers_for_every_system() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let names = names("packages");
    let places = [
        "product",
        "program",
        "version",
        "repository",
        "target",
        "commit",
        "compiler",
    ];
    let mut release = Release {
        target: String::new(),
        packages: names,
        values: places.map(|name| (name.to_owned(), "x".to_owned())).into(),
    };
    assert_eq!(release.packages.len(), 4);
    for target in [
        "x86_64-unknown-linux-musl",
        "aarch64-unknown-linux-musl",
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ] {
        target.clone_into(&mut release.target);
        let folder = tempfile::tempdir().expect("a folder");
        let packages = Packages::of(&root, Some(target)).expect("packages");
        if let Err(fault) = write_papers(&packages, &release, folder.path()) {
            panic!("{target}: {fault}");
        }
    }
}

#[test]
fn the_text_of_the_release_is_about_this_version() {
    let text = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release/notes.md");
    let tag = format!("v{VERSION}");
    if let Err(fault) = check_version(VERSION, Some(&tag), &text) {
        panic!("{fault}");
    }
}

/// Somebody who adds a crate decides whether others get it, and one that they get needs no crate that they do not
#[cfg(unix)]
#[test]
fn each_crate_for_others_is_in_the_list_after_those_that_it_needs() {
    let crates = names("crates");
    let all = manifests();
    let public = all.as_object().expect("packages").iter();
    let mut public: Vec<&String> = public
        .filter(|(_, own)| own["publish"].is_null())
        .map(|(name, _)| name)
        .collect();
    let mut listed: Vec<&String> = crates.iter().collect();
    public.sort();
    listed.sort();
    assert_eq!(public, listed);

    for (at, name) in crates.iter().enumerate() {
        let own = &all[name];
        for field in ["description", "license", "repository"] {
            assert!(own[field].is_string(), "{name} has no {field}");
        }
        for need in own["dependencies"].as_array().expect("dependencies") {
            // Cargo leaves out what only tests need, if it has a path and no version
            let is_for_tests = need["kind"] == "dev" && need["req"] == "*";
            if need["path"].is_null() || is_for_tests {
                continue;
            }
            let other = need["name"].as_str().expect("a name");
            assert_eq!(need["req"], format!("={VERSION}"), "{name} needs {other}");
            let is_before = crates[..at].iter().any(|own| own == other);
            assert!(is_before, "{name} needs {other}");
        }
    }
}

/// Each published crate carries the repository licence in its archive
#[test]
fn each_publishable_crate_packages_the_licence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let licence = fs::read(root.join("../LICENSE")).expect("repository LICENSE");
    let all = manifests();
    for (name, own) in all.as_object().expect("packages") {
        if own["publish"].as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let manifest = Path::new(own["manifest_path"].as_str().expect("manifest path"));
        let path = manifest.with_file_name("LICENSE");
        assert_eq!(
            fs::read(path).unwrap_or_else(|fault| panic!("{name} LICENSE: {fault}")),
            licence,
            "{name} LICENSE differs from the repository LICENSE"
        );

        let output = cargo()
            .current_dir(&root)
            .args(["package", "--list", "--locked", "--allow-dirty", "-p", name])
            .output()
            .expect("cargo package");
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let files = String::from_utf8(output.stdout).expect("Cargo package file list");
        assert!(
            files.lines().any(|file| file == "LICENSE"),
            "{name} package has no LICENSE"
        );
    }
}

/// The CLI package carries the same notices as the checkout
#[test]
fn the_cli_has_the_root_notices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packaged = root.join("crates/cli/NOTICES.md");
    for notices in [root.join("NOTICES.md"), root.join("../NOTICES.md")] {
        let text = match fs::read(&notices) {
            Ok(text) => text,
            Err(fault) if fault.kind() == ErrorKind::NotFound => continue,
            Err(fault) => panic!("{}: {fault}", notices.display()),
        };
        assert_eq!(
            fs::read(&packaged).expect("crates/cli/NOTICES.md must accompany root NOTICES.md"),
            text,
            "crates/cli/NOTICES.md differs from {}",
            notices.display()
        );
    }
}

/// `cargo binstall` asks for a file by its name, and finds out only after the release whether there is one
#[cfg(unix)]
#[test]
fn cargo_binstall_finds_the_archive_of_each_system() {
    let all = manifests();
    let binstall = &all["feruscad-cli"]["metadata"]["binstall"];
    let overrides = binstall["overrides"].as_object().expect("systems");
    let targets = [
        ("x86_64-unknown-linux-musl", "linux-x64"),
        ("x86_64-unknown-linux-gnu", "linux-x64"),
        ("aarch64-unknown-linux-musl", "linux-arm64"),
        ("aarch64-unknown-linux-gnu", "linux-arm64"),
        ("aarch64-apple-darwin", "macos-arm64"),
        ("x86_64-apple-darwin", "macos-x64"),
        ("x86_64-pc-windows-msvc", "windows-x64"),
    ];
    assert_eq!(overrides.len(), targets.len());
    let mut found = Vec::new();
    for (target, system) in targets {
        let own = &overrides[target];
        // as release/pack.sh names the archive and the folder in it
        let name = format!("feruscad-{{ version }}-{system}");
        let (ending, format) = match system {
            "windows-x64" => ("zip", "zip"),
            _ => ("tar.gz", "tgz"),
        };
        let url = format!("{{ repo }}/releases/download/v{{ version }}/{name}.{ending}");
        assert_eq!(own["pkg-url"], url);
        assert_eq!(own["bin-dir"], format!("{name}/{{ bin }}{{ binary-ext }}"));
        let said = own.get("pkg-fmt").unwrap_or(&binstall["pkg-fmt"]);
        assert_eq!(said, format);
        found.push(system.to_owned());
    }
    let mut systems = names("systems");
    systems.sort();
    found.sort();
    found.dedup();
    assert_eq!(found, systems);
}
