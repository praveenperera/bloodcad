//! Random designs whose requirements have a known answer, from the text of a model to the files
//!
//! The parts are blocks in a row, so volumes, sizes and gaps are whole numbers that this file computes by itself

use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use color_eyre::eyre::{Result, bail, ensure};
use feruscad::{Budget, Exceptions, Limits as Bounds, Report, Subject, Verdict};
use feruscad_lang::Limits;
use feruscad_lang::source::Source;

use crate::cases::{outcome, told};
use crate::core::home;
use crate::random::Random;

/// A block that stands on the ground, in mm
struct Block {
    size: [i64; 3],
    /// Where it begins along x
    from: i64,
}

impl Block {
    fn volume(&self) -> i64 {
        self.size.iter().product()
    }
}

/// What a requirement or a fit has to come out as
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Wanted {
    id: String,
    limits: String,
    holds: bool,
}

/// A line of a model with its answer
struct Asked {
    text: String,
    wanted: Wanted,
}

struct Model {
    text: String,
    wanted: Vec<Wanted>,
}

fn blocks(random: &mut Random) -> Vec<Block> {
    let mut from = 0;
    (0..random.between(1, 4))
        .map(|_| {
            let size = [0; 3].map(|_| random.between(5, 20));
            let block = Block { size, from };
            from += size[0] + random.between(1, 4);
            block
        })
        .collect()
}

fn requirement(random: &mut Random, blocks: &[Block]) -> Asked {
    let at = random.below(blocks.len());
    let block = &blocks[at];
    let more = *random.one(&[-300, -1, 1, 300]);
    let part = format!("p{at}");
    let (text, id, limits, holds) = match random.below(4) {
        0 => {
            let more = more.max(1 - block.volume());
            let limit = block.volume() + more;
            let text = format!("volume_at_most({part}, {limit}mm3)?");
            (
                text,
                "volume-at-most",
                format!("at most {limit}mm3"),
                more > 0,
            )
        }
        1 => {
            // a limit has to be above zero
            let more = more.max(1 - block.volume());
            let limit = block.volume() + more;
            let text = format!("volume_at_least({part}, {limit}mm3)?");
            (
                text,
                "volume-at-least",
                format!("at least {limit}mm3"),
                more < 0,
            )
        }
        2 => {
            // 1 g/cm3 is 1 mg for each mm3, and 8 g/cm3 are exact in halves
            let limit = (block.volume() * 8 + more).max(1);
            let text = format!(
                "mass_at_most({part}, {}g, density: 8g/cm3)?",
                limit as f64 / 1e3
            );
            let holds = block.volume() * 8 < limit;
            (
                text,
                "mass-at-most",
                format!("at most {}g", limit as f64 / 1e3),
                holds,
            )
        }
        _ => {
            let less = random.below(4);
            // no two sides are as close, or else either of them can be the one that is named
            let mut room = [0, 1, 2].map(|at| block.size[at] + at as i64 + 1);
            if less < 3 {
                room[less] = block.size[less] - 1;
            }
            // the answer is about the side that is the farthest over, or the closest
            let worst = if less < 3 { less } else { 0 };
            let [x, y, z] = room;
            let text = format!("fits_in({part}, ({x}mm, {y}mm, {z}mm))?");
            (
                text,
                "size",
                format!("at most {}mm", room[worst]),
                less == 3,
            )
        }
    };
    Asked {
        text,
        wanted: Wanted {
            id: format!("{id}:{part}"),
            limits,
            holds,
        },
    }
}

fn fit(random: &mut Random, blocks: &[Block]) -> Asked {
    let at = random.below(blocks.len() - 1);
    let (a, b) = (&blocks[at], &blocks[at + 1]);
    let gap = b.from - a.from - a.size[0];
    let wish = random.between(1, 4);
    let end = |hundredths: i64| format!("{}mm", hundredths as f64 / 100.0);
    Asked {
        text: format!("clearance(p{at}, p{}, gap: {wish}mm)?", at + 1),
        wanted: Wanted {
            id: format!("clearance:p{at}+p{}", at + 1),
            limits: format!("{} to {}", end(wish * 100 - 2), end(wish * 100 + 2)),
            holds: gap == wish,
        },
    }
}

