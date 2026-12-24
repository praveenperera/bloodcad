//! The steps of the workflow that decide whether a release may go on
#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

const PROGRAM: &str = "bloodcad";
const SYSTEMS: [&str; 5] = [
    "linux-x64",
    "linux-arm64",
    "macos-arm64",
    "macos-x64",
    "windows-x64",
];

fn put(folder: &TempDir, name: &str, text: &str) {
    let path = folder.path().join(name);
    fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
    fs::write(path, text).expect("a file");
}

/// Whether a script passes, and all that it says
fn run(script: &str, arguments: &[&str], folder: &TempDir) -> (bool, String) {
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release");
    let path = std::env::var("PATH").expect("a path");
    let output = Command::new(scripts.join(script))
        .args(arguments)
        .env(
            "PATH",
            format!("{}:{path}", folder.path().join("bin").display()),
        )
        .current_dir(folder.path())
        .output()
        .expect("a script");
    let said = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

fn archives() -> TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    for system in SYSTEMS {
        let ending = if system.starts_with("windows") {
            "zip"
        } else {
            "tar.gz"
        };
        put(
            &folder,
            &format!("pack/{PROGRAM}-0.1.0-{system}.{ending}"),
            system,
        );
    }
    folder
}

#[test]
fn a_file_that_one_system_makes_otherwise_is_named() {
    let folder = tempfile::tempdir().expect("a folder");
    for system in SYSTEMS {
        put(&folder, &format!("{system}/starter/parts/lid.stl"), "lid");
        put(
            &folder,
            &format!("{system}/starter/.print-files.json"),
            "{}",
        );
    }
    let same = || run("same.sh", &["."], &folder);
    let (passed, said) = same();
    assert!(passed && said.matches("ok  ").count() == 4, "{said}");

    put(&folder, "macos-x64/starter/parts/lid.stl", "lod");
    let (passed, said) = same();
    assert!(
        !passed && said.contains("macos-x64/starter/parts/lid.stl differ"),
        "{said}"
    );
    assert!(said.contains("ok   windows-x64"), "{said}");
    put(&folder, "macos-x64/starter/parts/lid.stl", "lid");

    // a file too many or too few, also a hidden one
    put(&folder, "windows-x64/starter/more.txt", "");
    let (passed, said) = same();
    assert!(
        !passed && said.contains("Only in windows-x64/starter: more.txt"),
        "{said}"
    );
    fs::remove_file(folder.path().join("windows-x64/starter/more.txt")).expect("a file");
    fs::remove_file(folder.path().join("linux-arm64/starter/.print-files.json")).expect("a file");
    let (passed, said) = same();
    assert!(!passed && said.contains(".print-files.json"), "{said}");
}

#[test]
fn a_system_without_files_agrees_with_nothing() {
    for missing in SYSTEMS {
        let folder = tempfile::tempdir().expect("a folder");
        for system in SYSTEMS.into_iter().filter(|system| *system != missing) {
            put(&folder, &format!("{system}/lid.stl"), "lid");
        }
        let said = format!("FAIL {missing}: there are no files of it");
        assert!(run("same.sh", &["."], &folder).1.contains(&said));
        fs::create_dir(folder.path().join(missing)).expect("a folder");
        let (passed, text) = run("same.sh", &["."], &folder);
        assert!(!passed && text.contains(&said), "{text}");
    }
    let empty = tempfile::tempdir().expect("a folder");
    assert!(!run("same.sh", &["."], &empty).0);
    assert!(!run("same.sh", &["missing"], &empty).0);
}

#[test]
fn the_sums_are_of_one_archive_for_each_system() {
    let folder = archives();
    let (passed, said) = run("sums.sh", &["pack"], &folder);
    assert!(passed, "{said}");
    let sums = fs::read_to_string(folder.path().join("pack/SHA256SUMS")).expect("the sums");
    assert_eq!(sums.lines().count(), 5);
    // what the installer looks for: 64 digits, two spaces and the name alone
    let own = format!("  {PROGRAM}-0.1.0-windows-x64.zip");
    let line = sums
        .lines()
        .find(|line| line.ends_with(&own))
        .expect("the line of Windows");
    assert_eq!(line.len(), 64 + own.len());

    let folder = archives();
    put(
        &folder,
        &format!("pack/{PROGRAM}-0.0.9-linux-x64.tar.gz"),
        "older",
    );
    assert!(
        !run("sums.sh", &["pack"], &folder).0,
        "two archives for one system"
    );
    fs::remove_file(
        folder
            .path()
            .join(format!("pack/{PROGRAM}-0.1.0-macos-x64.tar.gz")),
    )
    .expect("a file");
    let (passed, said) = run("sums.sh", &["pack"], &folder);
    assert!(
        !passed && said.contains("no single archive for linux-x64"),
        "{said}"
    );
    let folder = archives();
    put(
        &folder,
        &format!("pack/{PROGRAM}-0.1.0-linux-x64.tar.gz"),
        "",
    );
    assert!(!run("sums.sh", &["pack"], &folder).0, "an empty archive");
}

#[test]
fn a_release_is_only_ever_a_draft_and_made_once() {
    // answers for GitHub, and writes down what it was asked for
    let github = |view: &str| {
        let folder = archives();
        assert!(run("sums.sh", &["pack"], &folder).0);
        let text =
            format!("#!/bin/sh\ncase $2 in view) {view} ;; *) echo \"$*\" >> asked ;; esac\n");
        put(&folder, "bin/gh", &text);
        let program = fs::Permissions::from_mode(0o755);
        fs::set_permissions(folder.path().join("bin/gh"), program).expect("a program");
        folder
    };
    let asked = |folder: &TempDir| fs::read_to_string(folder.path().join("asked"));

    let folder = github("echo release not found; exit 1");
    let (passed, said) = run("draft.sh", &["v0.1.0", "pack"], &folder);
    assert!(passed, "{said}");
    let text = asked(&folder).expect("a release");
    assert!(
        text.starts_with("release create v0.1.0 --draft --verify-tag "),
        "{text}"
    );
    assert!(
        text.contains("pack/SHA256SUMS") && !text.contains("--prerelease"),
        "{text}"
    );
    assert!(run("draft.sh", &["v0.1.0-rc.1", "pack"], &folder).0);
    assert!(asked(&folder).expect("a release").contains("--prerelease"));

    // one that is there, a server that does not answer, and an archive that changed on the way
    for (view, words) in [
        ("echo v0.1.0", "already"),
        ("echo timeout; exit 1", "cannot tell whether"),
    ] {
        let folder = github(view);
        let (passed, said) = run("draft.sh", &["v0.1.0", "pack"], &folder);
        assert!(!passed && said.contains(words), "{said}");
        assert!(asked(&folder).is_err());
    }
    let folder = github("echo release not found; exit 1");
    put(
        &folder,
        &format!("pack/{PROGRAM}-0.1.0-linux-x64.tar.gz"),
        "changed",
    );
    assert!(!run("draft.sh", &["v0.1.0", "pack"], &folder).0);
    assert!(asked(&folder).is_err());
}
