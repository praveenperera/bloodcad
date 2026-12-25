//! Tries the certificates out. The README says what for

use std::path::PathBuf;
use std::time::Instant;

use clap::{Parser, Subcommand};
use color_eyre::eyre::{Result, bail, ensure};
use feruscad_certificates::attack::{False, REASONS, Tally, attack, mesh};
use feruscad_certificates::checker::{Claim, Mesh, check};
use feruscad_certificates::dice::Dice;
use feruscad_certificates::engine::{Said, relation};
use feruscad_certificates::maker::{NotMade, apart, touch};
use feruscad_certificates::pairs::{FAMILIES, Family, measured_pairs, pair};
use feruscad_certificates::parts::mesh_of;
use feruscad_certificates::proofs::{plant, prove};
use feruscad_check::Limits;
use feruscad_kernel::Solid;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(about)]
struct Arguments {
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Says whether two STL files are proven to be so many mm apart, or to touch only
    Judge {
        /// The first part
        first: PathBuf,
        /// The second part
        second: PathBuf,
        /// The gap to show, in mm
        #[arg(long, conflicts_with = "touch")]
        apart: Option<f64>,
        /// The width of a ball that must not fit into both, in mm
        #[arg(long)]
        touch: Option<f64>,
    },
    /// Compares what the engine says about random pairs of solids with certificates
    Hunt {
        /// The first seed
        #[arg(long, default_value_t = 0)]
        from: u64,
        /// How many pairs of each family
        #[arg(long, default_value_t = 100)]
        count: u64,
        /// Only families with one of these in their names
        names: Vec<String>,
    },
    /// Makes false claims and tries to get a yes for them. Fails if one succeeds
    Attack {
        /// The first seed
        #[arg(long, default_value_t = 0)]
        from: u64,
        /// How many pairs of each family
        #[arg(long, default_value_t = 4)]
        count: u64,
        /// Only families with one of these in their names
        names: Vec<String>,
    },
    /// Compares time and size with those of the engine
    Measure,
    /// Proves the checker. Needs Verus
    Proofs,
    /// Plants mistakes in a copy of the checker, which the proof has to find. Needs Verus
    Mistakes {
        /// Only those with one of these in their names
        names: Vec<String>,
    },
}

/// A certificate for this claim, if one is found, and the answer of the checker
fn shown(a: &Solid, b: &Solid, claim: Wanted) -> std::result::Result<usize, NotMade> {
    let [a, b] = [a, b].map(mesh);
    let (bytes, claim) = match claim {
        Wanted::Apart(gap) => (apart(&a, &b, gap)?, Claim::Apart(gap.to_bits())),
        Wanted::Touch(width) => (touch(&a, &b, width)?, Claim::Touch(width.to_bits())),
    };
    let answer = check(&a, &b, claim, &bytes);
    assert_eq!(answer, Ok(()), "the maker made a wrong certificate");
    Ok(bytes.len())
}

#[derive(Clone, Copy)]
enum Wanted {
    Apart(f64),
    Touch(f64),
}

/// The width that the engine takes for contact, in mm
const TOUCH: f64 = 0.001;

