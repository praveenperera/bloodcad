//! Copies of a large value, in a process of its own: it looks at what the whole process takes at its highest

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use feruscad::Printer;
use feruscad_lang::diagnostic::Severity;
use feruscad_lang::source::Source;
use feruscad_lang::{Job, Limits, run};
use memory_stats::memory_stats;

const LIMIT: u64 = 300_000_000;

/// What a run can take above its limit by copies of some megabytes, on every system
const ABOVE: u64 = 30_000_000;

fn taken() -> u64 {
    memory_stats().expect("this system tells").physical_mem as u64
}

/// The code and the text of the only error of a run, and how many bytes the process took more than before at its highest
fn refused(build: &str) -> (&'static str, String, u64) {
    let source = Source::new(
        "example.fcad",
        format!("//! An example\n\nfn build() -> Result<Design> {{\n{build}\n}}\n"),
    );
    let before = taken();
    let ended = AtomicBool::new(false);
    thread::scope(|scope| {
        let highest = scope.spawn(|| {
            let mut highest = 0;
            while !ended.load(Ordering::Relaxed) {
                highest = highest.max(taken());
                thread::sleep(Duration::from_micros(200));
            }
            highest
        });
        let outcome = run(&Job {
            source: &source,
            sizes: &[],
            printer: Printer::unmeasured(),
            limits: Limits {
                memory: LIMIT,
                ..Limits::default()
            },
            read: &|_| unreachable!("the model names no file"),
        });
        ended.store(true, Ordering::Relaxed);
        let highest = highest.join().expect("it only looks");
        let mut errors = outcome.checked.problems.iter();
        let error = errors
            .find(|own| own.severity == Severity::Error)
            .expect("no such model gives a design");
        (
            error.code.text(),
            error.message.clone(),
            highest.saturating_sub(before),
        )
    })
}

#[test]
fn copies_of_a_large_value_stay_in_the_memory_of_a_run() {
    // this comes first, as what an earlier run freed would count as taken before it on some systems
    //
    // the SDK wants each of these for itself, all of them in one call. They would take more than 1 GB
    let (code, message, highest) = refused(
        "    let points = for i in 0..20000 { (i * 0.05mm, 0mm, if i % 2 == 0 { 0mm } else { 1mm }) }
    let zigzag = wire(points)?
    let _all = joined_wires(for _i in 0..500 { zigzag })?
    Err(fault(\"joined\"))",
    );
    println!("wires: {} MB", highest / 1_000_000);
    assert_eq!(
        (code, message.as_str()),
        (
            "too_much_memory",
            "the model takes more than 300 MB of memory"
        )
    );
    // each copy has about 2 MB, and the looks come closer together near the limit, so the time between two of them holds no more than a few
    assert!(highest < LIMIT + ABOVE, "{highest}");

    // all of them are one design, as nobody can change a value. As copies they would take 1.9 GB
    let (code, message, highest) = refused(
        "    let shape = box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?
    let a = part(\"a\", shape)?
    let b = part(\"b\", shape)?
    let needs = for i in 0..100000 { a.clearance(b, gap: 1mm, pulled: (i * 1mm, 0mm, 0mm))? }
    let large = design(parts: [a, b], fits: needs)?
    let all = for _i in 0..300 { large }
    Err(fault(\"there are {all.len()}\"))",
    );
    println!("designs: {} MB", highest / 1_000_000);
    assert_eq!((code, message.as_str()), ("refused", "there are 300"));
    assert!(highest < LIMIT, "{highest}");
}
