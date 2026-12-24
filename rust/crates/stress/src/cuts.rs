//! Many small cuts into one large part

use bloodcad_kernel::trig::sin_cos;
use bloodcad_kernel::{
    BoxPosition, FieldError, Graded, Implicit, LatticeSurface, LatticeWall, ORIGIN, Operation,
    RingOptions, RoundOptions, Sampling, ShapeError, Solid, Tolerance, V3, block, cylinder, sphere,
    v3,
};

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
