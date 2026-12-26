//! `strength-asker`, which asks FerusCAD the questions of `strength-judge` and writes its answers down
//!
//! It uses only what every user of the strength crate can use. A question that a user cannot put is listed and not
//! asked, and never changed into another one

mod random;

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use clap::Parser;
use feruscad_filaments::Filament as Product;
use feruscad_files::{FileUnit, read_stl};
use feruscad_kernel::{Direction, Solid, V3, v3};
use feruscad_strength::{
    Ask, Date, Endured, Gap, Known, Lasts, LineWay, Lines, Load, Meaning, Measurement, Outcome,
    Place, Print, PrintSettings, Product as Named, Profile, ProfileKind, Property, Pulled,
    Question, Reading, Safety, Service, Source, Specimen, Spread, Stacked, Supports, Temperature,
    Treated, Values, Verdict, Water, Weakness, WhoseData,
};
use feruscad_units::{Force, Length, Positive, Pressure, Time};
use mimalloc::MiMalloc;
use strength_judge::ask::Ask as Evidenced;
use strength_judge::case::{Case, Grip, Inside, Push, Question as Asked};
use strength_judge::filament::{
    Direction as Pull, Evidence, Fact, Filament, Made, Need, Row, Scatter, Treatment, Water as Wet,
};
use strength_judge::jobs::side_by_side;
use strength_judge::judge::{Known as Truth, Version};
use strength_judge::patch::Patch;
use strength_judge::point::Point;
use strength_judge::rounded::Stored;
use strength_judge::surface::Surface;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// Why something cannot be asked
type Trouble = Box<dyn std::error::Error>;

/// Asks FerusCAD about the cases of folders and writes `NAME.answer` for each
#[derive(Parser)]
struct Arguments {
    /// The folders with cases and with questions about filaments
    folders: Vec<PathBuf>,
    /// The folder with the cases that the questions about filaments name
    #[arg(long, default_value = "cases")]
    cases: PathBuf,
    /// Where the answers go
    #[arg(long)]
    out: PathBuf,
    /// Only these
    #[arg(long)]
    only: Vec<String>,
    /// How many questions side by side
    #[arg(long, default_value_t = 1)]
    jobs: usize,
    /// Ask each case only as it stands, and not again with limits beside its answer
    #[arg(long)]
    once: bool,
    /// Ask each case only with a filament that is as strong across its layers as along them
    #[arg(long, conflicts_with = "once")]
    even: bool,
    /// Ask each case only just below what bars bear on average, where nobody may say that it fails
    #[arg(long, conflicts_with_all = ["once", "even"])]
    below_average: bool,
    /// Ask with these products of the catalog in place of the filament of a case, each as `PATH` or `PATH:VARIANT`
    #[arg(long, conflicts_with_all = ["once", "even"])]
    product: Vec<String>,
    /// Compares the limits that follow from so many random sets of evidence, without a part
    #[arg(long, default_value_t = 0)]
    limits: u64,
    /// Asks so many random questions about filaments too, for the part `peg-pulled`, and says where a word breaks a rule
    #[arg(long, default_value_t = 0)]
    random: u64,
}

fn main() -> ExitCode {
    match run(&Arguments::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(trouble) => {
            eprintln!("{trouble}");
            ExitCode::FAILURE
        }
    }
}

/// One question
struct Todo {
    name: String,
    case: Case,
    stl: Vec<u8>,
    evidence: Evidence,
}

fn names(folder: &Path, end: &str, only: &[String]) -> Result<Vec<String>, Trouble> {
    let mut out = vec![];
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path
            .file_stem()
            .map(|own| own.to_string_lossy().into_owned());
        if let Some(name) = name
            && path.extension().is_some_and(|own| own == end)
            && name != "broke"
            && (only.is_empty() || only.contains(&name))
        {
            out.push(name);
        }
    }
    out.sort();
    Ok(out)
}