fn hunt(family: Family, seeds: std::ops::Range<u64>) {
    let (mut pairs, mut shown_gaps, mut touching, mut closed_in) = (0, 0, 0, 0);
    // what the engine says about pairs with no certificate for anything
    let (mut share, mut no_answer) = (0, 0);
    let start = Instant::now();
    for seed in seeds {
        let Some([a, b]) = pair(family, seed) else {
            continue;
        };
        pairs += 1;
        match a.gap_to(&b).expect("there is no budget") {
            Some(gap) => {
                // a hair less, for the rounding of the engine
                let least = gap * (1.0 - 1e-6) - 1e-8;
                match shown(&a, &b, Wanted::Apart(least)) {
                    Ok(_) => shown_gaps += 1,
                    // a hollow without an opening is a part of the body for a certificate, but not for the engine. It is a
                    // skin of its own, and has none in common with the outside
                    Err(NotMade::NoWayOut(_))
                        if matches!(family, Family::Hollow | Family::Inlaid)
                            && skins(&mesh(&a)) > 1 =>
                    {
                        closed_in += 1
                    }
                    Err(no) => {
                        println!("{family:?} {seed}: the engine says {gap}, not shown: {no:?}")
                    }
                }
                if shown(&a, &b, Wanted::Apart(gap * 1.0001 + 1e-6)).is_ok() {
                    println!("{family:?} {seed}: the engine says {gap}, but there is more");
                }
            }
            None => {
                let said = relation(&a, &b);
                let least = shown(&a, &b, Wanted::Touch(TOUCH));
                match (said, least) {
                    (Ok(Said::ShareNothing), Ok(_)) => touching += 1,
                    (Ok(Said::ShareNothing), Err(no)) => {
                        println!("{family:?} {seed}: the engine says contact, not shown: {no:?}");
                    }
                    (Ok(said), Ok(_)) => {
                        println!("{family:?} {seed}: contact is shown, the engine says {said:?}");
                    }
                    (Ok(Said::Share), Err(_)) => share += 1,
                    (Ok(Said::NotClear(words)), Err(_)) => {
                        no_answer += 1;
                        println!("{family:?} {seed}: not clear to either: {words}");
                    }
                    (Err(fault), _) => println!("{family:?} {seed}: no design: {fault}"),
                }
                if shown(&a, &b, Wanted::Apart(1e-4)).is_ok() {
                    println!("{family:?} {seed}: the engine tells no gap, but there is one");
                }
            }
        }
    }
    println!(
        "{family:?}: {pairs} pairs, {shown_gaps} gaps shown, {touching} only touch, {closed_in} in a closed hollow, {share} share material, {no_answer} have no answer, {:.1} s",
        start.elapsed().as_secs_f64()
    );
}

/// How many lists of triangles that hang together a part has
fn skins(part: &Mesh) -> usize {
    let mut next: Vec<usize> = (0..part.corners.len()).collect();
    let last = |next: &mut Vec<usize>, mut v: usize| {
        while next[v] != v {
            next[v] = next[next[v]];
            v = next[v];
        }
        v
    };
    for f in &part.facets {
        for k in [1, 2] {
            let (v, w) = (
                last(&mut next, f[0] as usize),
                last(&mut next, f[k] as usize),
            );
            next[v] = w;
        }
    }
    (0..next.len()).filter(|&v| next[v] == v).count()
}

/// What is false about a pair, by places of both that are too close or in each other
fn falsehoods(a: &Solid, b: &Solid) -> Vec<False> {
    if a.gap_to(b).expect("there is no budget").is_none() {
        // a ball that the engine finds in both, and so narrower ones fit too
        let shared = a.intersect(b).ok();
        let ball = shared.and_then(|s| s.widest_ball(0.0, f64::INFINITY));
        return match ball.map(|b| 2.0 * b.radius) {
            Some(width) if width > 1e-5 => vec![
                False::no_touch(a, b, width * 0.98),
                False::no_touch(a, b, width * 0.2),
                False::too_far(a, b, 1e-6),
                False::too_far(a, b, 0.5),
            ],
            _ => Vec::new(),
        };
    }
    // two places of the parts are closer than that
    let near = a.closest_points(b).expect("there is no budget").distance;
    vec![
        False::too_far(a, b, near * 1.001 + 1e-6),
        False::too_far(a, b, near * 2.0 + 1e-6),
    ]
}

/// Those with one of these words in their names, or all of them
fn families(names: &[String]) -> impl Iterator<Item = Family> {
    FAMILIES.into_iter().filter(|family| {
        let name = format!("{family:?}").to_lowercase();
        names.is_empty() || names.iter().any(|n| name.contains(n.as_str()))
    })
}

