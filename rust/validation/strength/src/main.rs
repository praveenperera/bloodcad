//! `strength-judge`, which judges answers about the strength of parts

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use mimalloc::MiMalloc;
use strength_judge::Trouble;
use strength_judge::answer::{Answer, Word};
use strength_judge::ask::Ask;
use strength_judge::bench::{Bench, Limit, text_of, write};
use strength_judge::broke::{Broke, Lines, Rate, Role, SAFETY};
use strength_judge::expected::Expected;
use strength_judge::filament::Evidence;
use strength_judge::formulas::{ALL, Known as Body};
use strength_judge::jobs::side_by_side;
use strength_judge::judge::{Judged, Known, Version, judge};
use strength_judge::make::{part, turned};
use strength_judge::point::{Point, Turn, point};
use strength_judge::reference::{beside_inner, has_inner_edges, refine};
use strength_judge::report::report;
use strength_judge::rough::{Fault, Rough};
use strength_judge::rounded::Stored;
use strength_judge::surface::Surface;
use strength_judge::words::{digits, percent, short};

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// Judges answers about the strength of parts against CalculiX, formulas and bars that others broke
///
/// The exit status is 0 when nothing is wrong, 1 when something is, and 2 for a wrong command line
#[derive(Parser)]
#[command(version)]
struct Arguments {
    #[command(subcommand)]
    what: What,
}

/// What gmsh and CalculiX may use
#[derive(Args)]
struct Tools {
    /// Where their files lie
    #[arg(long, default_value = "out")]
    out: PathBuf,
    /// How many runs side by side
    #[arg(long, default_value_t = 2)]
    jobs: usize,
    /// Memory of one run, in GB
    #[arg(long, default_value_t = 2)]
    memory: u32,
    /// Cores of one run
    #[arg(long, default_value_t = 1)]
    cores: u32,
    /// Longest time of one program, in seconds
    #[arg(long, default_value_t = 900)]
    seconds: u32,
}

impl Tools {
    fn bench(&self) -> Result<Bench, Trouble> {
        let Self {
            memory,
            cores,
            seconds,
            ..
        } = *self;
        Bench::new(
            &self.out,
            Limit {
                memory,
                cores,
                seconds,
            },
        )
    }
}

#[derive(Subcommand)]
enum What {
    /// Judges the reference itself by bodies with a formula
    Formulas {
        /// Only those with these numbers
        numbers: Vec<usize>,
        #[command(flatten)]
        tools: Tools,
    },
    /// Finds the expected answers of cases that have none, or one of an older text
    Reference {
        /// The folders with the cases
        #[arg(required = true)]
        folders: Vec<PathBuf>,
        /// Only these cases, and also when they have an answer
        #[arg(long)]
        only: Vec<String>,
        /// Only look beside the inner edges of cases whose answer was found before anybody did
        #[arg(long)]
        beside_edges: bool,
        /// The largest mesh, in points. CalculiX needs up to 6 GB for 160,000, and a mesh that does not fit is not begun
        #[arg(long, default_value_t = 60_000)]
        points: usize,
        #[command(flatten)]
        tools: Tools,
    },
    /// Makes the STL file of each part of a folder that has a text in the language of gmsh and no file yet
    Make {
        /// The folder
        folder: PathBuf,
        #[command(flatten)]
        tools: Tools,
    },
    /// Writes a case a second time, lying another way in space
    Turn {
        /// The folder
        folder: PathBuf,
        /// The case
        name: String,
        /// The name of the new one
        new: String,
        /// The axis to turn around
        #[arg(num_args = 3, allow_negative_numbers = true)]
        axis: Vec<f64>,
        /// How far, in degrees
        #[arg(long)]
        by: f64,
    },
    /// Plants mistakes in a rough solver and shows whether the judge notices them
    Mistakes {
        /// The folder with the cases
        folder: PathBuf,
        /// The folder with the questions about filaments
        evidence: PathBuf,
        /// Only these cases
        #[arg(long)]
        only: Vec<String>,
        #[command(flatten)]
        tools: Tools,
    },
    /// Judges a folder with the answers of a solver, each as `NAME.answer`
    Judge {
        /// The folders with the cases and the questions
        #[arg(required = true)]
        folders: Vec<PathBuf>,
        /// Where the answers lie
        #[arg(long)]
        answers: PathBuf,
    },
    /// Shows what the rules would have said about bars that others broke, each at the load that broke it
    Broke {
        /// The folder with `broke.txt` and the shapes
        folder: PathBuf,
        /// Takes the pull from the answers of a solver to these shapes, each as `NAME@even.answer`, and not from the reference
        #[arg(long)]
        answers: Option<PathBuf>,
    },
    /// Shows the cases of folders and whether their answers belong to them
    List {
        /// The folders with the cases
        #[arg(required = true)]
        folders: Vec<PathBuf>,
    },
}

