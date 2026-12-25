//! Runs a program with the second evaluator, and looks for programs that the product sees in another way

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use feruscad_language_reference::answer::{Case, Limits};
use feruscad_language_reference::compare::{Difference, Product, compare};
use feruscad_language_reference::generate::{Chance, Maker};
use feruscad_language_reference::host::Host;
use feruscad_language_reference::mistakes::{KINDS_OF, plant, shuffled};
use feruscad_language_reference::run::{self, Reach, Told, on_large_stack};
use feruscad_language_reference::show::HOLE;
use feruscad_language_reference::sources::{Found, all_in};
use feruscad_language_reference::{calls, decimals, designs, edges, faults, reduce};

const HELP: &str = "\
run FILE [NAME=VALUE]..                   what the second evaluator says about a program
write-numbers SEED                        a generated program about numbers, with the sizes of its caller
write SEED SIZE [KIND OF MISTAKE]         a generated program
models PRODUCT PATH..                     compares all programs in these files and folders
edges PRODUCT                             compares the programs at the ends of what is allowed
names PRODUCT                             the parameters that always need their names, for `names.txt`
calls PRODUCT [PART PARTS]                compares every call with its values named, without names and swapped
write-calls NAME                          the programs about the calls with this name
designs PRODUCT SEED COUNT                compares generated designs with their reports
limits PRODUCT SEED COUNT SIZE            compares what a run uses up, and where it ends with less
numbers PRODUCT SEED COUNT                compares how numbers and sizes of the caller are read
search PRODUCT SEED COUNT SIZE [mistakes] compares generated programs
reduce PRODUCT FILE [NAME=VALUE]..        makes a program with a difference smaller
ask PRODUCT FILE [NAME=VALUE]..               what the product says about a program
first COMMAND PRODUCT ..                  the same, but ends with the first difference
list COMMAND PRODUCT ..                   the same, with a line for each difference
plant FOLDER                              puts faults into a copy of the folder `rust`, see `faults.rs`
faults PRODUCT FROM TO                    which programs find these faults of such a copy

PRODUCT is the program that `cargo build` makes in the folder `production`";

/// Whether the first difference ends the command
static ONLY_FIRST: AtomicBool = AtomicBool::new(false);

/// Whether each difference gets a line, and no program is made smaller
static IN_LINES: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    on_large_stack(|| match go(&args) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    })
}

