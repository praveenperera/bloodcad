//! Work that ends before it is done: a build and its checks, after every length of time
//!
//! A run that ends has to say so. It may not panic, call something verified, or give another design than the whole run

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook, take_hook};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bloodcad::{Budget, Design, Exceptions};
use bloodcad_lang::Limits;
use bloodcad_lang::source::Source;
use color_eyre::eyre::{Result, bail};

use crate::cases::{Case, outcome, read_all};

/// Where the panics of all threads were, with how many there were at each place
static PANICS: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

/// What came of work with an end, in words that are the same for the same end
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Ended {
    /// It says that a limit is reached
    Stopped,
    /// The words of what it gave, or of another error
    Made(String),
    Crashed,
}

fn built(source: &Source, case: &Case, time: Duration) -> (Ended, Option<Design>) {
    let limits = Limits {
        time,
        ..case.limits
    };
    let made = RefCell::new(None);
    let work = || *made.borrow_mut() = Some(outcome(source, &case.sizes, limits));
    if catch_unwind(AssertUnwindSafe(work)).is_err() {
        return (Ended::Crashed, None);
    }
    let Some(outcome) = made.take() else {
        return (Ended::Crashed, None);
    };
    if let Some(design) = outcome.design {
        return (Ended::Made(design.digest().to_string()), Some(design));
    }
    let codes = outcome.checked.problems.iter().filter(|own| own.is_error());
    let codes: Vec<(String, String, String)> = codes
        .map(|own| {
            (
                own.code_text().into(),
                own.message.clone(),
                own.render(source),
            )
        })
        .collect();
    // the clock of the geometry and the one of the language are two, and each has words of its own
    let is_time = |(code, message, _): &(String, String, String)| {
        code == "budget" || (code == "too_many_steps" && is_lang_time_limit(message))
    };
    if codes.iter().any(is_time) {
        return (Ended::Stopped, None);
    }
    (
        Ended::Made(codes.into_iter().map(|(_, _, text)| text).collect()),
        None,
    )
}

/// Matches the language clock timeout message for any whole number of seconds
fn is_lang_time_limit(message: &str) -> bool {
    let Some(secs) = message
        .strip_prefix("the model takes more than ")
        .and_then(|rest| rest.strip_suffix(" s"))
    else {
        return false;
    };
    !secs.is_empty() && secs.bytes().all(|b| b.is_ascii_digit())
}

fn judged(design: &Design, time: Duration) -> Ended {
    let budget = Budget::new().time(time);
    let work = || budget.run(|| Ok(design.clone().verify(&Exceptions::none())));
    match catch_unwind(AssertUnwindSafe(work)) {
        Err(_) => Ended::Crashed,
        Ok(Err(_)) => Ended::Stopped,
        Ok(Ok(Err(refused))) => Ended::Made(format!("refused\n{}", refused.report)),
        Ok(Ok(Ok(verified))) => Ended::Made(format!("verified\n{}", verified.report())),
    }
}

/// Does the work with lengths of time between none and what the whole of it takes. Returns how many ends are wrong
fn sweep(
    name: &str,
    whole: &Ended,
    usual: Duration,
    count: u32,
    longest: Duration,
    work: impl Fn(Duration) -> Ended,
) -> usize {
    let start = Instant::now();
    let mut ends: BTreeMap<Ended, usize> = BTreeMap::new();
    let mut runs = 0;
    // a step that has no divisor in common with the count comes to each time once, all over the range from the first runs on
    for own in 0..count {
        if start.elapsed() > longest {
            break;
        }
        let at = (u64::from(own) * 7919 + 1) % u64::from(count);
        *ends
            .entry(work(usual.mul_f64(at as f64 * 1.05 / f64::from(count))))
            .or_default() += 1;
        runs += 1;
    }
    let stopped = ends.remove(&Ended::Stopped).unwrap_or_default();
    let done = ends.remove(whole).unwrap_or_default();
    let wrong: usize = ends.values().sum();
    println!(
        "{name}: {runs} runs up to {usual:.1?}, {stopped} stopped, {done} done, {wrong} wrong"
    );
    for (end, count) in ends {
        let text = format!("{end:?}");
        println!("  {count} {}", text.chars().take(300).collect::<String>());
    }
    let mut panics = PANICS.lock().unwrap_or_else(|own| own.into_inner());
    for (place, count) in std::mem::take(&mut *panics) {
        println!("  {count} panics: {place}");
    }
    wrong
}

/// The shortest of three runs, so that a slow start does not leave the end of the range out
fn usual(work: impl Fn()) -> Duration {
    let time = |_| {
        let start = Instant::now();
        work();
        start.elapsed()
    };
    (0..3).map(time).min().unwrap_or_default()
}

/// Ends the build and the checks of each model after `count` lengths of time. Returns how many ends are wrong
pub fn run(files: &[PathBuf], count: u32, longest: Duration) -> Result<usize> {
    let before = take_hook();
    set_hook(Box::new(|info| {
        let text = info.to_string().replace('\n', " ");
        let mut panics = PANICS.lock().unwrap_or_else(|own| own.into_inner());
        *panics.entry(text).or_default() += 1;
    }));
    let no_end = Duration::from_secs(600);
    let mut bad = 0;
    let mut designs = 0;
    for case in read_all(files)? {
        let source = Source::new(case.name.clone(), case.text.clone());
        let (whole, Some(design)) = built(&source, &case, no_end) else {
            println!("{}: makes no design", case.name);
            continue;
        };
        designs += 1;
        // the text is checked before the time of the build begins, so the longest ones are done
        let time = usual(|| drop(built(&source, &case, no_end)));
        bad += sweep(
            &format!("{} build", case.name),
            &whole,
            time,
            count,
            longest,
            |time| built(&source, &case, time).0,
        );
        let whole = judged(&design, no_end);
        let time = usual(|| drop(judged(&design, no_end)));
        bad += sweep(
            &format!("{} checks", case.name),
            &whole,
            time,
            count,
            longest,
            |time| judged(&design, time),
        );
    }
    set_hook(before);
    if designs == 0 {
        bail!("no model in these files makes a design");
    }
    println!("{designs} designs, {bad} wrong ends");
    Ok(bad)
}

#[cfg(test)]
mod tests {
    use super::is_lang_time_limit;

    #[test]
    fn lang_time_limit_matches_any_seconds() {
        assert!(is_lang_time_limit("the model takes more than 0 s"));
        assert!(is_lang_time_limit("the model takes more than 1 s"));
        assert!(is_lang_time_limit("the model takes more than 120 s"));
        assert!(!is_lang_time_limit(
            "the model takes more than 2000000 steps"
        ));
        assert!(!is_lang_time_limit("the model takes more than 1 second"));
        assert!(!is_lang_time_limit("the model takes more than s"));
        assert!(!is_lang_time_limit("the model takes more than 5 ms"));
        assert!(!is_lang_time_limit("too many steps"));
    }
}
