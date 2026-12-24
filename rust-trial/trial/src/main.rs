//! The commands of `probe/main.blood` for the port. The cases come from there, so both kernels get the same bits

mod error;
mod solid_file;

use error::Error;
use kernel::{Look, Operation, ShapeError, Solid, combine_marked, cut, cut_all, cut_all_unproven};
use solid_file::{Reader, Writer};
use std::fs;
use std::time::Instant;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn answer(p: &Solid, q: &Solid, op: Operation, look: Look) -> Result<Solid, ShapeError> {
    combine_marked(p, q, op, look).map(|s| s.solid)
}

/// The three Booleans of every pair in a file
fn pairs(cases: &str, results: &str, look: Look) -> Result<(), Error> {
    let bytes = fs::read(cases)?;
    let mut r = Reader::new(&bytes);
    let mut out = Writer::default();
    while !r.is_done() {
        let is_built = r.whole()?;
        out.whole(is_built);
        if is_built == 0 {
            continue;
        }
        let (p, q) = (r.solid()?, r.solid()?);
        for op in [Operation::Union, Operation::Cut, Operation::Intersect] {
            out.answer(&answer(&p, &q, op, look));
        }
    }
    fs::write(results, out.bytes)?;
    Ok(())
}

/// The steps of every chain in a file, where each one goes on with what the last one made
fn chains(cases: &str, results: &str, look: Look) -> Result<(), Error> {
    let bytes = fs::read(cases)?;
    let mut r = Reader::new(&bytes);
    let mut out = Writer::default();
    while !r.is_done() {
        let is_built = r.whole()?;
        out.whole(is_built);
        if is_built == 0 {
            continue;
        }
        let mut part = r.solid()?;
        let count = r.whole()?;
        let tools = (0..count).map(|_| r.solid()).collect::<Result<Vec<Solid>, Error>>()?;
        for _ in 0..r.whole()? {
            let tool = r.index()?;
            let op = match r.whole()? {
                0 => Operation::Union,
                1 => Operation::Cut,
                2 => Operation::Intersect,
                tag => return Err(Error::UnknownTag(tag)),
            };
            let made = answer(&part, &tools[tool], op, look);
            out.answer(&made);
            if let Ok(s) = made {
                part = s;
            }
        }
    }
    fs::write(results, out.bytes)?;
    Ok(())
}

/// What the last proof of `cut_all` says to every solid in a file of results
fn proofs(results: &str, verdicts: &str) -> Result<(), Error> {
    let bytes = fs::read(results)?;
    let mut r = Reader::new(&bytes);
    let mut out = Writer::default();
    while !r.is_done() {
        if r.whole()? == 0 {
            continue;
        }
        for _ in 0..3 {
            if r.whole()? == 0 {
                out.whole(u64::from(r.solid()?.proven_made().is_ok()));
            }
        }
    }
    fs::write(verdicts, out.bytes)?;
    Ok(())
}

/// Time of the main thread on the processor so far, in ns, from the kernel
fn cpu_ns() -> u64 {
    let text = fs::read_to_string("/proc/self/schedstat").unwrap_or_default();
    text.split(' ').next().and_then(|first| first.parse().ok()).unwrap_or(0)
}

/// The same number for the same places, triangles, neighbors and face numbers
fn mark_of(s: &Solid) -> u64 {
    let mut m = 14_695_981_039_346_656_037u64;
    let mut add = |x: u64| m = (m ^ x).wrapping_mul(1_099_511_628_211);
    for p in s.points() {
        for x in [p.x, p.y, p.z] {
            add(x.to_bits());
        }
    }
    for list in [s.corners(), s.pairs()] {
        for &i in list {
            add(i as u64);
        }
    }
    for f in &s.faces().of {
        add(f.index as u64);
    }
    m
}

/// How the tools go into the part: one after the other, all in one cut, or that without the last proof
#[derive(Clone, Copy)]
enum Way {
    One,
    All,
    Joined,
}

/// Cuts the tools out of the part, one after the other or all at once, and prints how long only the cuts took
fn time_cuts(way: Way, part: &str, tools: &str, count: usize, result: Option<&String>) -> Result<(), Error> {
    // no solid from a file counts as clean, as in Blood
    let mut part = Reader::new(&fs::read(part)?).solid()?.with_rest(false);
    let tools = {
        let bytes = fs::read(tools)?;
        let mut r = Reader::new(&bytes);
        (0..count).map(|_| Ok(r.solid()?.with_rest(false))).collect::<Result<Vec<Solid>, Error>>()?
    };
    let (cpu, wall) = (cpu_ns(), Instant::now());
    match way {
        Way::All => part = cut_all(&part, &tools)?,
        Way::Joined => part = cut_all_unproven(&part, &tools)?,
        Way::One => {
            for (i, t) in tools.iter().enumerate() {
                let before = cpu_ns();
                part = cut(&part, t)?;
                if std::env::var_os("TRIAL_STEPS").is_some() {
                    let ms = (cpu_ns() - before) / 1_000_000;
                    eprintln!("{i} {ms} ms, at rest {}", part.is_at_rest());
                }
            }
        }
    }
    let (cpu_ms, wall_ms) = ((cpu_ns() - cpu) / 1_000_000, wall.elapsed().as_millis());
    println!(
        "{{\"cpu_ms\":{cpu_ms},\"wall_ms\":{wall_ms},\"triangles\":{},\"mark\":\"{}\"}}",
        part.triangle_count(),
        mark_of(&part)
    );
    if let Some(path) = result {
        let mut out = Writer::default();
        out.solid(&part);
        fs::write(path, out.bytes)?;
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let look = |i: usize| if args.get(i).is_some_and(|a| a == "all") { Look::All } else { Look::Changed };
    match args.first().map(String::as_str) {
        Some("pairs") if args.len() >= 3 => pairs(&args[1], &args[2], look(3)),
        Some("chains") if args.len() >= 3 => chains(&args[1], &args[2], look(3)),
        Some("proofs") if args.len() == 3 => proofs(&args[1], &args[2]),
        Some("cuts") if args.len() >= 5 => {
            let way = match args[1].as_str() {
                "one" => Way::One,
                "all" => Way::All,
                "joined" => Way::Joined,
                _ => return Err(Error::Usage),
            };
            let count = args[4].parse().map_err(|_| Error::Usage)?;
            time_cuts(way, &args[2], &args[3], count, args.get(5))
        }
        _ => Err(Error::Usage),
    }
}
