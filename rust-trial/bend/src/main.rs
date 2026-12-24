//! Bends shapes with known answers: `bend check FILE...` or `bend time ROUNDS FILE...`

use bend::{Bent, Cubes, Known, MOST_WORK, Plan, Trouble, bend};
use std::error::Error;
use std::process::ExitCode;
use std::time::Instant;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const USAGE: &str = "usage: bend check FILE... | bend time ROUNDS FILE...";

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["check", ref files @ ..] if !files.is_empty() => {
            for f in files {
                check(&Known::parse(&std::fs::read_to_string(f)?)?);
            }
        }
        ["time", rounds, ref files @ ..] if !files.is_empty() => {
            let rounds: usize = rounds.parse()?;
            for f in files {
                time(&Known::parse(&std::fs::read_to_string(f)?)?, rounds)?;
            }
        }
        _ => {
            eprintln!("{USAGE}");
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The numbers of an answer, as whole numbers of the same bits
fn bits(all: &[f64]) -> String {
    all.iter().map(|x| format!(" {}", x.to_bits())).collect()
}

fn show(b: &Bent) -> String {
    let slot = b.slot.unwrap_or(-1.0);
    let n = [
        b.along.much,
        b.across.much,
        b.raw,
        b.gives,
        b.far,
        b.along.wall,
        b.across.wall,
        b.size,
        b.inside,
        slot,
        b.work,
    ];
    format!("bits {}{}", b.bits, bits(&n))
}

fn why(e: Trouble) -> &'static str {
    match e {
        Trouble::NothingThere(_) => "nothing there",
        Trouble::Both(_) => "both",
        Trouble::Loose => "loose",
        Trouble::TooThin { .. } => "too thin",
        Trouble::Slot { .. } => "slot",
        Trouble::Open => "open",
        Trouble::Restless => "restless",
    }
}

/// Prints every number of one shape at some sizes of cubes and with some limits of work
fn check(k: &Known) {
    println!("known {}{}", k.name, bits(&[k.strain.unwrap_or(-1.0), k.gives]));
    for per in [1.0, 1.5, 2.0, 3.0f64] {
        // the finest cubes only for small shapes, so that all of this takes a minute
        let most = if per > 2.5 { 1500.0 } else { 2500.0 };
        if most * (k.wall / per).powf(3.0) < k.skin.volume {
            continue;
        }
        let c = Cubes::new(&k.skin, k.wall / per);
        let p = Plan::new(&c);
        match bend(&k.skin, c, p, &k.case) {
            Ok(b) => println!("cubes {per} {}", show(&b)),
            Err(e) => println!("cubes {per} none {}", why(e)),
        }
    }
    for most in [1e9, 2.5e8, 1e8, 2e7] {
        match k.skin.bends(&k.case, most) {
            Ok(a) => {
                let t = a.told(&k.case);
                let good = t.uses.has(k.strain.unwrap_or(t.uses.high));
                let moved = t.moves.has(k.gives);
                println!(
                    "work {most} {} {}{} {:?} {}",
                    if good { "strain-in" } else { "strain-out" },
                    if moved { "gives-in" } else { "gives-out" },
                    bits(&[t.uses.low, t.uses.high, t.moves.low, t.moves.high]),
                    t.near,
                    t.layers
                );
            }
            Err(e) => println!("work {most} none {}", why(e)),
        }
    }
}

/// Prints milliseconds for each step at the default limit of work, and for an answer as a user gets it
fn time(k: &Known, rounds: usize) -> Result<(), &'static str> {
    // the size that the limit of work leads to, found once
    let (size, _, _) = k.skin.laid(0.3, MOST_WORK).map_err(why)?;
    for round in 0..rounds {
        let start = Instant::now();
        let c = Cubes::new(&k.skin, size);
        let cubes = start.elapsed().as_nanos() as u64;
        let start = Instant::now();
        let p = Plan::new(&c);
        let plan = start.elapsed().as_nanos() as u64;
        let b = bend(&k.skin, c, p, &k.case).map_err(why)?;
        let start = Instant::now();
        let a = k.skin.bends(&k.case, MOST_WORK).map_err(why)?;
        let whole = start.elapsed().as_nanos() as u64;
        let mut line = format!("{}\t{round}", k.name.replace(' ', "_"));
        for x in [cubes, plan, b.nanos[0], b.nanos[1], b.nanos[2], b.nanos[3], whole] {
            line += &format!("\t{:.3}", x as f64 / 1e6);
        }
        println!("{line}\t{}", bits(&[b.along.much, b.gives, a.fine.gives]).trim_start());
    }
    Ok(())
}
