//! Runs on real threads, as the model in `proofs/models/budget` has them
//!
//! With `BLOODCAD_STEP_LOGS` the steps go into lists for WarpSpec. Without it these are tests like
//! any other

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::map_all;
use crate::budget::{Budget, Limit, check_budget, check_triangles};

/// The pieces of the runs of the model, each of which begins with the name of its run
const PIECES: [&str; 6] = ["a1", "a2", "b1", "b2", "c1", "c2"];
const RUNS: [&str; 3] = ["a", "b", "c"];

/// The most triangles of a solid in each run. The run `c` is inside of `a`, whose limit is smaller
const MOST: [usize; 3] = [100, 100, 1000];

/// What one of the pieces does besides asking
#[derive(Clone, Copy, Debug)]
enum Twist {
    None,
    /// Asks this run to stop before it asks its own budget
    Stops(&'static str),
    /// Has a solid that is too large for this run
    TooLarge(&'static str),
}

/// What the threads do and hear, in an order that all of them agree on
struct Seen {
    lines: Vec<String>,
    told: BTreeMap<&'static str, &'static str>,
    heard: BTreeMap<&'static str, &'static str>,
    given: BTreeMap<&'static str, Vec<&'static str>>,
    stopped: BTreeMap<&'static str, bool>,
    /// Whether each caller has no limit any more after its run
    is_free: bool,
}

impl Seen {
    fn new(late: Option<&'static str>) -> Self {
        let mut seen = Self {
            lines: Vec::new(),
            told: PIECES.map(|p| (p, "")).into(),
            heard: RUNS.map(|r| (r, "")).into(),
            given: RUNS
                .map(|r| (r, Vec::from_iter((late == Some(r)).then_some("time"))))
                .into(),
            stopped: RUNS.map(|r| (r, false)).into(),
            is_free: true,
        };
        seen.write_down("Again");
        seen
    }

    /// The kernel has no library for JSON, and only an action has quotes of its own
    fn write_down(&mut self, action: &str) {
        let action = action.replace('"', "\\\"");
        let text = |all: &BTreeMap<&str, &str>| {
            let fields = all
                .iter()
                .map(|(name, value)| format!("\"{name}\":\"{value}\""));
            fields.collect::<Vec<_>>().join(",")
        };
        let given = self.given.iter().map(|(name, all)| {
            let all: Vec<String> = all.iter().map(|l| format!("\"{l}\"")).collect();
            format!("\"{name}\":{{\"#set\":[{}]}}", all.join(","))
        });
        let stopped = self
            .stopped
            .iter()
            .map(|(name, is)| format!("\"{name}\":{is}"));
        self.lines.push(format!(
            "{{\"action\":\"{action}\",\"state\":{{\"told\":{{{}}},\"heard\":{{{}}},\"given\":{{{}}},\"isStop\":{{{}}}}}}}",
            text(&self.told),
            text(&self.heard),
            given.collect::<Vec<_>>().join(","),
            stopped.collect::<Vec<_>>().join(","),
        ));
    }
}

/// Three runs on the same threads
struct Scene {
    seen: Mutex<Seen>,
    flags: [Arc<AtomicBool>; 3],
    /// The runs without any time
    late: Option<&'static str>,
    twist: (&'static str, Twist),
    /// Moves the threads against each other a little
    shake: usize,
}

fn at(run: &str) -> usize {
    RUNS.iter().position(|&r| r == run).unwrap()
}

/// A run and the one around it
fn around(run: &str) -> &[&'static str] {
    match run {
        "a" => &["a"],
        "b" => &["b"],
        _ => &["c", "a"],
    }
}

impl Scene {
    fn budget(&self, run: &'static str) -> Budget {
        Budget {
            time: (self.late == Some(run)).then_some(Duration::ZERO),
            triangles: Some(MOST[at(run)]),
            stop: Some(self.flags[at(run)].clone()),
        }
    }

    fn write(&self, action: &str, change: impl FnOnce(&mut Seen)) {
        let mut seen = self.seen.lock().unwrap();
        change(&mut seen);
        seen.write_down(action);
    }

    fn run(&self, run: &'static str) {
        let pieces: Vec<&'static str> = PIECES.into_iter().filter(|p| p.starts_with(run)).collect();
        let made = self.budget(run).run(|| {
            // hides that some piece was refused, so that only the budget can tell
            let _ = map_all(&pieces, |&piece| self.piece(run, piece));
        });
        let word = match made {
            Ok(()) => "ok",
            Err(Limit::Time) => "time",
            Err(Limit::Triangles) => "triangles",
            Err(Limit::Stopped) => "stopped",
        };
        self.write(&format!("Said(\"{run}\")"), |seen| {
            seen.heard.insert(run, word);
        });
    }

    fn piece(&self, run: &'static str, piece: &'static str) {
        self.write(&format!("Body(\"{piece}\")"), |seen| {
            seen.told.insert(piece, "on");
        });
        for _ in 0..self.shake * (1 + piece.len() + at(run)) {
            thread::yield_now();
        }
        let twist = if self.twist.0 == piece {
            self.twist.1
        } else {
            Twist::None
        };
        if let Twist::Stops(other) = twist {
            self.write(&format!("Stop(\"{other}\")"), |seen| {
                self.flags[at(other)].store(true, Ordering::Relaxed);
                seen.stopped.insert(other, true);
                seen.given.get_mut(other).unwrap().push("stopped");
            });
        }
        let mut is_good = true;
        if piece == "a1" {
            self.run("c");
        } else {
            self.write(&format!("Heard(\"{piece}\")"), |seen| {
                is_good = check_budget().is_ok();
                seen.told
                    .insert(piece, if is_good { "good" } else { "refused" });
            });
        }
        self.write(&format!("Size(\"{piece}\")"), |seen| {
            if !is_good {
                seen.told.insert(piece, "cut");
                return;
            }
            let count = match twist {
                Twist::TooLarge(run) => MOST[at(run)] + 1,
                _ => 1,
            };
            let is_small = check_triangles(count).is_ok();
            // a solid can be too large for the run of this piece and for the one around that
            for &run in around(run) {
                if count > MOST[at(run)] {
                    seen.given.get_mut(run).unwrap().push("triangles");
                }
            }
            seen.told
                .insert(piece, if is_small { "whole" } else { "cut" });
        });
    }
}

/// Lets the three runs happen, and gives what was seen
fn happen(twist: (&'static str, Twist), late: Option<&'static str>, shake: usize) -> Seen {
    let scene = Scene {
        seen: Mutex::new(Seen::new(late)),
        flags: [(); 3].map(|()| Arc::default()),
        late,
        twist,
        shake,
    };
    // each run counts for its caller, and the pieces go to threads that both callers share
    thread::scope(|scope| {
        for run in ["a", "b"] {
            let scene = &scene;
            scope.spawn(move || {
                scene.run(run);
                let is_free = check_triangles(usize::MAX).is_ok();
                scene.seen.lock().unwrap().is_free &= is_free;
            });
        }
    });
    scene.seen.into_inner().unwrap()
}

/// Writes what was seen into lists of a kind, if somebody asked for it
fn keep(kind: &str, all: &[Seen]) {
    let Some(folder) = std::env::var_os("BLOODCAD_STEP_LOGS") else {
        return;
    };
    // so few in each that no list takes long to compare
    for (number, all) in all.chunks(20).enumerate() {
        let mut text = String::new();
        for (round, seen) in all.iter().enumerate() {
            let numbered = format!("{{\"round\":{round},\"told\"");
            let mut first = seen.lines[0].replacen("{\"told\"", &numbered, 1);
            if round == 0 {
                // a list starts with something that is there and not with something that happens
                first = first.replacen("\"action\":\"Again\",", "", 1);
            }
            for line in [&first].into_iter().chain(&seen.lines[1..]) {
                text.push_str(line);
                text.push('\n');
            }
        }
        let path = Path::new(&folder).join(format!("{kind}-runs-{number}.jsonl"));
        fs::write(path, text).unwrap();
    }
}

/// A run that says that all is well has all of its pieces, and another one says why not
fn check(seen: &Seen, name: &str) {
    assert!(seen.is_free, "{name}");
    for run in RUNS {
        let mut pieces = PIECES.iter().filter(|p| p.starts_with(run));
        let is_whole = pieces.all(|p| seen.told[p] == "whole");
        let is_told = |limit: &str| around(run).iter().any(|r| seen.given[r].contains(&limit));
        match seen.heard[run] {
            "ok" => assert!(is_whole, "{name}: {run}"),
            "time" => {}
            "" => assert_eq!((run, seen.told["a1"]), ("c", ""), "{name}"),
            limit => assert!(is_told(limit), "{name}: {run} has {limit}"),
        }
    }
}

#[test]
fn a_run_on_shared_threads_is_whole_or_tells_a_limit_of_its_own() {
    let twists = [
        ("a1", Twist::None),
        ("a2", Twist::Stops("a")),
        ("b1", Twist::Stops("b")),
        ("c1", Twist::Stops("c")),
        ("c2", Twist::Stops("a")),
        ("a2", Twist::TooLarge("a")),
        ("b2", Twist::TooLarge("b")),
        ("c1", Twist::TooLarge("c")),
        ("c2", Twist::TooLarge("a")),
    ];
    let mut all = Vec::new();
    let mut heard = BTreeMap::<_, usize>::new();
    for shake in 0..6 {
        for twist in twists {
            all.push(happen(twist, None, shake));
        }
    }
    keep("flags", &all);
    for (seen, twist) in all.iter().zip(twists.iter().cycle()) {
        check(seen, &format!("{twist:?}"));
        for (&run, &word) in &seen.heard {
            *heard.entry((run, word)).or_default() += 1;
        }
    }
    for run in RUNS {
        for word in ["ok", "stopped", "triangles"] {
            assert!(heard.contains_key(&(run, word)), "{run} {word}: {heard:?}");
        }
    }
}

#[test]
fn a_run_without_time_ends_by_itself_and_leaves_the_others_alone() {
    let mut all = Vec::new();
    for shake in 0..6 {
        for late in RUNS {
            all.push(happen(("a1", Twist::None), Some(late), shake));
        }
    }
    keep("clock", &all);
    for (seen, late) in all.iter().zip(RUNS.into_iter().cycle()) {
        check(seen, late);
        assert_eq!(seen.heard[late], "time");
        for run in ["a", "b"].into_iter().filter(|&run| run != late) {
            assert_eq!(seen.heard[run], "ok", "{run} beside {late}");
        }
    }
}

// the inner budget hears of the solid and the outer one does not, so only the inner run is refused
#[test]
#[should_panic(expected = "left: Ok(())")]
fn a_solid_that_is_too_large_for_two_budgets_ends_both_runs() {
    let [small, large] = [10, 100].map(|most| Budget {
        triangles: Some(most),
        ..Budget::default()
    });
    let made = small.run(|| {
        let inner = large.run(|| check_triangles(101).is_ok());
        assert_eq!(inner, Err(Limit::Triangles));
    });
    assert_eq!(made, Err(Limit::Triangles));
}