fn main() -> ExitCode {
    match run(Arguments::parse().what) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(trouble) => {
            eprintln!("{trouble}");
            ExitCode::FAILURE
        }
    }
}

fn run(what: What) -> Result<bool, Trouble> {
    match what {
        What::Formulas { numbers, tools } => formulas(&numbers, &tools),
        What::Reference {
            folders,
            only,
            beside_edges: true,
            tools,
            ..
        } => look_beside_edges(&folders, &only, &tools),
        What::Reference {
            folders,
            only,
            points,
            tools,
            ..
        } => reference(&folders, &only, points, &tools),
        What::Make { folder, tools } => make_parts(&folder, &tools),
        What::Turn {
            folder,
            name,
            new,
            axis,
            by,
        } => turn(&folder, &name, &new, point(axis[0], axis[1], axis[2]), by),
        What::Mistakes {
            folder,
            evidence,
            only,
            tools,
        } => mistakes(&folder, &evidence, &only, &tools),
        What::Judge { folders, answers } => judge_all(&folders, &answers),
        What::Broke { folder, answers } => broke(&folder, answers.as_deref()),
        What::List { folders } => list(&folders),
    }
}

/// Shows for each formula what the reference finds
fn formulas(numbers: &[usize], tools: &Tools) -> Result<bool, Trouble> {
    let bench = tools.bench()?;
    let asked = |i: &usize| numbers.is_empty() || numbers.contains(i);
    let one = |i: &usize| -> Result<bool, Trouble> {
        let (formula, name) = ALL[i - 1];
        let at = |grain: &str| bench.at(&format!("formula-{i}-{grain}"));
        let (rough, fine) = (
            formula.known(1.0, &at("rough"))?,
            formula.known(0.7, &at("fine"))?,
        );
        for (rough, fine) in rough.iter().zip(&fine) {
            println!(
                "{} {i}. {name}: {} {}, formula {}, off by {}, and {} on a mesh 1.4 times as coarse. Limit {}",
                if fine.is_right() { "ok  " } else { "FAIL" },
                fine.what,
                short(fine.got),
                short(fine.wanted),
                percent(fine.off()),
                percent(rough.off()),
                percent(fine.limit)
            );
        }
        Ok(fine.iter().all(Body::is_right))
    };
    let all: Vec<usize> = (1..=ALL.len()).filter(asked).collect();
    let mut is_right = true;
    for (i, answer) in all.iter().zip(side_by_side(tools.jobs, &all, one)) {
        is_right &= answer.unwrap_or_else(|trouble| {
            println!("FAIL {i}. {}: {trouble}", ALL[i - 1].1);
            false
        });
    }
    Ok(is_right)
}

/// The names of the files of a folder that end so
fn names(folder: &Path, end: &str) -> Result<Vec<String>, Trouble> {
    let own = |why| Trouble::File {
        path: folder.into(),
        why,
    };
    let mut out = vec![];
    for entry in std::fs::read_dir(folder).map_err(own)? {
        let path = entry.map_err(own)?.path();
        if path.extension().is_some_and(|own| own == end)
            && path.file_stem().is_some_and(|n| n != "broke")
        {
            out.extend(
                path.file_stem()
                    .map(|name| name.to_string_lossy().into_owned()),
            );
        }
    }
    out.sort();
    Ok(out)
}

