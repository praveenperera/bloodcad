//! A program that is killed while it exports. Alone in its file, since the tests of a file are
//! threads of one program, and a new program has the open files of all of them for a moment

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use bloodcad::{Design, Exceptions, Part, Point3, Printer, Solid, Verified, mm};

/// Tells the program that it is the one to be killed, and the folder that it writes into
const DIES_IN: &str = "BLOODCAD_DIES_IN";

/// Eight blocks of a size, apart from each other
fn blocks(size: f64) -> Verified {
    let part = |i: usize| {
        let at = Point3::new(mm(40.0 * i as f64), mm(0.0), mm(0.0));
        let solid = Solid::block(mm(size), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
        Part::new(&format!("block-{i}"), &solid)
            .unwrap()
            .with_place(at)
            .unwrap()
    };
    let design = Design::new(
        &Printer::unmeasured(),
        (0..8).map(part).collect(),
        vec![],
        vec![],
    );
    design.unwrap().verify(&Exceptions::none()).unwrap()
}

/// The files that a person or a slicer would open, by their paths
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for file in fs::read_dir(next).unwrap() {
            let path = file.unwrap().path();
            let inner = path.strip_prefix(folder).unwrap().to_owned();
            if inner.starts_with(".print-staging") || inner == Path::new(".print-files.json") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                all.insert(inner, fs::read(&path).unwrap());
            }
        }
    }
    all
}

/// Exports the longer blocks once somebody says so
fn be_killed(folder: &Path) {
    let next = blocks(11.0);
    println!("\nready");
    std::io::stdin().read_line(&mut String::new()).unwrap();
    next.export(folder).unwrap();
    println!("\ndone");
    // until it is killed
    thread::sleep(Duration::from_secs(60));
}

#[test]
fn after_a_real_kill_every_file_is_whole_and_the_next_export_works() {
    if let Some(folder) = std::env::var_os(DIES_IN) {
        return be_killed(Path::new(&folder));
    }
    let (first, next) = (blocks(10.0), blocks(11.0));
    let folder = tempfile::tempdir().unwrap();
    let whole = |of: &Verified| {
        of.export(folder.path()).unwrap();
        files(folder.path())
    };
    // the parts of the second one keep to the places of the first, and the first one then to
    // those of the second
    let (old, new, back) = (whole(&first), whole(&next), whole(&first));
    let mut memory = PathBuf::from("/dev/shm");
    if tempfile::tempfile_in(&memory).is_err() {
        memory = std::env::temp_dir();
    }
    let (mut in_the_middle, mut mixed) = (0, 0);
    for round in 0..60 {
        let place = if round % 2 == 0 {
            std::env::temp_dir()
        } else {
            memory.clone()
        };
        let folder = tempfile::tempdir_in(place).unwrap();
        first.export(folder.path()).unwrap();
        let mut other = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "after_a_real_kill_every_file_is_whole_and_the_next_export_works",
            ])
            .arg("--nocapture")
            .env(DIES_IN, folder.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(other.stdout.take().unwrap()).lines();
        assert!(said.any(|line| line.unwrap() == "ready"));
        other.stdin.take().unwrap().write_all(b"\n").unwrap();
        // a little later in each round after the first step, so that the kills fall on many of them
        let staging = folder.path().join(".print-staging");
        let report = Path::new("report.json");
        // it can also be through before anybody looks
        while !staging.exists() && fs::read(folder.path().join(report)).unwrap() == old[report] {
            std::hint::spin_loop();
        }
        thread::sleep(Duration::from_micros(20 * round));
        other.kill().unwrap();
        other.wait().unwrap();

        let there = files(folder.path());
        assert!(there.keys().eq(old.keys()));
        let is_new = |(path, bytes): (&PathBuf, &Vec<u8>)| {
            assert!(
                *bytes == old[path] || *bytes == new[path],
                "{} is half",
                path.display()
            );
            *bytes == new[path] && new[path] != old[path]
        };
        let count = there.iter().filter(|&file| is_new(file)).count();
        in_the_middle += usize::from(staging.exists());
        mixed += usize::from(count > 0 && there != new);

        // the lock is gone with the program, and nothing in the folder is taken for foreign
        first.export(folder.path()).unwrap();
        let again = files(folder.path());
        assert!(again == old || again == back);
        assert!(!staging.exists());
    }
    println!(
        "{in_the_middle} of 60 kills came in the middle of an export, and {mixed} left files of both"
    );
    assert!(in_the_middle > 0);
}
