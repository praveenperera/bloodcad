//! A program that exports and starts other programs meanwhile. Alone in its file, since the tests
//! of a file are threads of one program

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use feruscad::{Design, File, FilesIn, Leftovers, Part, Point3, Printer, Solid, mm, save};

/// Between its start and its own first step, another program has all open files of this one. A lock
/// that only goes away with the last of them would outlive the export
#[test]
fn an_export_never_waits_for_one_that_has_ended() {
    let folder = tempfile::tempdir().unwrap();
    let block = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
    let part = Part::new("block", &block).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    // to look at a folder locks it too
    let seen = tempfile::tempdir().unwrap();
    assert_eq!(design.files_in(seen.path()), Ok(FilesIn::Nothing));
    let is_over = AtomicBool::new(false);
    let start = Instant::now();
    let mut count = 0;
    let refused = thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while !is_over.load(Ordering::Relaxed) {
                    let started = Command::new(std::env::current_exe().unwrap())
                        .arg("--list")
                        .output();
                    assert!(started.unwrap().status.success());
                }
            });
        }
        let refused = loop {
            count += 1;
            let file = File::new("a", format!("{count}").into_bytes()).unwrap();
            // a panic in here would leave the other threads running
            let saved = design
                .files_in(seen.path())
                .and_then(|_| save(seen.path(), &[], Leftovers::Keep))
                .and_then(|_| save(folder.path(), &[file], Leftovers::Keep));
            match saved {
                Err(fault) => break Some(fault),
                Ok(_) if start.elapsed() > Duration::from_secs(5) => break None,
                Ok(_) => {}
            }
        };
        is_over.store(true, Ordering::Relaxed);
        refused
    });
    eprintln!("after {count} exports and {:?}", start.elapsed());
    assert_eq!(
        refused, None,
        "nobody else is in the folder, and still it is refused"
    );
}