fn reference(
    folders: &[PathBuf],
    only: &[String],
    points: usize,
    tools: &Tools,
) -> Result<bool, Trouble> {
    let bench = tools.bench()?;
    let mut all = vec![];
    for folder in folders {
        for name in names(folder, "txt")? {
            let own = Stored::read(folder, &name)?;
            if if only.is_empty() {
                own.expected.is_none()
            } else {
                only.contains(&name)
            } {
                all.push((folder, name, own));
            }
        }
    }
    let done = side_by_side(tools.jobs, &all, |(folder, name, own)| {
        eprintln!("{name}");
        let bench = bench.at(&format!("reference/{name}"));
        let found = refine(
            &Surface::read(&own.stl)?,
            &own.case,
            own.digest.clone(),
            &bench,
            points,
        )?;
        write(&folder.join(format!("{name}.expected")), found.text())
    });
    let mut is_done = true;
    for ((_, name, _), one) in all.iter().zip(done) {
        if let Err(trouble) = one {
            eprintln!("FAIL {name}: {trouble}");
            is_done = false;
        }
    }
    Ok(is_done)
}

/// Whether an answer was found before anybody looked beside the inner edges of its part
fn lacks_edges(own: &Stored, expected: &Expected) -> Result<bool, Trouble> {
    Ok(expected.beside_inner.is_none() && has_inner_edges(&Surface::read(&own.stl)?, &own.case)?)
}

fn look_beside_edges(folders: &[PathBuf], only: &[String], tools: &Tools) -> Result<bool, Trouble> {
    let bench = tools.bench()?;
    let mut all = vec![];
    for folder in folders {
        for name in names(folder, "txt")? {
            let own = Stored::read(folder, &name)?;
            if let Some(expected) = own.expected.clone()
                && (only.is_empty() || only.contains(&name))
                && lacks_edges(&own, &expected)?
            {
                all.push((folder, name, own, expected));
            }
        }
    }
    let done = side_by_side(tools.jobs, &all, |(folder, name, own, expected)| {
        let bench = bench.at(&format!("beside/{name}"));
        let found = beside_inner(&Surface::read(&own.stl)?, &own.case, &bench)?;
        eprintln!("{name}: {} +- {}", short(found.value), short(found.off));
        let whole = Expected {
            beside_inner: Some(found),
            ..expected.clone()
        };
        write(&folder.join(format!("{name}.expected")), whole.text())
    });
    let mut is_done = true;
    for ((_, name, ..), one) in all.iter().zip(done) {
        if let Err(trouble) = one {
            eprintln!("FAIL {name}: {trouble}");
            is_done = false;
        }
    }
    Ok(is_done)
}

