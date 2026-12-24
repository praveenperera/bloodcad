//! A box of 100 x 60 x 40 mm with rounded edges, four posts for screws, a seat for a lid and letters in its front
//!
//! The same steps as `box/main.blood`, with the time of each one

mod mesh;
mod project;
mod threemf;

use crate::mesh::Mesh;
use crate::project::{Bed, Part, Plate, Project, STILL};
use crate::threemf::File;
use kernel::{Affine, Affine2, Fault, Font, Loop, Plane, Solid, cut, fillet, union, v2, v3};
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::io::Write;
use std::process::ExitCode;
use std::time::Instant;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const USAGE: &str = "usage: shape FONT TEXT ROUNDS FOLDER";
const WIDTH: f64 = 100.0;
const DEPTH: f64 = 60.0;
const HEIGHT: f64 = 40.0;
const WALL: f64 = 2.4;
const CORNER: f64 = 8.0;

/// A step that a round could not do
#[derive(Debug)]
struct Refused(Fault);

impl Display for Refused {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "the box failed: {:?}", self.0)
    }
}
impl Error for Refused {}
impl From<Fault> for Refused {
    fn from(e: Fault) -> Refused {
        Refused(e)
    }
}
impl From<kernel::FileError> for Refused {
    fn from(e: kernel::FileError) -> Refused {
        Refused(e.into())
    }
}
impl From<kernel::ShapeError> for Refused {
    fn from(e: kernel::ShapeError) -> Refused {
        Refused(e.into())
    }
}

/// The time of each step in microseconds
struct Laps {
    steps: Vec<(&'static str, u128)>,
    last: Instant,
}

impl Laps {
    fn start() -> Laps {
        Laps { steps: vec![], last: Instant::now() }
    }
    fn lap(&mut self, name: &'static str) {
        let now = Instant::now();
        self.steps.push((name, (now - self.last).as_micros()));
        self.last = now;
    }
}

fn up(z: f64) -> Affine {
    Affine::shift(v3(0.0, 0.0, z))
}

fn shape(font: &[u8], text: &str, laps: &mut Laps) -> Result<Solid, Refused> {
    let front = -DEPTH / 2.0;
    let block = Loop::rounded_rectangle(WIDTH, DEPTH, CORNER)?.drawing()?.extrude(HEIGHT)?;
    let hollow = Loop::rounded_rectangle(WIDTH - 2.0 * WALL, DEPTH - 2.0 * WALL, CORNER - WALL)?
        .drawing()?
        .extrude(HEIGHT)?
        .moved(&up(WALL))?;
    laps.lap("extrude");
    let outer = fillet(&block, &block.edges_at(&[v3(0.0, front, 0.0), v3(0.0, front, HEIGHT)])?, 1.0)?;
    let inner = fillet(&hollow, &hollow.edges_at(&[v3(0.0, front + WALL, WALL)])?, 2.0)?;
    laps.lap("round");
    let mut body = cut(&outer, &inner)?;
    laps.lap("hollow");
    let (x, y) = (WIDTH / 2.0 - WALL - 4.0, DEPTH / 2.0 - WALL - 4.0);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(i, j)| Affine2::shift(i * x, j * y));
    let post = Loop::circle(3.5)?.drawing()?.cut(&Loop::circle(1.25)?.drawing()?)?;
    body = union(&body, &post.copies(&corners)?.extrude(30.0)?.moved(&up(WALL / 2.0))?)?;
    laps.lap("posts");
    let seat = Loop::rounded_rectangle(WIDTH - WALL, DEPTH - WALL, CORNER - WALL / 2.0)?
        .drawing()?
        .extrude(4.0)?
        .moved(&up(HEIGHT - 2.0))?;
    body = cut(&body, &seat)?;
    laps.lap("seat");
    let words = Font::parse(font.to_vec())?.draw(text, 14.0)?.centered(v2(0.0, HEIGHT / 2.0))?;
    laps.lap("letters");
    body = body.punch(&words.on(Plane::xz(-front)?), 0.6)?;
    laps.lap("engrave");
    Ok(body)
}

fn files(body: &Solid, laps: &mut Laps) -> Result<Vec<File>, Refused> {
    let stl = body.to_stl()?;
    laps.lap("stl");
    let mesh = Mesh::of(body)?;
    laps.lap("mesh");
    let part = Part::new("box", mesh, STILL, STILL)?;
    let project = Project::new("box", Bed::new(256.0, 256.0)?, vec![Plate::new("box", vec![part])?])?;
    let mut out = project.threemf_files()?;
    laps.lap("3mf");
    out.push(("box.stl".into(), stl));
    Ok(out)
}

fn work(font: &str, text: &str, rounds: &str, folder: &str) -> Result<(), Box<dyn Error>> {
    let font = std::fs::read(font)?;
    let rounds: usize = rounds.parse()?;
    for i in 0..rounds {
        let mut laps = Laps::start();
        let body = shape(&font, text, &mut laps)?;
        let out = files(&body, &mut laps)?;
        let parts: Vec<String> = laps.steps.iter().map(|(name, time)| format!("\"{name}\":{time}")).collect();
        let (steps, triangles, volume) = (parts.join(","), body.triangle_count(), body.volume());
        writeln!(std::io::stdout(), "{{{steps},\"triangles\":{triangles},\"volume\":{volume}}}")?;
        if i + 1 == rounds {
            std::fs::create_dir_all(folder)?;
            for (path, bytes) in out {
                std::fs::write(format!("{folder}/{}", path.replace('/', "-")), bytes)?;
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [font, text, rounds, folder] = &args[..] else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match work(font, text, rounds, folder) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
