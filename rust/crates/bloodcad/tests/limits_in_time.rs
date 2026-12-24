//! Budgets that end anywhere in a run. Whatever it was doing then, it says so, and never breaks off

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bloodcad::{
    Budget, Design, Exceptions, Fault, FaultCode, Part, Point3, Printer, Report, Solid, Verified,
    mm,
};
use tempfile::TempDir;

/// Two balls in one part or in two, where the one part comes apart
fn balls(parts: usize) -> Design {
    let ball = |x: f64| Solid::sphere(mm(1.5), Point3::new(mm(x), mm(0.0), mm(0.0))).unwrap();
    let parts = if parts == 1 {
        let both = ball(0.0).join(&ball(4.5)).unwrap();
        vec![Part::new("balls", &both).unwrap().with_pieces(2).unwrap()]
    } else {
        vec![
            Part::new("ball", &ball(0.0)).unwrap(),
            Part::new("other", &ball(4.5)).unwrap(),
        ]
    };
    Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap()
}

fn verified(design: Design) -> Verified {
    let found = design.clone().verify(&Exceptions::none());
    let Err(refused) = found else {
        return found.unwrap();
    };
    let open: Vec<String> = refused.report.open().map(|a| a.id()).collect();
    design.verify(&Exceptions::named(open)).unwrap()
}

fn report(design: &Design) -> Report {
    match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    }
}

/// The least time of a few runs. The first one is slower, as nothing is in memory yet
fn usual_time(mut run: impl FnMut()) -> Duration {
    let times = (0..3).map(|_| {
        let start = Instant::now();
        run();
        start.elapsed()
    });
    times.min().unwrap()
}

/// How many runs ended by their limit, of `count` budgets spread from nothing to a bit more than the
/// usual time. `look` gets what the others came to
fn ended<R>(count: u32, usual: Duration, run: impl Fn() -> R, look: impl Fn(R)) -> u32 {
    let budgets = (0..count).map(|i| Budget::new().time(usual * 5 * i / (4 * count)));
    let mut ended = 0;
    for budget in budgets {
        match budget.run(|| Ok::<R, Fault>(run())) {
            Ok(made) => look(made),
            Err(limit) => {
                assert_eq!(limit.code, FaultCode::OverBudget, "{limit}");
                assert!(
                    limit.reason.contains("the time of the budget is over"),
                    "{limit}"
                );
                ended += 1;
            }
        }
    }
    ended
}

/// Verifies a design under budgets that end anywhere
fn assert_verify_ends_with_the_limit(parts: usize) {
    let design = balls(parts);
    let whole = report(&design);
    let usual = usual_time(|| drop(report(&design)));
    let ended = ended(200, usual, || report(&design), |r| assert_eq!(r, whole));
    println!("{parts} parts: {ended} of 200 ended, with {usual:?} for a whole run");
    assert!(ended > 50, "{ended}");
}

#[test]
fn a_verify_of_one_part_whose_time_is_over_ends_with_the_limit_and_nothing_else() {
    assert_verify_ends_with_the_limit(1);
}

#[test]
fn a_verify_of_two_parts_whose_time_is_over_ends_with_the_limit_and_nothing_else() {
    assert_verify_ends_with_the_limit(2);
}

/// The files of a folder that a person or a slicer would open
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

/// A folder for one export. An export waits for the disk many times, which says nothing about budgets
fn in_memory() -> TempDir {
    let memory = tempfile::tempdir_in("/dev/shm");
    memory.or_else(|_| tempfile::tempdir()).unwrap()
}

/// Exports a design under budgets that end anywhere
fn assert_export_leaves_no_folder_that_looks_whole(parts: usize) {
    let verified = verified(balls(parts));
    let export = || {
        let folder = in_memory();
        let made = verified.export(folder.path());
        (folder, made)
    };
    let whole = {
        let (folder, made) = export();
        made.unwrap();
        files(folder.path())
    };
    let report = Path::new("report.json");
    assert!(whole.contains_key(report));
    let usual = usual_time(|| drop(export()));
    // the folder outlives the run, so that somebody can look into it
    let folder = RefCell::new(None);
    let run = || {
        let (own, made) = export();
        *folder.borrow_mut() = Some(own);
        made
    };
    let mut ended = 0;
    let count = 40;
    for i in 0..count {
        let budget = Budget::new().time(usual * 5 * i / (4 * count));
        let made = budget.run(run);
        let there = files(folder.borrow().as_ref().unwrap().path());
        // the report lists all others, so it comes after them
        assert!(there.is_empty() || there == whole, "{:?}", there.keys());
        match made {
            Ok(_) => assert!(there == whole),
            Err(limit) => {
                assert_eq!(limit.code, FaultCode::OverBudget, "{limit}");
                ended += 1;
            }
        }
    }
    println!("{parts} parts: {ended} of {count} ended, with {usual:?} for a whole export");
    assert!(ended > 10, "{ended}");
}

#[test]
fn an_export_of_one_part_whose_time_is_over_leaves_no_folder_that_looks_whole() {
    assert_export_leaves_no_folder_that_looks_whole(1);
}

#[test]
fn an_export_of_two_parts_whose_time_is_over_leaves_no_folder_that_looks_whole() {
    assert_export_leaves_no_folder_that_looks_whole(2);
}