fn broke(folder: &Path, answers: Option<&Path>) -> Result<bool, Trouble> {
    let rows = Broke::parse(&text_of(&folder.join("broke.txt"))?)?;
    // the kinds of bars in the order of the list, each with the rows that chose the rule apart from the others
    let mut kinds: BTreeMap<(Role, bool, Lines), Rate> = BTreeMap::new();
    let mut is_whole = true;
    for row in &rows {
        let shape = match &row.case {
            None => None,
            Some(name) => {
                let own = Stored::read_with_twin(folder, name)?;
                let s = Surface::read(&own.stl)?;
                Some((name, own, s))
            }
        };
        let known = match &shape {
            Some((name, own, s)) => {
                let Some(expected) = &own.expected else {
                    println!("MISSING {name}");
                    is_whole = false;
                    continue;
                };
                Some(Known::new(s, &own.case, expected))
            }
            None => None,
        };
        let each = match (&shape, answers) {
            (Some((name, own, _)), Some(answers)) => {
                let path = answers.join(format!("{name}@even.answer"));
                // no answer, or one without a number, is as missing as a reference that nobody found
                let answer = path.exists().then(|| text_of(&path)).transpose()?;
                let answer = answer.map(|text| Answer::parse(&text)).transpose()?;
                let most = answer.and_then(|one| one.numbers).and_then(|one| one.most);
                most.map(|most| row.by_answer(&own.case, most))
            }
            _ => row.for_each_newton(known.as_ref()),
        };
        let Some(each) = each else {
            println!(
                "MISSING the pull in {} {}",
                row.source,
                row.case.as_deref().unwrap_or("plain")
            );
            is_whole = false;
            continue;
        };
        let mut own = Rate::default();
        if own.add(row, each) {
            let kind = (row.role, known.is_some(), row.lines);
            kinds.entry(kind).or_default().add(row, each);
            println!(
                "{:?} {} {} {}: broke at {} times the careful end, by the least pull at {}",
                row.role,
                row.source,
                row.plastic,
                row.case.as_deref().unwrap_or("plain"),
                Rate::spread(&own.bore),
                Rate::spread(&own.at_least)
            );
        }
    }
    let mut wrong = 0;
    for ((role, has_shape, lines), rate) in &kinds {
        let safe = Rate::wrong(&rate.at_least, SAFETY);
        // the rows that chose a rule cannot prove it, and must not break it either
        wrong += safe;
        println!(
            "{role:?}, {}, lines {lines:?}: {} bars. Broke at an allowed load: {} without a safety, {} by the least pull, \
             {safe} with a safety of {}. Times the careful end: {}, by the least pull {}",
            if *has_shape {
                "with a notch or as a part"
            } else {
                "plain"
            },
            rate.bore.len(),
            Rate::wrong(&rate.bore, 1.0),
            Rate::wrong(&rate.at_least, 1.0),
            short(SAFETY),
            Rate::spread(&rate.bore),
            Rate::spread(&rate.at_least)
        );
    }
    Ok(is_whole && wrong == 0)
}

fn list(folders: &[PathBuf]) -> Result<bool, Trouble> {
    let mut is_whole = true;
    for folder in folders {
        for name in names(folder, "txt")? {
            let own = Stored::read_with_twin(folder, &name)?;
            let s = Surface::read(&own.stl)?;
            let patches = own.case.patches();
            let body = s.scored(&patches).facets(&patches)?;
            let sharp = body
                .lines(own.case.holds.len())?
                .sharp
                .iter()
                .filter(|yes| **yes)
                .count();
            let word = if own.expected.is_some() {
                "known  "
            } else {
                "MISSING"
            };
            is_whole &= own.expected.is_some();
            let truth = own.expected.as_ref().map_or(String::new(), |expected| {
                let known = Known::new(&s, &own.case, expected);
                let used = known.used();
                let floor = |one: Option<f64>, limit: f64| {
                    one.map_or("-".into(), |own| digits(own / limit, 2))
                };
                let limits = own.case.limits;
                format!(
                    ". {:?}: uses {} to {} of the limit, or {} if the lines of walls part like layers, and {} at inner edges that open the layers. The balance of forces alone takes {} along the layers and {} across",
                    known.truth(),
                    digits(used.least, 3),
                    digits(used.most, 3),
                    digits(used.most_at_walls, 3),
                    digits(used.most_at_inner, 3),
                    floor(known.floor.0, limits.along),
                    floor(known.floor.1, limits.across)
                )
            });
            println!(
                "{word} {name}: {} triangles, {} faces, {sharp} sharp lines, thinnest {} mm, {} mm3{truth}",
                s.corners.len(),
                body.faces.len(),
                short(s.thinnest()),
                short(s.volume())
            );
        }
    }
    Ok(is_whole)
}

fn make_parts(folder: &Path, tools: &Tools) -> Result<bool, Trouble> {
    let bench = tools.bench()?;
    let mut all = names(folder, "geo")?;
    all.retain(|name| !folder.join(format!("{name}.stl")).exists());
    let done = side_by_side(tools.jobs, &all, |name| {
        let geo = text_of(&folder.join(format!("{name}.geo")))?;
        let stl = part(&geo, &bench.at(&format!("make/{name}")))?;
        write(&folder.join(format!("{name}.stl")), stl)
    });
    done.into_iter().collect::<Result<Vec<()>, _>>()?;
    println!("{} parts made", all.len());
    Ok(true)
}