fn run(arguments: &Arguments) -> Result<(), Trouble> {
    std::fs::create_dir_all(&arguments.out)?;
    let mut all: Vec<Todo> = vec![];
    for folder in &arguments.folders {
        for name in names(folder, "txt", &arguments.only)? {
            let case = Case::parse(&std::fs::read_to_string(
                folder.join(format!("{name}.txt")),
            )?)?;
            let stl = std::fs::read(folder.join(&case.part))?;
            let versions = if arguments.once || !arguments.product.is_empty() {
                vec![Version::AsItStands]
            } else if arguments.even {
                vec![Version::Even]
            } else {
                versions(folder, &name, &stl, &case, arguments.below_average)?
            };
            for version in versions {
                let evidence = Evidence::of_case(&version.case(&case));
                all.push(Todo {
                    name: version.name(&name),
                    case: case.clone(),
                    stl: stl.clone(),
                    evidence,
                });
            }
        }
        for name in names(folder, "ask", &arguments.only)? {
            let ask = Evidenced::parse(&std::fs::read_to_string(
                folder.join(format!("{name}.ask")),
            )?)?;
            let text = std::fs::read_to_string(arguments.cases.join(format!("{}.txt", ask.case)))?;
            let case = Case::parse(&text)?;
            let stl = std::fs::read(arguments.cases.join(&case.part))?;
            all.push(Todo {
                name,
                case,
                stl,
                evidence: ask.evidence,
            });
        }
    }
    compare_limits(arguments)?;
    ask_at_random(arguments)?;
    for (one, product) in all
        .iter()
        .flat_map(|one| arguments.product.iter().map(move |own| (one, own)))
    {
        with_product(arguments, one, product)?;
    }
    if !arguments.product.is_empty() {
        return Ok(());
    }
    for done in side_by_side(arguments.jobs, &all, |one| {
        let Todo {
            name,
            case,
            stl,
            evidence,
        } = one;
        answer(arguments, name, case, stl, evidence).map_err(|why| format!("{name}: {why}"))
    }) {
        done?;
    }
    Ok(())
}

/// Compares limits from random evidence, and prints the first few of each kind of difference
fn compare_limits(arguments: &Arguments) -> Result<(), Trouble> {
    if arguments.limits == 0 {
        return Ok(());
    }
    let case = Case::parse(&std::fs::read_to_string(
        arguments.cases.join("peg-pulled.txt"),
    )?)?;
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for number in 1..=arguments.limits {
        let evidence = random::evidence(number);
        let (profile, service) = (profile(&case, &evidence)?, service(&evidence.need)?);
        for (way, own) in [
            (
                Pull::Along,
                profile.strength_in_layers(Lines::Crossed, &service),
            ),
            (Pull::Across, profile.strength_across_layers(&service)),
        ] {
            let given = own
                .ok()
                .filter(feruscad_strength::Limit::carries)
                .map(|own| own.range().careful());
            let differs = random::differs(&evidence, way, given);
            let kind = differs
                .as_deref()
                .map_or("the same", |own| own.split(',').next().unwrap_or_default());
            let kind = format!(
                "{way:?}{} {kind}{}",
                if evidence.need.stays.is_some() {
                    " stays"
                } else {
                    ""
                },
                if given.is_none() && differs.is_none() {
                    ", no limit"
                } else {
                    ""
                }
            );
            let count = counts.entry(kind).or_default();
            *count += 1;
            if let Some(differs) = differs
                && *count <= 3
            {
                println!("random {number}, {way:?}: {differs}\n{}", evidence.text());
            }
        }
    }
    println!("{counts:#?}");
    Ok(())
}

/// Asks random questions, and prints each whose answer breaks a rule or is more careful than the rules ask for
fn ask_at_random(arguments: &Arguments) -> Result<(), Trouble> {
    if arguments.random == 0 {
        return Ok(());
    }
    let case = Case::parse(&std::fs::read_to_string(
        arguments.cases.join("peg-pulled.txt"),
    )?)?;
    let stl = std::fs::read(arguments.cases.join(&case.part))?;
    let all: Vec<u64> = (1..=arguments.random).collect();
    let words = side_by_side(arguments.jobs, &all, |number| {
        let evidence = random::evidence(*number);
        let answer = question(&case, &stl, &evidence)
            .map_err(|why| format!("{number}: {why}"))?
            .answer();
        let text = told(&answer, &case, Version::AsItStands);
        let word = text.lines().next().unwrap_or_default().to_owned();
        if let Some(wrong) = random::wrong(&evidence, &word) {
            println!(
                "random {number}: {word}, {wrong}\n{}{text}",
                evidence.text()
            );
        }
        Ok::<_, String>(word)
    });
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for word in words {
        *counts.entry(word?).or_default() += 1;
    }
    println!("{counts:?}");
    Ok(())
}

