//! A program that exports and starts other programs meanwhile. Alone in its file, since the tests
//! of a file are threads of one program

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use bloodcad::{FaultCode, File, Leftovers, save};

/// Between its start and its own first step, another program has all open files of this one, and so
/// the lock of an export that has ended. Once an export gives its lock back by itself, the test
/// fails, and the line with the panic goes
#[test]
#[should_panic(expected = "the export before has ended, and still this one is refused")]
fn an_export_never_waits_for_one_that_has_ended() {
    let folder = tempfile::tempdir().unwrap();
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
            match save(folder.path(), &[file], Leftovers::Keep) {
                Err(fault) if fault.code == FaultCode::Busy => break Some(fault),
                Err(fault) => panic!("{fault}"),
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
        "the export before has ended, and still this one is refused"
    );
}