fn turn(folder: &Path, name: &str, new: &str, axis: Point, degrees: f64) -> Result<bool, Trouble> {
    let own = Stored::read(folder, name)?;
    if own.case.sharp.is_some() {
        let why = format!("{name} names a twin, which has to be turned with it");
        return Err(Trouble::Contradiction(why));
    }
    let file = format!("{new}.stl");
    let (stl, case) = turned(&own.stl, &own.case, Turn { axis, degrees }, &file)?;
    write(&folder.join(file), stl)?;
    write(&folder.join(format!("{new}.txt")), case.words())?;
    Ok(true)
}

/// Judges the answers to all cases of folders and to all questions about filaments
/// The names under which a case was asked. The case itself always counts, also without an answer
fn asked_as(answers: &Path, name: &str) -> Result<Vec<String>, Trouble> {
    let mut out: Vec<String> = names(answers, "answer")?;
    out.retain(|own| own.split_once('@').is_some_and(|(case, _)| case == name));
    out.insert(0, name.into());
    Ok(out)
}

fn judge_all(folders: &[PathBuf], answers: &Path) -> Result<bool, Trouble> {
    let answer = |name: &str| {
        let file = answers.join(format!("{name}.answer"));
        if !file.exists() {
            return Ok(Answer::only(Word::Broken, "there is no answer"));
        }
        // half an answer is none, and not the trouble of the judge
        let read = text_of(&file).and_then(|text| Answer::parse(&text));
        Ok(read.unwrap_or_else(|why| Answer::only(Word::Broken, &why.to_string())))
    };
    let (mut judged, mut asked, mut wrong, mut unknown) = (vec![], 0, 0, 0);
    for folder in folders {
        for name in names(folder, "txt")? {
            let own = Stored::read_with_twin(folder, &name)?;
            let Some(expected) = &own.expected else {
                println!("NOT JUDGED {name}: no expected answer belongs to it");
                unknown += 1;
                continue;
            };
            if lacks_edges(&own, expected)? {
                println!("NOT JUDGED {name}: nobody looked beside its inner edges");
                unknown += 1;
                continue;
            }
            let s = Surface::read(&own.stl)?;
            for full in asked_as(answers, &name)? {
                let Some((_, version)) = Version::of(&full) else {
                    return Err(Trouble::Unreadable(format!(
                        "{full} is no version of a case"
                    )));
                };
                let case = version.case(&own.case);
                let known = Known::new(&s, &case, expected);
                judged.push(judge(&full, &known, answer(&full)?));
            }
        }
        for name in names(folder, "ask")? {
            let ask = Ask::parse(&text_of(&folder.join(format!("{name}.ask")))?)?;
            let faults = ask.faults(&answer(&name)?);
            asked += 1;
            wrong += usize::from(!faults.is_empty());
            if !faults.is_empty() {
                println!(
                    "wrong  {name}: {}. The rule: {}",
                    faults.join("; "),
                    ask.because
                );
            }
        }
    }
    if !judged.is_empty() {
        print!("{}", report(&judged));
    }
    if unknown > 0 {
        println!("{unknown} cases are not judged, so nobody may accept the solver yet");
    }
    if asked > 0 {
        println!(
            "questions about filaments: {} of {asked} right",
            asked - wrong
        );
    }
    Ok(wrong == 0 && unknown == 0 && judged.iter().all(Judged::is_right))
}

/// A case that the rough solver answers, with all questions about filaments that take it
struct Trial {
    name: String,
    own: Stored,
    /// Whether the answer to the case itself is judged
    is_judged: bool,
    asks: Vec<(String, Ask)>,
}