/// The versions of a case: as it stands, with a filament with which it has to hold, must not hold and has to break,
/// and with one that is as strong across its layers
fn versions(
    folder: &Path,
    name: &str,
    stl: &[u8],
    case: &Case,
    below_average: bool,
) -> Result<Vec<Version>, Trouble> {
    let mut out = vec![Version::AsItStands, Version::Even];
    let Some(expected) = Stored::read_with_twin(folder, name)?.expected else {
        return Ok(out);
    };
    let surface = Surface::read(stl)?;
    let used = Truth::new(&surface, case, &expected).used();
    let below = used.just_below_average();
    if below_average {
        return Ok(vec![Version::Weaker(format!("{below:.3}").parse()?)]);
    }
    // a little beside each edge, where the truth is still sure
    for times in [
        0.8 / used.most_at_walls,
        // where an inner edge opens the layers, much less already is too much to say that it holds
        0.8 / used.most_at_walls.max(used.most_at_inner),
        below,
        1.2 / used.least,
        1.8 / used.least,
    ] {
        // the name of a version has three digits, and a part without any pull has none
        if (0.001..1e6).contains(&times) {
            let version = Version::Weaker(format!("{times:.3}").parse()?);
            if !out.contains(&version) {
                out.push(version);
            }
        }
    }
    Ok(out)
}

/// Asks with a product of the catalog, for a load of a moment on a part that nobody treated, in a room
fn with_product(arguments: &Arguments, one: &Todo, product: &str) -> Result<(), Trouble> {
    let (path, variant) = product
        .split_once(':')
        .map_or((product, None), |own| (own.0, Some(own.1)));
    let filament = Product::choose(path, variant, &[])?;
    let mut evidence = one.evidence.clone();
    evidence.need.safety = 2.0;
    let question = question_about(
        &one.case,
        &one.stl,
        &evidence,
        &Arc::new(filament.profile().clone()),
    )?;
    let name = format!("{}+{}", one.name, product.replace(['/', ':'], "."));
    let text = told(&question.answer(), &one.case, Version::AsItStands);
    println!("{name}: {}", text.lines().next().unwrap_or_default());
    std::fs::write(arguments.out.join(format!("{name}.answer")), text)?;
    Ok(())
}

fn answer(
    arguments: &Arguments,
    name: &str,
    case: &Case,
    stl: &[u8],
    evidence: &Evidence,
) -> Result<(), Trouble> {
    // so a run that was stopped goes on where it was
    if arguments.out.join(format!("{name}.answer")).exists() {
        return Ok(());
    }
    let start = Instant::now();
    let version = Version::of(name).map_or(Version::AsItStands, |own| own.1);
    let text = match question(case, stl, evidence) {
        Err(why) => {
            println!("not asked  {name}: {why}");
            return Ok(());
        }
        Ok(question) => catch_unwind(AssertUnwindSafe(|| told(&question.answer(), case, version)))
            .unwrap_or_else(|_| "broken it panicked\n".into()),
    };
    let first = text.lines().next().unwrap_or_default();
    println!("{:6.1} s  {name}: {first}", start.elapsed().as_secs_f64());
    std::fs::write(arguments.out.join(format!("{name}.answer")), &text)?;
    Ok(())
}

fn direction(a: Point) -> Result<Direction, Trouble> {
    Direction::new(v3(a.x, a.y, a.z)).map_err(|_| "a direction without a length".into())
}

fn place(a: Point) -> V3 {
    v3(a.x, a.y, a.z)
}

