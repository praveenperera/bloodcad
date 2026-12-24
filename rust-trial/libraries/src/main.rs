//! Booleans of libraries on the cases of `probe/main.blood`, so that the judge there can tell right from wrong

#[cfg(feature = "cpp")]
mod cpp;
#[path = "../../trial/src/error.rs"]
mod error;
mod export;
mod mesh;
#[cfg(feature = "port")]
mod port;
#[path = "../../trial/src/solid_file.rs"]
mod solid_file;

use error::Error;
use kernel::{Operation, ShapeError, Solid, Surface};
use mesh::{Library, Mesh, Refusal};
use solid_file::{Reader, Writer};
use std::fs;
use std::time::Instant;

/// How many answers were of each kind
#[derive(Default, Debug)]
struct Tally {
    made: u64,
    nothing: u64,
    refused: u64,
    panicked: u64,
    /// The library gave a mesh, but an edge of it has other than two sides
    open: u64,
    /// The library gave a mesh with a shell inside out, or one that lies in another
    inside_out: u64,
    other: u64,
}

impl Tally {
    fn count(&mut self, a: &Result<Solid, ShapeError>, why: Option<Refusal>) {
        match (a, why) {
            (_, Some(Refusal::Status)) => self.refused += 1,
            (_, Some(Refusal::Panic)) => self.panicked += 1,
            (Ok(_), None) => self.made += 1,
            (Err(ShapeError::Nothing), None) => self.nothing += 1,
            (Err(ShapeError::Open), None) => self.open += 1,
            (Err(ShapeError::InsideOut), None) => self.inside_out += 1,
            (Err(_), None) => self.other += 1,
        }
    }
}

/// The faces of `p` and then those of `q`, turned over where a cut leaves them, as the kernel numbers them
fn both_surfaces(p: &Solid, q: &Solid, op: Operation) -> Vec<Surface> {
    let turn = |s: &Surface| if matches!(op, Operation::Cut) { s.flipped() } else { *s };
    p.faces().surfaces.iter().copied().chain(q.faces().surfaces.iter().map(turn)).collect()
}

/// One Boolean from solid to solid
fn answer<L: Library>(l: &L, p: &Solid, q: &Solid, op: Operation, tally: &mut Tally) -> Result<Solid, ShapeError> {
    let made = l
        .take(&Mesh::of(p, 0))
        .and_then(|a| Ok((a, l.take(&Mesh::of(q, p.face_count()))?)))
        .and_then(|(a, b)| l.combine(&a, &b, op));
    let (solid, why) = match made {
        Ok(b) => (l.give(&b).solid(both_surfaces(p, q, op)), None),
        Err(why) => (Err(ShapeError::Open), Some(why)),
    };
    tally.count(&solid, why);
    solid
}

/// The three Booleans of every pair in a file
fn pairs<L: Library>(l: &L, cases: &str, results: &str) -> Result<Tally, Error> {
    let bytes = fs::read(cases)?;
    let mut r = Reader::new(&bytes);
    let mut out = Writer::default();
    let mut tally = Tally::default();
    while !r.is_done() {
        let is_built = r.whole()?;
        out.whole(is_built);
        if is_built == 0 {
            continue;
        }
        let (p, q) = (r.solid()?, r.solid()?);
        for op in [Operation::Union, Operation::Cut, Operation::Intersect] {
            out.answer(&answer(l, &p, &q, op, &mut tally));
        }
    }
    fs::write(results, out.bytes)?;
    Ok(tally)
}

/// The steps of every chain in a file, where each one goes on with what the last one made
fn chains<L: Library>(l: &L, cases: &str, results: &str) -> Result<Tally, Error> {
    let bytes = fs::read(cases)?;
    let mut r = Reader::new(&bytes);
    let mut out = Writer::default();
    let mut tally = Tally::default();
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
            let made = answer(l, &part, &tools[tool], op, &mut tally);
            out.answer(&made);
            if let Ok(s) = made {
                part = s;
            }
        }
    }
    fs::write(results, out.bytes)?;
    Ok(tally)
}

/// The first solid of every chain without all of its tools at once
fn batch<L: Library>(l: &L, cases: &str, results: &str) -> Result<Tally, Error> {
    let bytes = fs::read(cases)?;
    let mut r = Reader::new(&bytes);
    let mut out = Writer::default();
    let mut tally = Tally::default();
    while !r.is_done() {
        if r.whole()? == 0 {
            continue;
        }
        let part = r.solid()?;
        let count = r.whole()?;
        let tools = (0..count).map(|_| r.solid()).collect::<Result<Vec<Solid>, Error>>()?;
        for _ in 0..2 * r.whole()? {
            r.whole()?;
        }
        let mut surfaces = part.faces().surfaces.clone();
        let mut bodies = vec![];
        for t in &tools {
            bodies.push(l.take(&Mesh::of(t, surfaces.len())));
            surfaces.extend(t.faces().surfaces.iter().map(|s| s.flipped()));
        }
        let made = bodies
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .and_then(|bodies| l.cut_all(&l.take(&Mesh::of(&part, 0))?, &bodies));
        let (solid, why) = match made {
            Ok(b) => (l.give(&b).solid(surfaces), None),
            Err(why) => (Err(ShapeError::Open), Some(why)),
        };
        tally.count(&solid, why);
        out.answer(&solid);
    }
    fs::write(results, out.bytes)?;
    Ok(tally)
}

/// Processor time of all threads so far, in ms
fn cpu_ms() -> u64 {
    let text = fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields = text.rsplit(')').next().unwrap_or_default().split_whitespace();
    // user and system time are the 14th and 15th field, in hundredths of a second
    10 * fields.skip(11).take(2).filter_map(|n| n.parse::<u64>().ok()).sum::<u64>()
}