fn listed(asked: &[Asked]) -> String {
    let texts: Vec<&str> = asked.iter().map(|own| own.text.as_str()).collect();
    format!("[{}]", texts.join(", "))
}

/// Writes a model that hands its requirements on in one of several ways
fn model(random: &mut Random) -> Model {
    let blocks = blocks(random);
    let mut requirements: Vec<Asked> = Vec::new();
    for _ in 0..random.between(0, 6) {
        let ask = requirement(random, &blocks);
        if !requirements
            .iter()
            .any(|old| old.wanted.id == ask.wanted.id)
        {
            requirements.push(ask);
        }
    }
    let mut fits: Vec<Asked> = Vec::new();
    if blocks.len() > 1 {
        for _ in 0..random.between(0, 3) {
            let ask = fit(random, &blocks);
            if !fits.iter().any(|old| old.wanted.id == ask.wanted.id) {
                fits.push(ask);
            }
        }
    }
    let parameters: Vec<String> = (0..blocks.len()).map(|at| format!("p{at}: Part")).collect();
    let parameters = parameters.join(", ");
    let names: Vec<String> = (0..blocks.len()).map(|at| format!("p{at}")).collect();
    let names = names.join(", ");
    let mut text = String::from("//! Blocks in a row\n\n");
    let mut steps = String::new();
    for (at, block) in blocks.iter().enumerate() {
        let [w, d, h] = block.size;
        let half = |own: i64| own as f64 / 2.0;
        let middle = block.from as f64 + half(w);
        let _ = writeln!(
            steps,
            "    let p{at} = part(\"p{at}\", box(width: {w}mm, depth: {d}mm, height: {h}mm, center: ({middle}mm, 0mm, {}mm))?)?",
            half(h)
        );
    }
    let needs = listed(&requirements);
    let way = random.below(4);
    let needs = match way {
        // nothing says what an empty list under a name is a list of
        1 if requirements.is_empty() => needs,
        0 => needs,
        1 => {
            let _ = writeln!(steps, "    let needs = {needs}");
            "needs".into()
        }
        2 => {
            let _ = writeln!(
                text,
                "fn needs({parameters}) -> Result<List<Requirement>> {{\n    {needs}\n}}\n"
            );
            format!("needs({names})?")
        }
        _ => {
            let _ = writeln!(
                text,
                "struct Needs {{ all: List<Requirement> }}\n\nfn needs({parameters}) -> Result<Needs> {{\n    Needs(all: {needs})\n}}\n"
            );
            format!("(needs({names})?).all")
        }
    };
    let fits_text = listed(&fits);
    let _ = write!(
        text,
        "fn build() -> Result<Design> {{\n{steps}    design(parts: [{names}], fits: {fits_text}, requirements: {needs})\n}}\n"
    );
    Model {
        text,
        wanted: fits
            .into_iter()
            .chain(requirements)
            .map(|own| own.wanted)
            .collect(),
    }
}

/// The answers of a report about what the model asked for
fn found(report: &Report) -> Vec<Wanted> {
    let asked = [
        Subject::Clearance,
        Subject::VolumeAtMost,
        Subject::VolumeAtLeast,
        Subject::MassAtMost,
        Subject::Size,
    ];
    report
        .answers
        .iter()
        .filter(|answer| asked.contains(&answer.subject))
        .map(|answer| Wanted {
            id: answer.id(),
            limits: match answer.limits {
                None => "none".into(),
                Some(Bounds::AtLeast(low)) => format!("at least {low}"),
                Some(Bounds::AtMost(high)) => format!("at most {high}"),
                Some(Bounds::Between(low, high)) => format!("{low} to {high}"),
            },
            holds: answer.verdict == Verdict::Holds,
        })
        .collect()
}