/// The places that cover a patch: the face itself where the patch is all of it, and small round places side by side
/// where it is a part, so that the middle and the area stay
fn places(s: &Surface, patch: Patch) -> Result<Vec<Place>, Trouble> {
    let normal_of = |t: usize| s.normal(t).unit();
    match patch {
        Patch::Round {
            at,
            axis,
            radius,
            long,
        } => {
            let up = axis.unit();
            let whole = Patch::Round {
                at,
                axis,
                radius,
                long: 1e6,
            };
            let wall = (0..s.corners.len())
                .find(|t| patch.has(s, *t) && area(s, *t) > 0.0)
                .or_else(|| {
                    (0..s.corners.len()).find(|t| {
                        whole.has(s, *t)
                            && area(s, *t) > 0.0
                            && s.places(*t)
                                .iter()
                                .any(|p| (*p - at).dot(up).abs() <= long / 2.0 + 0.01)
                    })
                })
                .ok_or("a round patch touches nothing")?;
            let middle = s.middle(wall);
            let off = (middle - at) - up * (middle - at).dot(up);
            if off.len() < 0.5 * radius {
                return Err("a round patch without a wall".into());
            }
            // collect only the connected cylindrical face containing `wall`, so a second coaxial hole does not count
            let face = round_face(s, whole, wall);
            let (mut min_z, mut max_z) = (f64::INFINITY, f64::NEG_INFINITY);
            for t in &face {
                for p in s.places(*t) {
                    let z = (p - at).dot(up);
                    min_z = min_z.min(z);
                    max_z = max_z.max(z);
                }
            }
            if min_z >= -long / 2.0 - 0.01 && max_z <= long / 2.0 + 0.01 {
                return Ok(vec![Place::Face { at: place(middle) }]);
            }
            // partial cylindrical band: cover evenly with `Around` patches over its axial span
            let lo = min_z.max(-long / 2.0);
            let hi = max_z.min(long / 2.0);
            let span = hi - lo;
            if span <= 1e-6 {
                return Err("a round patch has no axial span on the wall".into());
            }
            let u = off.unit();
            let v = up.cross(u).unit();
            let circ = std::f64::consts::TAU * radius;
            let rows = (span / 2.0).ceil().clamp(2.0, 6.0);
            let dz = span / rows;
            let cols = (circ / dz).round().clamp(8.0, 24.0);
            let size = dz.min(circ / cols);
            let mut out = vec![];
            for j in 0..rows as usize {
                let z = lo + (j as f64 + 0.5) * dz;
                for i in 0..cols as usize {
                    let theta = (i as f64 + 0.5) / cols * std::f64::consts::TAU;
                    let radial = u * theta.cos() + v * theta.sin();
                    let one = at + up * z + radial * radius;
                    out.push(Place::Around {
                        at: place(one),
                        wide: Positive::new(Length::mm(0.98 * size))?,
                    });
                }
            }
            Ok(out)
        }
        Patch::Flat {
            at,
            facing,
            first,
            wide,
            deep,
        } => {
            let level: f64 = (0..s.corners.len())
                .filter(|t| {
                    area(s, *t) > 0.0
                        && normal_of(*t).dot(facing) > 0.99999
                        && (s.middle(*t) - at).dot(facing).abs() < 0.005
                })
                .map(|t| area(s, t))
                .sum();
            let second = facing.cross(first).unit();
            // a triangle may lie on both sides of the edge of a patch
            if patch.area(&s.scored(&[patch])) > 0.999 * level {
                return Ok(vec![Place::Face { at: place(at) }]);
            }
            // as many rows as the narrow side needs to be covered evenly
            let size = wide.min(deep) / (wide.min(deep) / 2.0).ceil().clamp(2.0, 6.0);
            let (columns, rows) = ((wide / size).round(), (deep / size).round());
            let mut out = vec![];
            for i in 0..columns as usize {
                for j in 0..rows as usize {
                    let u = ((i as f64 + 0.5) / columns - 0.5) * wide;
                    let v = ((j as f64 + 0.5) / rows - 0.5) * deep;
                    let one = at + first * u + second * v;
                    // a patch ends where its face ends
                    if !is_on(s, one, facing) {
                        continue;
                    }
                    out.push(Place::Around {
                        at: place(one),
                        wide: Positive::new(Length::mm(0.98 * size))?,
                    });
                }
            }
            Ok(out)
        }
    }
}

fn question(case: &Case, stl: &[u8], evidence: &Evidence) -> Result<Question, Trouble> {
    question_about(case, stl, evidence, &Arc::new(profile(case, evidence)?))
}