/// Time of one step on the processor and on the clock, in ms
struct Lap {
    cpu: u64,
    wall: Instant,
}

impl Lap {
    fn start() -> Lap {
        Lap { cpu: cpu_ms(), wall: Instant::now() }
    }
    fn end(&mut self) -> (u64, u128) {
        let times = (cpu_ms() - self.cpu, self.wall.elapsed().as_millis());
        *self = Lap::start();
        times
    }
}

/// Cuts the tools out of the part, in one of four ways, and prints the time of every step from file to file
fn cuts<L: Library>(
    l: &L,
    way: &str,
    part: &str,
    tools: &str,
    count: usize,
    result: Option<&String>,
) -> Result<(), Error> {
    let mut lap = Lap::start();
    let part = Reader::new(&fs::read(part)?).solid()?;
    let tools = {
        let bytes = fs::read(tools)?;
        let mut r = Reader::new(&bytes);
        (0..count).map(|_| r.solid()).collect::<Result<Vec<Solid>, Error>>()?
    };
    let read = lap.end();
    let refused = |_| Error::Shape(ShapeError::Open);
    let mut surfaces = part.faces().surfaces.clone();
    let mut body = l.take(&Mesh::of(&part, 0)).map_err(refused)?;
    let mut bodies = vec![];
    for t in &tools {
        bodies.push(l.take(&Mesh::of(t, surfaces.len())).map_err(refused)?);
        surfaces.extend(t.faces().surfaces.iter().map(|s| s.flipped()));
    }
    let taken = lap.end();
    match way {
        "one" => {
            for t in &bodies {
                body = l.combine(&body, t, Operation::Cut).map_err(refused)?;
            }
        }
        // as a program does that keeps its own solids: out of the library and in again for every cut
        "convert" => {
            for t in &bodies {
                body = l.combine(&body, t, Operation::Cut).map_err(refused)?;
                body = l.take(&Mesh::of(&l.give(&body).solid(surfaces.clone())?, 0)).map_err(refused)?;
            }
        }
        "later" => body = l.cut_later(&body, &bodies).map_err(refused)?,
        "all" => body = l.cut_all(&body, &bodies).map_err(refused)?,
        _ => return Err(Error::Usage),
    }
    let cut = lap.end();
    let mesh = l.give(&body);
    let given = lap.end();
    let made = mesh.solid(surfaces)?;
    let checked = lap.end();
    if let Some(path) = result {
        let mut out = Writer::default();
        out.solid(&made);
        fs::write(path, out.bytes)?;
    }
    let steps = [("read", read), ("take", taken), ("cut", cut), ("give", given), ("check", checked)];
    let times: Vec<String> =
        steps.iter().map(|(n, (cpu, wall))| format!("\"{n}_cpu\":{cpu},\"{n}_ms\":{wall}")).collect();
    println!("{{{},\"triangles\":{},\"volume\":{}}}", times.join(","), made.triangle_count(), made.volume());
    Ok(())
}

fn run<L: Library>(l: &L, args: &[String]) -> Result<(), Error> {
    match args.first().map(String::as_str) {
        Some("pairs") if args.len() == 3 => println!("{:?}", pairs(l, &args[1], &args[2])?),
        Some("chains") if args.len() == 3 => println!("{:?}", chains(l, &args[1], &args[2])?),
        Some("batch") if args.len() == 3 => println!("{:?}", batch(l, &args[1], &args[2])?),
        Some("cuts") if args.len() >= 5 => {
            let count = args[4].parse().map_err(|_| Error::Usage)?;
            cuts(l, &args[1], &args[2], &args[3], count, args.get(5))?;
        }
        _ => return Err(Error::Usage),
    }
    Ok(())
}

/// Writes a solid as STL in 32-bit numbers with the writer of the kernel, which refuses what a file cannot hold
fn write_stl(solid: &str, stl: &str) -> Result<(), Error> {
    let s = Reader::new(&fs::read(solid)?).solid()?;
    match s.to_stl() {
        Ok(bytes) => {
            fs::write(stl, bytes)?;
            println!("written");
        }
        Err(e) => println!("refused: {e:?}"),
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        #[cfg(feature = "cpp")]
        Some("cpp") => run(&cpp::Cpp { precision: cpp::Precision::Finest, tidy: None }, rest),
        #[cfg(feature = "cpp")]
        Some("cpp-coarse") => {
            run(&cpp::Cpp { precision: cpp::Precision::Share(f64::from(f32::EPSILON)), tidy: None }, rest)
        }
        // the size that the kernel counts as nothing
        #[cfg(feature = "cpp")]
        Some("cpp-speck") => run(&cpp::Cpp { precision: cpp::Precision::Length(2e-5), tidy: None }, rest),
        #[cfg(feature = "cpp")]
        Some("cpp-tidy") => run(&cpp::Cpp { precision: cpp::Precision::Finest, tidy: Some(2e-5) }, rest),
        #[cfg(feature = "port")]
        Some("port") => run(&port::Port { engine: manifold_rust::types::BooleanEngine::Exact, tolerance: 0.0 }, rest),
        #[cfg(feature = "port")]
        Some("port-speck") => {
            run(&port::Port { engine: manifold_rust::types::BooleanEngine::Exact, tolerance: 2e-5 }, rest)
        }
        #[cfg(feature = "port")]
        Some("port-robust") => {
            run(&port::Port { engine: manifold_rust::types::BooleanEngine::Robust, tolerance: 0.0 }, rest)
        }
        Some("export") if rest.len() == 3 => export::chosen(&rest[0], &rest[1], &rest[2]),
        Some("stl") if rest.len() == 2 => write_stl(&rest[0], &rest[1]),
        _ => Err(Error::Usage),
    }
}
