//! Takes the pages of the guide, models and the notices of others into the program, so that no list of them has to be kept by hand

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let root = root();
    println!("cargo::rustc-env=FERUSCAD_RUST_DIR={}", root.display());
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

    for (variable, name) in [
        ("STARTER", "starter"),
        ("CALIBRATION", "calibration"),
        ("DEMO", "tube-clamp"),
    ] {
        let model = root.join(format!("models/{name}.fcad"));
        println!("cargo::rerun-if-changed={}", model.display());
        println!("cargo::rustc-env={variable}={}", model.display());
    }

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

/// The folder with `docs` and `models`. A package from crates.io has them itself, and here links lead to those of the workspace. Git
/// makes no links on Windows as a rule, so nothing goes through them but `cargo package`
fn root() -> PathBuf {
    let own = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo names it"));
    // the semantics suite builds the same command from its own manifest
    own.ancestors()
        .find(|dir| {
            let docs = dir.join("docs");
            !docs.is_symlink()
                && docs.join("command.md").is_file()
                && dir.join("models/starter.fcad").is_file()
        })
        .expect("the command needs the guide and models")
        .to_path_buf()
}

/// A path as a text of Rust
fn quoted(path: &Path) -> String {
    format!("{:?}", path.to_str().expect("the path is text"))
}
