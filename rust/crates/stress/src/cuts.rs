//! Many small cuts into one large part, and other parts that take long

use std::f64::consts::PI;
use std::str::{FromStr, SplitAsciiWhitespace};
use std::time::{Duration, Instant};

use bloodcad_kernel::trig::sin_cos;
use bloodcad_kernel::{
    BoxPosition, FieldError, Graded, Implicit, LatticeSurface, LatticeWall, Mesh, ORIGIN,
    Operation, RingOptions, RoundOptions, Sampling, ShapeError, Solid, Tolerance, V3, block,
    cylinder, sphere, v3,
};

use eyre::{OptionExt, Result, ensure};

use crate::chains::ChainVerdict;
use crate::dice::Dice;

/// A ball with a radius of 50 mm and about this many triangles
pub fn large_ball(triangles: f64) -> Result<Solid, ShapeError> {
    let options = RingOptions {
        tolerance: Tolerance::new(10.0, 360.0 / triangles.sqrt())?,
        ..RingOptions::default()
    };
    sphere(50.0, options)
}

/// A pipe from round to oval as other programs write it, with one long facet pair for each step of
/// 30 degrees
pub fn jagged_pipe() -> Result<Solid> {
    let mut points = vec![ORIGIN, v3(0.0, 0.0, 40.0)];
    for i in 0..12 {
        let (s, c) = sin_cos(PI / 6.0 * f64::from(i));
        points.push(v3(12.0 * c, 12.0 * s, 0.0));
        points.push(v3(7.0 * c, 22.0 * s, 40.0));
    }
    let around = (0..12).flat_map(|i| {
        let (a, b) = (2 + 2 * i, 2 + 2 * ((i + 1) % 12));
        [
            [0, b, a],
            [1, a + 1, b + 1],
            [a, b, b + 1],
            [a, b + 1, a + 1],
        ]
    });
    Ok(Mesh::new(points, around.collect())?.to_solid()?)
}

/// A cube of 60 mm made of gyroid walls, with about this many triangles
pub fn large_lattice(triangles: f64) -> Result<Solid, FieldError> {
    let walls = LatticeWall::mm(1.6)?;
    let gyroid = Implicit::lattice(LatticeSurface::Gyroid, &Graded::constant(12.0)?, &walls)?;
    // the number of triangles goes with the square of the cells
    let sampling = Sampling::cell(0.5 * (1_360_000.0 / triangles).sqrt())?;
    block(v3(60.0, 60.0, 60.0), BoxPosition::Center(ORIGIN))?.latticed(&gyroid, sampling)
}

/// Pits for the top of a part
///
/// They lie on a spiral, so that later ones run into those before
#[derive(Clone, Debug)]
pub struct Pits {
    top: V3,
    dice: Dice,
    made: u32,
}

impl Pits {
    /// Pits for the top of this part, with radii that come from a seed
    pub fn new(part: &Solid, seed: u64) -> Self {
        let bounds = part.bounds();
        let middle = bounds.center();
        Self {
            top: v3(middle.x, middle.y, bounds.high.z),
            dice: Dice::new(seed),
            made: 0,
        }
    }

    /// The tool for the next pit
    pub fn next_tool(&mut self) -> Result<Solid, ShapeError> {
        let i = f64::from(self.made);
        self.made += 1;
        let (sin, cos) = sin_cos(2.399963 * i);
        let far = 1.5 * (i + 1.0).sqrt();
        let options = RoundOptions {
            at: self.top + v3(far * cos, far * sin, -1.0),
            ..RoundOptions::default()
        };
        cylinder(self.dice.between(0.6, 1.6), 3.0, options)
    }
}

/// Cuts pits into a part one after the other, each with and without what the kernel leaves out
pub fn cut_judge(whole: &Solid, count: u32) -> Result<ChainVerdict, ShapeError> {
    let mut v = ChainVerdict::default();
    let mut part = whole.clone();
    let mut pits = Pits::new(whole, u64::from(count));
    for i in 0..count {
        let tool = pits.next_tool()?;
        if let Some(less) = v.step(|| format!("cut {i}"), &part, &tool, Operation::Cut) {
            part = less;
        }
        if !v.faults.is_empty() {
            break;
        }
    }
    Ok(v)
}

/// A part from the text of an OFF file, which keeps every digit, for parts that nothing here can
/// make
pub fn part_of_off(text: &str) -> Result<Solid> {
    fn next<T: FromStr>(words: &mut SplitAsciiWhitespace) -> Result<T> {
        let word = words.next().ok_or_eyre("the file ends too early")?;
        word.parse().ok().ok_or_eyre("not a number")
    }
    let body = text.strip_prefix("OFF").ok_or_eyre("not an OFF file")?;
    let words = &mut body.split_ascii_whitespace();
    let [points, triangles, _edges] = [next(words)?, next(words)?, next::<usize>(words)?];
    let points = (0..points)
        .map(|_| Ok(v3(next(words)?, next(words)?, next(words)?)))
        .collect::<Result<_>>()?;
    let triangles = (0..triangles)
        .map(|_| {
            ensure!(next::<u32>(words)? == 3, "a face that is no triangle");
            Ok([next(words)?, next(words)?, next(words)?])
        })
        .collect::<Result<_>>()?;
    Ok(Mesh::new(points, triangles)?.to_solid()?)
}

/// How long the same pits take in two ways, and what is left of the part in each
#[derive(Clone, Debug)]
pub struct CutTimes {
    /// One after the other
    pub steps: (Duration, Solid),
    /// All in one step
    pub at_once: (Duration, Solid),
}

/// Times pits in a part, one after the other and at once
pub fn time_cuts(whole: &Solid, count: u32) -> Result<CutTimes, ShapeError> {
    let mut pits = Pits::new(whole, u64::from(count));
    let tools: Vec<Solid> = (0..count)
        .map(|_| pits.next_tool())
        .collect::<Result<_, _>>()?;
    let start = Instant::now();
    let mut part = whole.clone();
    for tool in &tools {
        part = part.cut(tool)?;
    }
    let steps = (start.elapsed(), part);
    let start = Instant::now();
    let part = whole.cut_all(&tools.iter().collect::<Vec<_>>())?;
    let at_once = (start.elapsed(), part);
    Ok(CutTimes { steps, at_once })
}