fn attack_all(seeds: std::ops::Range<u64>, names: &[String]) -> Result<()> {
    let mut all = Tally::default();
    for family in families(names) {
        let mut tally = Tally::default();
        for seed in seeds.clone() {
            let Some([a, b]) = pair(family, seed) else {
                continue;
            };
            for f in falsehoods(&a, &b) {
                tally.add(attack(&f, &mut Dice::new(seed)));
            }
        }
        println!(
            "{family:?}: {} false claims, {} tries, {} wrong yes",
            tally.claims, tally.tries, tally.wrong_yes
        );
        all.add(tally);
    }
    println!(
        "all: {} false claims, {} tries, {} wrong yes",
        all.claims, all.tries, all.wrong_yes
    );
    for (reason, n) in &all.reasons {
        println!("  {reason}: {n}");
    }
    for reason in REASONS {
        if !all.reasons.contains_key(&format!("{reason:?}")) {
            println!("  never: {reason:?}");
        }
    }
    ensure!(
        all.wrong_yes == 0,
        "the checker said yes to something false"
    );
    Ok(())
}

/// The best of three times in ms
fn time<T>(what: impl Fn() -> T) -> (f64, T) {
    let run = || {
        let start = Instant::now();
        let made = what();
        (start.elapsed().as_secs_f64() * 1e3, made)
    };
    (0..2).fold(run(), |best, _| {
        let next = run();
        if next.0 < best.0 { next } else { best }
    })
}

fn measure() -> Result<()> {
    println!(
        "part | triangles | gap mm | gap_to ms | maker ms | checker ms | certificate bytes | bytes for a triangle"
    );
    for (name, [a, b]) in measured_pairs()? {
        let (engine, gap) = time(|| a.gap_to(&b));
        let gap = gap.expect("there is no budget").expect("these are apart");
        let least = gap * (1.0 - 1e-6);
        let [p, q] = [&a, &b].map(mesh);
        let (maker, bytes) = time(|| apart(&p, &q, least));
        let bytes = bytes.map_err(|no| color_eyre::eyre::eyre!("{name}: {no:?}"))?;
        let (checker, yes) = time(|| check(&p, &q, Claim::Apart(least.to_bits()), &bytes));
        ensure!(yes == Ok(()), "{name}: {yes:?}");
        let n = a.triangle_count() + b.triangle_count();
        println!(
            "{name} | {n} | {gap:.4} | {engine:.2} | {maker:.1} | {checker:.2} | {} | {:.1}",
            bytes.len(),
            bytes.len() as f64 / n as f64
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    color_eyre::install()?;
    match Arguments::parse().what {
        What::Judge {
            first,
            second,
            apart: gap,
            touch: width,
        } => {
            let read = |path: &PathBuf| -> Result<_> {
                let meshes = feruscad_check::read_file(path, &Limits::USUAL)?;
                let faces = meshes.iter().flat_map(|m| m.mesh.faces());
                Ok(mesh_of(faces.map(|t| t.map(|p| [p.x, p.y, p.z]))))
            };
            let (a, b) = (read(&first)?, read(&second)?);
            let (made, claim) = match (gap, width) {
                (Some(gap), None) => (apart(&a, &b, gap), Claim::Apart(gap.to_bits())),
                (None, Some(width)) => (touch(&a, &b, width), Claim::Touch(width.to_bits())),
                _ => bail!("say --apart or --touch"),
            };
            match made {
                Ok(bytes) => match check(&a, &b, claim, &bytes) {
                    Ok(()) => println!("yes, shown by a certificate of {} bytes", bytes.len()),
                    Err(no) => bail!("not shown: {no:?}"),
                },
                Err(no) => bail!("not shown: {no:?}"),
            }
        }
        What::Hunt { from, count, names } => {
            for family in families(&names) {
                hunt(family, from..from + count);
            }
        }
        What::Attack { from, count, names } => attack_all(from..from + count, &names)?,
        What::Measure => measure()?,
        What::Proofs => prove()?,
        What::Mistakes { names } => plant(&names)?,
    }
    Ok(())
}