/// What is wrong with one design, if anything is
fn wrong(
    random: &mut Random,
    model: &Model,
    folder: &Path,
    command: &Path,
) -> Result<Option<String>> {
    let source = Source::new("row.fcad", model.text.clone());
    let made = outcome(&source, &[], Limits::default());
    let Some(design) = made.design.clone() else {
        return Ok(Some(format!("no design: {:?}", told(&source, &made))));
    };
    let mut open: Vec<String> = Vec::new();
    for own in model.wanted.iter().filter(|own| !own.holds) {
        if !open.contains(&own.id) {
            open.push(own.id.clone());
        }
    }
    // all that is open, or one less, or a name that is about nothing
    let mut excepted = open.clone();
    let missing = random.below(3);
    if missing == 0 && !excepted.is_empty() {
        excepted.remove(random.below(open.len()));
    }
    let is_misnamed = missing == 1;
    if is_misnamed {
        excepted.push(
            (*random.one(&[
                "volume-at-most:p9",
                "volume-at-most",
                "p0",
                "volume-at-most:p0 ",
                "Volume-at-most:p0",
                "",
            ]))
            .into(),
        );
    }
    let is_free = !is_misnamed && open.iter().all(|id| excepted.contains(id));

    let judged = Budget::new().run(|| Ok(design.verify(&Exceptions::none())));
    let report = match judged {
        Ok(Ok(verified)) => {
            if !open.is_empty() {
                return Ok(Some("it counts as verified".into()));
            }
            verified.report().clone()
        }
        Ok(Err(refused)) => refused.report,
        Err(fault) => bail!("the checks ended: {fault}"),
    };
    let answers = found(&report);
    if answers != model.wanted {
        return Ok(Some(format!(
            "wanted {:#?}\nfound {answers:#?}",
            model.wanted
        )));
    }

    // the same through the command, up to the files
    let file = folder.join("row.fcad");
    let out = folder.join("out");
    std::fs::write(&file, &model.text)?;
    let _ = std::fs::remove_dir_all(&out);
    let mut run = Command::new(command);
    run.arg("export").arg(&file).arg("--out").arg(&out);
    for id in &excepted {
        run.arg(format!("--except={id}"));
    }
    let said = run.output()?;
    let has_files = out.is_dir();
    if said.status.success() != is_free || has_files != is_free {
        let text = String::from_utf8_lossy(&said.stdout);
        return Ok(Some(format!(
            "with the exceptions {excepted:?}: {}, files {has_files}, wanted {is_free}\n{text}",
            said.status
        )));
    }
    Ok(None)
}

/// Builds the product from the same workspace as this runner, including any planted faults
fn build_cli() -> Result<PathBuf> {
    let root = home().join("../../..");
    let target = std::env::current_exe()?.with_file_name("cli");
    let done = Command::new("cargo")
        .args([
            "build",
            "--locked",
            "-p",
            "feruscad-cli",
            "--bin",
            "feruscad",
        ])
        .arg("--target-dir")
        .arg(&target)
        .current_dir(root)
        .status()?;
    ensure!(done.success(), "the feruscad command does not build");
    Ok(target
        .join("debug")
        .join(format!("feruscad{}", std::env::consts::EXE_SUFFIX)))
}

/// Goes through many designs. Returns how many of them come out wrong
pub fn run(seeds: Range<u64>, show: bool) -> Result<usize> {
    let command = build_cli()?;
    let folder = tempfile::tempdir()?;
    let (mut bad, mut answers, mut open, mut all) = (0, 0, 0, 0);
    for seed in seeds {
        let mut random = Random::new(seed);
        let model = model(&mut random);
        if show {
            println!("{}", model.text);
        }
        all += 1;
        answers += model.wanted.len();
        open += model.wanted.iter().filter(|own| !own.holds).count();
        if let Some(problem) = wrong(&mut random, &model, folder.path(), &command)? {
            bad += 1;
            println!("seed {seed}: {problem}\n{}", model.text);
        }
    }
    println!("{all} designs with {answers} requirements, {open} of them open, {bad} bad");
    Ok(bad)
}