fn go(args: &[String]) -> std::io::Result<ExitCode> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let number = |own: &str| own.parse::<usize>().map_err(std::io::Error::other);
    match &words[..] {
        ["first", rest @ ..] if !rest.is_empty() => {
            ONLY_FIRST.store(true, Ordering::Relaxed);
            go(&args[1..])
        }
        ["list", rest @ ..] if !rest.is_empty() => {
            IN_LINES.store(true, Ordering::Relaxed);
            go(&args[1..])
        }
        ["run", file, sizes @ ..] => tell(file, sizes),
        ["write-numbers", seed] => {
            let case = decimals::program(number(seed)? as u64);
            print!("{}", case.text);
            for own in case.sizes {
                println!("// {own}");
            }
            Ok(ExitCode::SUCCESS)
        }
        ["write", seed, size, mistake @ ..] => {
            let seed = number(seed)? as u64;
            let text = Maker::program(seed, number(size)?);
            let text = match mistake.first() {
                Some(kind) => plant(&text, kind, &mut Chance::new(seed)).unwrap_or_default(),
                None => text,
            };
            print!("{text}");
            Ok(ExitCode::SUCCESS)
        }
        ["models", product, paths @ ..] => {
            let mut desk = Desk::new(product)?;
            for path in paths {
                for own in all_in(Path::new(path))? {
                    desk.look(&own, "the repository")?;
                }
            }
            Ok(desk.told())
        }
        ["edges", product] => {
            let mut desk = Desk::new(product)?;
            for own in edges::all() {
                desk.look(&own, "edges")?;
            }
            for (reading, own) in edges::open() {
                let verdict = match desk.difference(&own.case)?.1 {
                    Some(found) => format!("differs: {}", short(&found)),
                    None => "agrees now, so it can go to the others".into(),
                };
                println!("open, {reading}: {verdict}");
            }
            Ok(desk.told())
        }
        ["plant", folder] => {
            faults::plant(Path::new(folder))?;
            Ok(ExitCode::SUCCESS)
        }
        ["faults", product, from, to] => {
            let (from, to) = (number(from)?, number(to)?);
            faults::find(product, from as u32..=to as u32)?;
            Ok(ExitCode::SUCCESS)
        }
        ["names", product] => {
            let mut desk = Desk::new(product)?;
            let mut seen = std::collections::BTreeSet::new();
            for (what, case) in calls::nameless() {
                let answer = desk.product.ask(&case)?;
                let first = answer.problems.iter().find(|own| own.error);
                if first.is_some_and(|own| own.message.contains("always takes"))
                    && seen.insert(what.clone())
                {
                    println!("{what}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        ["write-calls", name] => {
            for (at, own) in calls::all().into_iter().enumerate() {
                if own.name.split(' ').next() == Some(*name) {
                    println!("// {at} {}\n{}", own.name, own.case.text);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        ["calls", product, rest @ ..] => {
            let (part, parts) = match rest {
                [part, parts] => (number(part)?, number(parts)?),
                _ => (0, 1),
            };
            let mut desk = Desk::new(product)?;
            for own in calls::all().into_iter().skip(part).step_by(parts) {
                desk.look(&own, "calls")?;
            }
            Ok(desk.told())
        }
        ["designs", product, seed, count] => {
            let mut desk = Desk::new(product)?;
            let (seed, count) = (number(seed)?, number(count)?);
            for at in seed..seed + count {
                let mut case = designs::design(at as u64, 1 + at % 3, at % 4, &desk.host);
                if at % 5 == 4 {
                    case.sizes.push("width=33mm".into());
                }
                let name = format!("seed {at} design");
                desk.look(&Found { name, case }, "design")?;
            }
            Ok(desk.told())
        }
        ["limits", product, seed, count, size] => {
            let mut desk = Desk::new(product)?;
            let (seed, count, size) = (number(seed)?, number(count)?, number(size)?);
            for at in seed..seed + count {
                let mut chance = Chance::new(at as u64 ^ 0x11a1);
                let case = Case {
                    text: Maker::program(at as u64, at % (size + 1)),
                    counted: true,
                    ..Case::default()
                };
                let told = run::ask(&case, &desk.host);
                let name = format!("seed {at} counted");
                let less = Case {
                    counted: false,
                    ..case.clone()
                };
                if at % 4 == 0 {
                    desk.look(&Found { name, case }, "counted")?;
                }
                if told.rough || !told.runs {
                    continue;
                }
                for (which, used) in told.used.into_iter().enumerate() {
                    let least = Some(chance.below(used as usize + 1) as u64);
                    let mut limits = Limits::default();
                    let (own, kind) = match which {
                        0 => (&mut limits.steps, "fewer steps"),
                        1 => (&mut limits.elements, "fewer elements"),
                        _ => (&mut limits.letters, "fewer letters"),
                    };
                    *own = least;
                    let case = Case {
                        limits,
                        ..less.clone()
                    };
                    let name = format!("seed {at} {kind} {least:?}");
                    desk.look(&Found { name, case }, kind)?;
                }
            }
            Ok(desk.told())
        }
        ["numbers", product, seed, count] => {
            let mut desk = Desk::new(product)?;
            let (seed, count) = (number(seed)?, number(count)?);
            for at in seed..seed + count {
                let case = decimals::program(at as u64);
                let kind = if case.sizes.is_empty() {
                    "defaults"
                } else {
                    "sizes of the caller"
                };
                let name = format!("seed {at} numbers");
                // the program again with each size at both ends, as a check at the ends of all ranges does it
                let ends = desk.ends(&case)?;
                desk.look(&Found { name, case }, kind)?;
                for case in ends {
                    let name = format!("seed {at} numbers at an end");
                    desk.look(&Found { name, case }, "both ends")?;
                }
            }
            Ok(desk.told())
        }
        ["search", product, seed, count, size, rest @ ..] => {
            let mut desk = Desk::new(product)?;
            let (seed, count, size) = (number(seed)?, number(count)?, number(size)?);
            for at in seed..seed + count {
                let mut chance = Chance::new(at as u64 ^ 0xabcd);
                let text = Maker::program(at as u64, at % (size + 1));
                let text = match at % 3 {
                    2 => shuffled(&text, &mut chance),
                    _ => text,
                };
                let (kind, text) = if rest.is_empty() {
                    (
                        ["generated", "in another order"][usize::from(at % 3 == 2)],
                        text,
                    )
                } else {
                    let kind = KINDS_OF[at % KINDS_OF.len()];
                    let Some(text) = plant(&text, kind, &mut chance) else {
                        continue;
                    };
                    (kind, text)
                };
                let sizes = match at % 4 {
                    1 => vec!["width=33mm".into()],
                    2 if text.contains("input count") => vec!["count=0".into()],
                    _ => Vec::new(),
                };
                let case = Case {
                    text,
                    sizes,
                    ..Case::default()
                };
                let name = format!("seed {at} {kind}");
                desk.look(&Found { name, case }, kind)?;
            }
            Ok(desk.told())
        }
        ["ask", product, file, sizes @ ..] => {
            let case = Case {
                text: std::fs::read_to_string(file)?,
                sizes: sizes.iter().map(|own| own.to_string()).collect(),
                counted: true,
                judged: true,
                ..Case::default()
            };
            let answer = Product::start(Path::new(product))?.ask(&case)?;
            print!("{}", answer.write());
            Ok(ExitCode::from(u8::from(!answer.made)))
        }
        ["reduce", product, file, sizes @ ..] => {
            let mut desk = Desk::new(product)?;
            let case = Case {
                text: std::fs::read_to_string(file)?,
                sizes: sizes.iter().map(|own| own.to_string()).collect(),
                ..Case::default()
            };
            let Some(first) = desk.difference(&case)?.1 else {
                println!("no difference");
                return Ok(ExitCode::SUCCESS);
            };
            println!("{}", desk.smaller(&case, &first)?);
            Ok(ExitCode::FAILURE)
        }
        _ => {
            println!("{HELP}");
            Ok(ExitCode::from(2))
        }
    }
}

/// Compares, counts, and keeps what differs
struct Desk {
    program: PathBuf,
    product: Product,
    host: Host,
    /// For each kind of program: all, refused by the check, run to the end, run up to a guess, different
    counts: BTreeMap<String, [usize; 5]>,
    /// The differences that have been told, by their kind and codes
    seen: BTreeMap<String, usize>,
    /// What reports have to say about limits: that they hold, do not hold, or that the formula is not close enough
    verdicts: [usize; 3],
    /// Differences that are decided, and wait for the product
    known: BTreeMap<String, usize>,
}

impl Desk {
    fn new(program: &str) -> std::io::Result<Self> {
        let program = PathBuf::from(program);
        Ok(Self {
            product: Product::start(&program)?,
            program,
            host: Host::new(),
            counts: BTreeMap::new(),
            seen: BTreeMap::new(),
            known: BTreeMap::new(),
            verdicts: [0; 3],
        })
    }

    fn difference(&mut self, case: &Case) -> std::io::Result<(Option<Told>, Option<Difference>)> {
        let answered = self.product.ask(case);
        let host = &self.host;
        let work = std::panic::AssertUnwindSafe(|| run::ask(case, host));
        let Ok(here) = std::panic::catch_unwind(work) else {
            let own = Difference {
                kind: "own crash",
                here: "a crash".into(),
                there: "an answer".into(),
            };
            return Ok((None, Some(own)));
        };
        let there = match answered {
            Ok(own) => own,
            Err(_) => {
                // it is gone, so the next program needs a new one
                self.product = Product::start(&self.program)?;
                let crash = Difference {
                    kind: "crash",
                    here: "no crash".into(),
                    there: "the process ended".into(),
                };
                return Ok((Some(here), Some(crash)));
            }
        };
        let found = compare(case, &here, &there);
        Ok((Some(here), found))
    }

    /// The case with each input at both ends of its range, in the letters of the product
    fn ends(&mut self, case: &Case) -> std::io::Result<Vec<Case>> {
        let answer = self.product.ask(case)?;
        if !answer.made {
            return Ok(Vec::new());
        }
        let ends = answer.written.iter().filter(|own| own.which == "end");
        let ends = ends.map(|own| {
            let start = format!("{}=", own.name);
            let mut case = case.clone();
            case.sizes.retain(|size| !size.starts_with(&start));
            case.sizes.push(start + &own.text);
            case
        });
        Ok(ends.collect())
    }

    fn look(&mut self, own: &Found, kind: &str) -> std::io::Result<()> {
        let (told, found) = self.difference(&own.case)?;
        for (_, verdict) in told.iter().flat_map(|own| &own.asked) {
            self.verdicts[*verdict as usize] += 1;
        }
        let counts = self.counts.entry(kind.into()).or_default();
        counts[0] += 1;
        match told {
            Some(own) if !own.runs => counts[1] += 1,
            Some(own) if own.reach == Reach::Stopped => counts[3] += 1,
            _ => counts[2] += 1,
        }
        let Some(found) = found else {
            return Ok(());
        };
        if found.kind == "known" || found.kind == "order" {
            let kind = if found.kind == "known" {
                found.here
            } else {
                short(&found)
            };
            *self.known.entry(kind).or_default() += 1;
            return Ok(());
        }
        counts[4] += 1;
        if IN_LINES.load(Ordering::Relaxed) {
            let all: usize = self.counts.values().map(|own| own[0]).sum();
            let line = format!("{all} {}: {found}", own.name).replace('\n', " ");
            println!("{line}");
            return Ok(());
        }
        if ONLY_FIRST.load(Ordering::Relaxed) {
            let all: usize = self.counts.values().map(|own| own[0]).sum();
            println!("program {all}, {kind}, {}: {}", own.name, short(&found));
            std::process::exit(1);
        }
        let key = short(&found);
        let seen = self.seen.entry(key).or_default();
        *seen += 1;
        if *seen > 1 {
            // small ones are told as they are, and one of the large ones is enough
            if kind == "edges" {
                println!("---- {}: {found}", own.name);
            }
            return Ok(());
        }
        let text = self.smaller(&own.case, &found)?;
        println!(
            "---- {}: {found}\n{}\n{text}",
            own.name,
            own.case.sizes.join(" ")
        );
        Ok(())
    }

    fn smaller(&mut self, case: &Case, first: &Difference) -> std::io::Result<String> {
        let wanted = short(first);
        let mut broken = None;
        let start = std::time::Instant::now();
        let text = reduce::smaller(&case.text, |text| {
            // a model that takes long to build is told as far as it got
            if start.elapsed().as_secs() >= 3 {
                return false;
            }
            let case = Case {
                text: text.into(),
                ..case.clone()
            };
            match self.difference(&case) {
                Ok((_, found)) => found.is_some_and(|own| short(&own) == wanted),
                Err(why) => {
                    broken = Some(why);
                    false
                }
            }
        });
        broken.map_or(Ok(text), Err)
    }

    fn told(&self) -> ExitCode {
        let mut same = true;
        println!(
            "programs: all, refused by the check, run to an end, run up to a guess, different"
        );
        for (kind, own) in &self.counts {
            println!("{kind:>16}: {own:?}");
            same &= own[4] == 0;
        }
        for (kind, count) in &self.seen {
            println!("{count:>6} {kind}");
        }
        if self.verdicts != [0; 3] {
            println!(
                "limits that hold, do not hold, or are too close: {:?}",
                self.verdicts
            );
        }
        for (what, count) in &self.known {
            println!("{count:>6} known: {what}");
        }
        ExitCode::from(u8::from(!same))
    }
}

/// The kind of a difference with the codes, by which two differences count as the same one
fn short(own: &Difference) -> String {
    if own.kind == "log" || own.kind == "parts" || own.kind == "warnings" {
        return own.kind.into();
    }
    let word = |own: &str| own.split(" at ").next().unwrap_or_default().to_string();
    format!("{}: {} / {}", own.kind, word(&own.here), word(&own.there))
}

/// Runs one program, and prints what it says
fn tell(file: &str, sizes: &[&str]) -> std::io::Result<ExitCode> {
    let case = Case {
        text: std::fs::read_to_string(file)?,
        sizes: sizes.iter().map(|own| own.to_string()).collect(),
        ..Case::default()
    };
    let told = run::ask(&case, &Host::new());
    for own in &told.answer.problems {
        let line = case.text[..own.start].matches('\n').count() + 1;
        let source = &case.text[own.start..own.end];
        let source = source.lines().next().unwrap_or_default();
        let kind = if own.error { "error" } else { "warning" };
        println!(
            "{file}:{line}: {kind} {} at `{source}`: {}",
            own.code, own.message
        );
    }
    for (_, _, line) in &told.answer.log {
        println!("log: {}", line.replace(HOLE, "?"));
    }
    for own in &told.answer.parts {
        println!(
            "part {}: {:?}, volume {:?}",
            own.name, own.bounds, own.volume
        );
    }
    for (id, verdict) in &told.asked {
        println!("asked {id}: {verdict:?}");
    }
    println!("{:?}, used {:?}", told.reach, told.used);
    Ok(ExitCode::from(u8::from(!told.answer.made)))
}