fn question_about(
    case: &Case,
    stl: &[u8],
    evidence: &Evidence,
    profile: &Arc<Profile>,
) -> Result<Question, Trouble> {
    let Inside::Solid = case.inside else {
        return Err("the case gives the core numbers that no user can give".into());
    };
    let part: Arc<Solid> = Arc::new(read_stl(stl, FileUnit::Millimeter)?.to_solid()?);
    // the names of faces come from the sharp edges, as they do for a file that a user opens
    let part = Arc::new(part.with_faces_by_angle(20.0)?);
    let s = Surface::read(stl)?;
    let mut supports = Supports {
        held: vec![],
        against: vec![],
    };
    for (patch, grip) in &case.holds {
        let own = places(&s, *patch)?;
        match grip {
            Grip::Fixed => supports.held.extend(own),
            Grip::Leans => supports.against.extend(own),
            Grip::Slides | Grip::Pinned | Grip::Average => {
                return Err("no user can say that a place slides or turns while it is held".into());
            }
        }
    }
    let ask = match case.question {
        Asked::Carries => {
            let mut loads = vec![];
            for (patch, push) in &case.loads {
                let Push::Force(way) = push else {
                    return Err("no user can ask for a pressure or a twist".into());
                };
                loads.push(Load {
                    force: Positive::new(Force::newtons(way.len()))?,
                    toward: direction(*way)?,
                    on: places(&s, *patch)?,
                });
            }
            Ask::Carries(loads)
        }
        Asked::Opens(by) => {
            let mut ends = vec![];
            for (patch, push) in &case.loads {
                let Push::Force(way) = push else {
                    return Err("no user can ask for a pressure or a twist".into());
                };
                // one round place in the middle, since such a question takes only one
                let at = match patch {
                    Patch::Flat { at, wide, deep, .. } => Place::Around {
                        at: place(*at),
                        wide: Positive::new(Length::mm(wide.min(*deep)))?,
                    },
                    Patch::Round { .. } => return Err("a round place cannot be opened".into()),
                };
                ends.push((at, *way));
            }
            let [(at, way), rest @ ..] = &ends[..] else {
                return Err("nothing opens".into());
            };
            if rest.len() > 1 {
                return Err("more than two places move apart".into());
            }
            Ask::Opens {
                by: Positive::new(Length::mm(by))?,
                toward: direction(*way)?,
                at: *at,
                against: rest.first().map(|own| own.0),
            }
        }
    };
    let need = &evidence.need;
    let service = service(need)?;
    let print = Print {
        stacked: Stacked::Along(direction(case.up)?),
        lines: Lines::Crossed,
        walls: 3,
        line_width: Positive::new(Length::mm(0.4))?,
        lids: Positive::new(Length::mm(1.0))?,
        filled: 1.0,
    };
    let safety = Safety::new(need.safety).ok_or("no such safety")?;
    Ok(Question::new(&part, ask, supports, service, print, profile)?.with_safety(safety))
}

fn known<T>(own: Option<T>) -> Known<T> {
    own.map_or(Known::NotSaid, Known::Is)
}

/// How the part is used
fn service(need: &Need) -> Result<Service, Trouble> {
    Ok(Service {
        lasts: match need.stays {
            None => Lasts::Moment,
            Some(hours) => Lasts::For(Positive::new(Time::minutes(60.0 * hours))?),
        },
        warmest: Temperature::celsius(need.celsius).ok_or("no such temperature")?,
        water: known(need.water.map(water)),
        treated: need.treated.clone().map_or(Treated::No, Treated::Was),
        way: settings(need.speed, None),
    })
}

/// The settings of a print, of which only the speed and the filling matter here
fn settings(speed: Option<f64>, filled: Option<f64>) -> PrintSettings {
    PrintSettings {
        filled_percent: known(filled.map(|own| own as u8)),
        speed: known(speed.map(|own| format!("{own} mm/s"))),
        ..PrintSettings::NOT_SAID
    }
}

fn water(own: Wet) -> Water {
    match own {
        Wet::Dry => Water::Dry,
        Wet::Damp => Water::Damp,
    }
}