/// Runs the rough solver without a mistake, which has to pass, and with each mistake, which has to be noticed somewhere
fn mistakes(
    folder: &Path,
    evidence: &Path,
    only: &[String],
    tools: &Tools,
) -> Result<bool, Trouble> {
    let bench = tools.bench()?;
    let mut trials: Vec<Trial> = vec![];
    for name in only {
        trials.push(Trial {
            name: name.clone(),
            own: Stored::read_with_twin(folder, name)?,
            is_judged: true,
            asks: vec![],
        });
    }
    for name in names(evidence, "ask")? {
        let ask = Ask::parse(&text_of(&evidence.join(format!("{name}.ask")))?)?;
        if let Some(own) = trials.iter_mut().find(|own| own.name == ask.case) {
            own.asks.push((name, ask));
        } else {
            trials.push(Trial {
                name: ask.case.clone(),
                own: Stored::read_with_twin(folder, &ask.case)?,
                is_judged: false,
                asks: vec![(name, ask)],
            });
        }
    }
    // each part is solved once as it is, and once more for each mistake that changes the part itself
    let mut runs: Vec<(Option<Fault>, &Trial)> = vec![];
    for trial in &trials {
        runs.push((None, trial));
        let more = Fault::ALL.into_iter().filter(|own| own.needs_own_mesh());
        runs.extend(
            more.filter(|_| trial.is_judged)
                .map(|own| (Some(own), trial)),
        );
    }
    let done = side_by_side(tools.jobs, &runs, |(fault, trial)| {
        noticed(trial, *fault, &bench)
    });
    let mut all: Vec<Noticed> = vec![];
    for one in done {
        all.extend(one?);
    }
    let mut is_right = true;
    for fault in std::iter::once(None).chain(Fault::ALL.into_iter().map(Some)) {
        let own: Vec<&Noticed> = all.iter().filter(|one| one.fault == fault).collect();
        let caught: Vec<&&Noticed> = own.iter().filter(|one| !one.wrong.is_empty()).collect();
        let is_fine = !own.is_empty() && caught.is_empty() == fault.is_none();
        is_right &= is_fine;
        println!(
            "{} {}: {} of {} answers are found wrong",
            if is_fine { "ok  " } else { "FAIL" },
            fault.map_or("no mistake", Fault::text),
            caught.len(),
            own.len()
        );
        for one in caught {
            println!("       {}: {}", one.name, one.wrong.join("; "));
        }
    }
    Ok(is_right)
}

/// What the judge finds wrong with one answer
struct Noticed {
    fault: Option<Fault>,
    name: String,
    wrong: Vec<String>,
}

fn noticed(trial: &Trial, planted: Option<Fault>, bench: &Bench) -> Result<Vec<Noticed>, Trouble> {
    let s = Surface::read(&trial.own.stl)?;
    let case = &trial.own.case;
    let bench = bench.at(&format!("mistakes/{planted:?}/{}", trial.name));
    let Some(rough) = Rough::solve(&s, case, planted, &bench)? else {
        return Ok(vec![]);
    };
    let mut faults = vec![planted];
    if planted.is_none() {
        let more = Fault::ALL.into_iter().filter(|own| !own.needs_own_mesh());
        faults.extend(more.map(Some));
    }
    let mut out = vec![];
    if trial.is_judged {
        let expected = trial.own.expected.as_ref().ok_or_else(|| {
            Trouble::Contradiction(format!("{} has no expected answer", trial.name))
        })?;
        let below = Known::new(&s, case, expected).used().just_below_average();
        let below = Version::Weaker((1000.0 * below).round() / 1000.0);
        let asked = faults.iter().flat_map(|own| match own {
            None => vec![(None, Version::AsItStands), (None, below)],
            Some(Fault::SureOfTheRise) => vec![(*own, below)],
            Some(_) => vec![(*own, Version::AsItStands)],
        });
        for (fault, version) in asked {
            if fault.is_some_and(Fault::is_about_evidence) {
                continue;
            }
            let (name, case) = (version.name(&trial.name), version.case(case));
            let known = Known::new(&s, &case, expected);
            let answer = rough.answer(&Evidence::of_case(&case), fault);
            let judged = judge(&name, &known, answer);
            out.push(Noticed {
                fault,
                name,
                wrong: judged.faults(),
            });
        }
    }
    for (name, ask) in &trial.asks {
        for fault in &faults {
            if !fault.is_none_or(Fault::is_about_evidence) {
                continue;
            }
            out.push(Noticed {
                fault: *fault,
                name: name.clone(),
                wrong: ask.faults(&rough.answer(&ask.evidence, *fault)),
            });
        }
    }
    Ok(out)
}
