//! Takes the pages of the guide and the notices of others into the program, so that no list of them has to be kept by hand

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo names it"));
    // Cargo gives the script's path relative to the workspace, which can be above the manifest.
    let script = manifest
        .ancestors()
        .map(|dir| dir.join(file!()))
        .find(|path| path.is_file())
        .expect("the build script lies in the workspace");
    let root = script
        .parent()
        .expect("the script lies in the CLI crate")
        .join("../..");
    let out = PathBuf::from(env::var("OUT_DIR").expect("Cargo names it"));

    let docs = root.join("docs");
    println!("cargo::rerun-if-changed={}", docs.display());
    let entries = fs::read_dir(&docs).expect("the pages lie in rust/docs");
    let mut pages: Vec<PathBuf> = entries
        .map(|own| own.expect("a page can be read").path())
        .filter(|own| own.extension().is_some_and(|end| end == "md"))
        .collect();
    pages.sort();
    let mut code = String::from("&[\n");
    for page in &pages {
        let name = page.file_name().and_then(|own| own.to_str());
        let name = name.expect("the name of a page is text");
        let _ = writeln!(code, "    ({name:?}, include_str!({})),", quoted(page));
    }
    code.push_str("]\n");
    fs::write(out.join("pages.rs"), code).expect("Cargo gives a folder to write into");

    // Cargo would build all again each time for a file that is not there. Whatever brings work of others into the program changes
    // the lock file too
    println!(
        "cargo::rerun-if-changed={}",
        root.join("Cargo.lock").display()
    );
    let notices = root.join("NOTICES.md");
    let code = if notices.is_file() {
        println!("cargo::rerun-if-changed={}", notices.display());
        format!("Some(include_str!({}))\n", quoted(&notices))
    } else {
        "None\n".into()
    };
    fs::write(out.join("notices.rs"), code).expect("Cargo gives a folder to write into");
}

/// A path as a text of Rust
fn quoted(path: &Path) -> String {
    format!("{:?}", path.to_str().expect("the path is text"))
}