fn product(own: &Filament) -> Named {
    Named {
        maker: own.maker.clone(),
        line: own.line.clone(),
        grade: known(own.grade.clone()),
        variant: known(own.variant.clone()),
        sku: Known::NotSaid,
        revision: Known::NotSaid,
    }
}

fn pressure(mpa: f64) -> Result<Positive<Pressure>, Trouble> {
    Ok(Positive::new(Pressure::mpa(mpa))?)
}

fn profile(case: &Case, evidence: &Evidence) -> Result<Profile, Trouble> {
    let of = &evidence.need.filament;
    let mut all = vec![];
    for (pulled, stiffness) in [
        (
            Pulled::InLayers(Known::Is(LineWay::Crossed)),
            case.stuff.stiffness,
        ),
        (Pulled::AcrossLayers, case.stuff.across),
    ] {
        // the stiffness is not what is judged, so it is known as well as it can be
        let same = vec![pressure(stiffness)?; 5];
        let row = Row {
            fact: Fact::Creep {
                stress: 1.0,
                hours: 1.0,
                broke: false,
            },
            direction: Pull::Along,
            made: Made::Printed,
            celsius: Some(evidence.need.celsius),
            method: None,
            treated: evidence
                .need
                .treated
                .clone()
                .map_or(Treatment::No, Treatment::Was),
            water: evidence.need.water,
            filled: filled_like(&evidence.rows),
            speed: evidence.need.speed,
            found: true,
            of: of.clone(),
        };
        all.push(measurement(
            &row,
            of,
            Property::Stiffness(pulled, Values::Each(same)),
            Some(5),
        )?);
    }
    for row in &evidence.rows {
        let pulled = match row.direction {
            Pull::Along => Pulled::InLayers(Known::Is(LineWay::Crossed)),
            Pull::Across => Pulled::AcrossLayers,
            Pull::Straight => Pulled::InLayers(Known::Is(LineWay::Along)),
            Pull::Lying => Pulled::InLayers(Known::NotSaid),
            Pull::Unsaid => Pulled::NotSaid,
        };
        let (property, bars) = match row.fact {
            Fact::Strength {
                mean,
                scatter,
                bars,
            } => {
                let spread = |by: f64, means: Known<Meaning>| {
                    Spread::new(Pressure::mpa(by), means).map_or(Known::NotSaid, Known::Is)
                };
                let (spread, weakest) = match scatter {
                    Scatter::Weakest(one) => (Known::NotSaid, Known::Is(pressure(one)?)),
                    Scatter::Deviation(own) => (
                        spread(own, Known::Is(Meaning::StandardDeviation)),
                        Known::NotSaid,
                    ),
                    Scatter::ErrorOfMean(own) => (
                        spread(own, Known::Is(Meaning::StandardError)),
                        Known::NotSaid,
                    ),
                    Scatter::PlusMinus(own) => (spread(own, Known::NotSaid), Known::NotSaid),
                    Scatter::Unsaid => (Known::NotSaid, Known::NotSaid),
                };
                let values = Values::Average {
                    of: pressure(mean)?,
                    spread,
                    weakest,
                };
                (Property::Strength(pulled, values), bars)
            }
            Fact::Creep {
                stress,
                hours,
                broke,
            } => {
                let endured = Endured {
                    stress: pressure(stress)?,
                    time: Positive::new(Time::minutes(60.0 * hours))?,
                    outcome: if broke { Outcome::Broke } else { Outcome::Held },
                };
                (Property::Endured(pulled, endured), Some(5))
            }
        };
        all.push(measurement(row, of, property, bars)?);
    }
    Ok(Profile::new(
        "asked-about",
        ProfileKind::Published(product(of)),
        all,
    )?)
}

