//! The packages that this workspace really has

use std::path::Path;

use bloodcad_release::{Packages, VERSION, check_licences, check_version};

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

#[test]
fn the_text_of_the_release_is_about_this_version() {
    let text = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release/notes.md");
    let tag = format!("v{VERSION}");
    if let Err(fault) = check_version(VERSION, Some(&tag), &text) {
        panic!("{fault}");
    }
}
