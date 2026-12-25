//! The packages that this workspace really has

use std::path::Path;

use bloodcad_release::{Packages, Release, VERSION, check_licences, check_version, write_papers};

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
    let mut shell = std::process::Command::new("sh");
    shell.args(["-c", ". release/names.sh && echo $packages"]);
    let names = shell.current_dir(&root).output().expect("a shell").stdout;
    let names = String::from_utf8(names).expect("the names of packages");
    let names = names.split_whitespace().map(str::to_owned);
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
        packages: names.collect(),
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