fn measurement(
    row: &Row,
    of: &Filament,
    property: Property,
    bars: Option<usize>,
) -> Result<Measurement, Trouble> {
    let own = &row.of;
    let day = Date::new(2026, 12, 24).ok_or("no such day")?;
    Ok(Measurement {
        property,
        source: Source {
            document: "made up".into(),
            place: "a question of the judge".into(),
            revision: Known::NotSaid,
            read: if row.found {
                Reading::On(day)
            } else {
                Reading::NotFound(day)
            },
        },
        of: if own.maker == of.maker && own.line == of.line {
            let (grade, revision) = (known(own.grade.clone()), Known::NotSaid);
            match &own.variant {
                None => WhoseData::TheLine { grade, revision },
                Some(variant) => WhoseData::ThisLine {
                    variant: Known::Is(variant.clone()),
                    grade,
                    revision,
                },
            }
        } else {
            WhoseData::Another(format!("{} {}", own.maker, own.line))
        },
        specimen: match row.made {
            Made::Printed => Known::Is(Specimen::Printed(settings(row.speed, row.filled))),
            Made::Bulk => Known::Is(Specimen::Molded),
            Made::Unsaid => Known::NotSaid,
        },
        method: known(row.method.as_ref().map(|own| own.replace('-', " "))),
        conditioning: Known::NotSaid,
        treated: match &row.treated {
            Treatment::No => Known::Is(Treated::No),
            Treatment::Was(how) => Known::Is(Treated::Was(how.clone())),
            Treatment::Unsaid => Known::NotSaid,
        },
        water: known(row.water.map(water)),
        temperature: match row.celsius {
            Some(own) => Known::Is(Temperature::celsius(own).ok_or("no such temperature")?),
            None => Known::NotSaid,
        },
        bars: match bars {
            Some(count) => Known::Is(u32::try_from(count)?),
            None => Known::NotSaid,
        },
    })
}

/// The answer in the words of the judge
fn told(own: &feruscad_strength::Answer, case: &Case, version: Version) -> String {
    let mut out = String::from(match own.verdict() {
        Verdict::Holds => "holds",
        Verdict::Fails => "fails",
        Verdict::NotClear => "not-clear",
        Verdict::NotSupported => "not-supported",
    });
    out += "\nmeasure stress\n";
    let mut range = |name: &str, low: f64, high: f64| {
        let _ = writeln!(out, "{name} {} from {low} to {high}", (low + high) / 2.0);
    };
    if let Some([low, high]) = own.moves() {
        range("farthest", low.in_mm(), high.in_mm());
    }
    if let Some(weakest) = own.weakest() {
        let stuff = &case.stuff;
        let name = match weakest.what {
            // with one limit for everything, the place that is nearest to it has the largest pull of all
            _ if version == Version::Even => Some(("most", stuff.stiffness)),
            Weakness::Plastic => Some(("along", stuff.stiffness)),
            Weakness::Layers => Some(("across", stuff.across)),
            // a pull across the lines of a wall is not the largest one along the layers, and nobody says where that is
            Weakness::Walls => None,
        };
        if let Some((name, stiffness)) = name {
            let stress = weakest.stress;
            range(name, stress.low() / stiffness, stress.high() / stiffness);
        }
    }
    if let Some(one) = own.weakest() {
        let _ = writeln!(
            out,
            "# weakest at {:?}: {:?}, {} to {} MPa, uses {} to {} of the careful end",
            one.at,
            one.what,
            one.stress.low(),
            one.stress.high(),
            one.uses.low(),
            one.uses.high()
        );
    }
    // the range over the limit is the reason then, and no evidence is missing. Where it stays below the limit, the solver has
    // to say itself what is not clear
    let reaches_it = own.weakest().is_some_and(|one| one.uses.high() > 1.0);
    if own.verdict() == Verdict::NotClear && own.gaps().is_empty() && reaches_it {
        out += "gap the range crosses the careful end\n";
    }
    let _ = writeln!(out, "# findings {:?}", own.findings());
    let _ = writeln!(out, "safety {}", own.safety().times());
    if let ProfileKind::Published(product) = own.profile().kind() {
        let said = Filament {
            maker: product.maker.clone(),
            line: product.line.clone(),
            grade: product.grade.said().cloned(),
            variant: product.variant.said().cloned(),
        };
        let _ = writeln!(out, "filament {}", said.text());
    }
    for gap in own.gaps() {
        let text = match gap {
            Gap::Evidence { need, unfit } => {
                let why: Vec<_> = unfit
                    .iter()
                    .map(|one| format!("{:?}", one.reasons))
                    .collect();
                format!("no evidence for {need:?}: {}", why.join("; "))
            }
            Gap::Model(beyond) => format!("the model does not cover {beyond:?}"),
        };
        let _ = writeln!(out, "gap {}", text.replace(['\n', '#'], " "));
    }
    out
}

fn area(s: &Surface, t: usize) -> f64 {
    s.around(t).len() / 2.0
}

/// Whether a place lies in a triangle that faces this way
fn is_on(s: &Surface, at: Point, facing: Point) -> bool {
    (0..s.corners.len()).any(|t| {
        let [a, b, c] = s.places(t);
        let n = s.normal(t);
        n.dot(facing) > 0.99999
            && (at - a).dot(n).abs() < 0.005
            && [(a, b), (b, c), (c, a)]
                .iter()
                .all(|(p, q)| (*q - *p).cross(at - *p).dot(n) >= -1e-9)
    })
}

/// The connected triangles of one cylindrical wall containing `start`
fn round_face(s: &Surface, whole: Patch, start: usize) -> Vec<usize> {
    let mut of_point: std::collections::HashMap<usize, Vec<usize>> =
        std::collections::HashMap::new();
    for t in 0..s.corners.len() {
        if whole.has(s, t) && area(s, t) > 0.0 {
            for v in s.corners[t] {
                of_point.entry(v).or_default().push(t);
            }
        }
    }
    let mut seen = std::collections::HashSet::from([start]);
    let mut queue = std::collections::VecDeque::from([start]);
    let mut out = vec![];
    while let Some(t) = queue.pop_front() {
        out.push(t);
        for v in s.corners[t] {
            if let Some(near) = of_point.get(&v) {
                for &other in near {
                    if seen.insert(other) {
                        queue.push_back(other);
                    }
                }
            }
        }
    }
    out
}

/// The filling that the bars for the stiffness had. They must not name one that no other bar had, since that would be one
/// more way of printing
fn filled_like(rows: &[Row]) -> Option<f64> {
    let is_full = rows.iter().any(|row| row.filled == Some(100.0));
    is_full.then_some(100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use strength_judge::point::point;

    /// A closed cylindrical wall along Z from `z0` to `z1` with `radius`
    fn cylinder_wall(radius: f64, z0: f64, z1: f64, steps: usize) -> Surface {
        let mut points = vec![];
        for i in 0..steps {
            let a = i as f64 / steps as f64 * std::f64::consts::TAU;
            let (x, y) = (radius * a.cos(), radius * a.sin());
            points.push(point(x, y, z0));
            points.push(point(x, y, z1));
        }
        let mut corners = vec![];
        for i in 0..steps {
            let next = (i + 1) % steps;
            let (b0, t0) = (2 * i, 2 * i + 1);
            let (b1, t1) = (2 * next, 2 * next + 1);
            corners.push([b0, b1, t1]);
            corners.push([b0, t1, t0]);
        }
        Surface { points, corners }
    }

    #[test]
    fn full_round_patch_uses_whole_face() {
        let s = cylinder_wall(4.5, 0.0, 10.0, 24);
        let patch = Patch::Round {
            at: point(0.0, 0.0, 5.0),
            axis: point(0.0, 0.0, 1.0),
            radius: 4.5,
            long: 10.0,
        };
        let got = places(&s, patch).unwrap();
        assert_eq!(got.len(), 1);
        assert!(matches!(got[0], Place::Face { .. }));
    }

    #[test]
    fn partial_round_band_tiles_around_within_band() {
        let s = cylinder_wall(4.5, 25.0, 50.0, 24);
        let patch = Patch::Round {
            at: point(0.0, 0.0, 46.0),
            axis: point(0.0, 0.0, 1.0),
            radius: 4.5,
            long: 8.0,
        };
        let got = places(&s, patch).unwrap();
        assert!(got.len() >= 16);
        for one in &got {
            match one {
                Place::Around { at, .. } => {
                    assert!(at.z >= 42.0 && at.z <= 50.0, "z {} outside band", at.z);
                    let r = at.x.hypot(at.y);
                    assert!((r - 4.5).abs() < 1e-6, "radius {r} off cylinder");
                }
                other => panic!("expected Place::Around, got {other:?}"),
            }
        }
    }
}
