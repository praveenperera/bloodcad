//! Families of parts as a workshop makes them: a blank with holes, pockets, bosses and steps

use bloodcad_kernel::{
    Affine, Affine2, BoxPosition, Direction, Loop, Path, Profile, RectanglePosition, RingOptions,
    RoundOptions, ShapeError, Solid, Tolerance, V2, V3, block, cone, cylinder, extrude, sphere,
    torus, v2, v3,
};

use crate::dice::Dice;

/// A family of such parts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machined {
    /// A plate with holes of all kinds
    Drilled,
    /// A plate with slots, pockets, bosses and posts
    Milled,
    /// A shaft with steps, cones, grooves and flats
    Turned,
    /// Anything of the others
    Mixed,
}

impl Machined {
    /// Every family
    pub const ALL: [Self; 4] = [Self::Drilled, Self::Milled, Self::Turned, Self::Mixed];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Drilled => "drilled",
            Self::Milled => "milled",
            Self::Turned => "turned",
            Self::Mixed => "mixed",
        }
    }

    /// The first of its kinds of work, and how many there are
    fn work(self) -> (u64, u64) {
        match self {
            Self::Drilled => (0, 7),
            Self::Milled => (7, 8),
            Self::Turned => (15, 6),
            Self::Mixed => (0, 21),
        }
    }
}

/// Reach far enough beyond a face that no two of them lie on each other
const OVER: f64 = 1.0;

/// A part on the bench, with the height of its top
struct Bench {
    part: Solid,
    base: f64,
    top: f64,
    refused: usize,
}

/// A part of a seed, with the number of steps that the engine refused
#[derive(Debug)]
pub struct MachinedPart {
    /// The part after all other steps
    pub solid: Solid,
    /// Steps that left the part as it was
    pub refused: usize,
}

fn rod(radius: f64, height: f64, at: V3, axis: Direction) -> Result<Solid, ShapeError> {
    let options = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options)
}

fn peg(radius: f64, height: f64, at: V3) -> Result<Solid, ShapeError> {
    rod(radius, height, at, Direction::Z)
}

fn funnel(low: f64, high: f64, height: f64, at: V3) -> Result<Solid, ShapeError> {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cone(low, high, height, options)
}

fn prism(outline: Loop, turn: f64, at: V3, height: f64) -> Result<Solid, ShapeError> {
    let turned = outline.moved(Affine2::turn(turn))?;
    extrude(&Profile::new(turned)?, height, Tolerance::default())?.moved(Affine::shift(at))
}

/// A rectangle with corners of one cubic curve each, which come near to a circle or not
fn drawn_corners(width: f64, height: f64, r: f64, grip: f64) -> Result<Loop, ShapeError> {
    let (x, y, k) = (width / 2.0, height / 2.0, r * (1.0 - grip));
    let mut p = Path::start(v2(r - x, -y))?;
    let mut corner = |a: V2, b: V2, c: V2, d: V2| -> Result<(), ShapeError> {
        p.line_to(a)?;
        p.cubic_to(b, c, d)?;
        Ok(())
    };
    corner(v2(x - r, -y), v2(x - k, -y), v2(x, k - y), v2(x, r - y))?;
    corner(v2(x, y - r), v2(x, y - k), v2(x - k, y), v2(x - r, y))?;
    corner(v2(r - x, y), v2(k - x, y), v2(-x, y - k), v2(-x, y - r))?;
    corner(v2(-x, r - y), v2(-x, k - y), v2(k - x, -y), v2(r - x, -y))?;
    p.close()
}

impl Bench {
    fn cut(&mut self, tool: &Solid) {
        self.take(self.part.cut(tool));
    }

    fn add(&mut self, tool: &Solid) {
        self.take(self.part.union(tool));
    }

    fn take(&mut self, made: Result<Solid, ShapeError>) {
        match made {
            Ok(s) => self.part = s,
            Err(_) => self.refused += 1,
        }
    }

    /// One step of work of the kind with this number
    fn step(&mut self, d: &mut Dice, kind: u64) -> Result<(), ShapeError> {
        let mut one = |list: &[f64]| list[d.row(list.len())];
        let (x, y) = (
            one(&[-20.0, -10.0, 0.0, 10.0, 20.0]),
            one(&[-10.0, 0.0, 10.0]),
        );
        let r = one(&[1.5, 2.0, 2.5, 3.0, 4.0]);
        let (h, part) = (self.top, one(&[0.3, 0.5, 0.7, 2.0]));
        let turn = one(&[0.0, 0.0, 90.0, 30.0]);
        let long = one(&[9.0, 12.0, 15.0]);
        // twice the thickness goes through
        let deep = part * self.base;
        let floor = v3(x, y, h - deep);
        match kind {
            0 => self.cut(&peg(r, h + 2.0 * OVER, v3(x, y, -OVER))?),
            1 => self.cut(&peg(r, deep + OVER, floor)?),
            2 => {
                self.cut(&peg(r, deep + OVER, floor)?);
                self.cut(&funnel(0.0, r, 0.5 * r, v3(x, y, h - deep - 0.5 * r))?);
            }
            3 => {
                self.cut(&peg(r, h + 2.0 * OVER, v3(x, y, -OVER))?);
                self.cut(&peg(1.8 * r, 2.0 + OVER, v3(x, y, h - 2.0))?);
            }
            4 => {
                self.cut(&peg(r, h + 2.0 * OVER, v3(x, y, -OVER))?);
                self.cut(&funnel(r, 2.0 * r, r, v3(x, y, h - r))?);
            }
            5 => {
                self.cut(&peg(r, deep + OVER, floor)?);
                let options = RingOptions {
                    at: floor,
                    ..RingOptions::default()
                };
                self.cut(&sphere(r, options)?);
            }
            6 => self.cut(&rod(
                0.5 * r,
                80.0,
                v3(-40.0, y, 0.5 * self.base),
                Direction::X,
            )?),
            7 => {
                let outline = Loop::soft_rectangle(long, 2.0 * r, r, r)?;
                self.cut(&prism(outline, turn, floor, deep + OVER)?);
            }
            8 => {
                let outline = Loop::soft_rectangle(long, 2.0 * r, r, r)?;
                self.cut(&prism(outline, 0.0, v3(30.0, y, h - deep), deep + OVER)?);
            }
            9 => {
                let outline = Loop::rectangle(long, 2.0 * r, RectanglePosition::default())?;
                self.cut(&prism(outline, turn, floor, deep + OVER)?);
            }
            10 => {
                let outline = Loop::soft_rectangle(long, 2.0 * r, 1.0, 1.0)?;
                self.cut(&prism(outline, turn, floor, deep + OVER)?);
            }
            11 => {
                let sides = 3 + (2.0 * r) as usize;
                let outline = Loop::polysides(r, sides, 0.0)?;
                self.cut(&prism(outline, turn, floor, deep + OVER)?);
            }
            12 => self.add(&peg(r, deep, v3(x, y, h))?),
            13 => {
                let size = v3(long, 2.0 * r, deep);
                self.add(&block(size, BoxPosition::Corner(v3(x, y, h)))?);
            }
            14 => {
                // the number that a drawing program takes for a quarter of a circle, or a wrong one
                let grip = if deep < h { 0.552_284_749_8 } else { 0.45 };
                let outline = drawn_corners(long + 4.0, 2.0 * r + 4.0, 2.0, grip)?;
                self.cut(&prism(outline, turn, floor, deep + OVER)?);
            }
            15 => {
                self.add(&peg(2.0 * r, long, v3(0.0, 0.0, h))?);
                self.top += long;
            }
            16 => {
                self.add(&funnel(2.0 * r, r, 0.5 * long, v3(0.0, 0.0, h))?);
                self.top += 0.5 * long;
            }
            17 => {
                let options = RingOptions {
                    at: v3(0.0, 0.0, deep),
                    ..RingOptions::default()
                };
                self.cut(&torus(10.0, 0.4 * r, options)?);
            }
            18 => {
                let outer = peg(2.0 * r, deep + OVER, floor)?;
                self.cut(&outer.cut(&peg(r, deep + OVER, floor)?)?);
            }
            19 => {
                let size = v3(40.0, 40.0, long);
                self.cut(&block(
                    size,
                    BoxPosition::Corner(v3(3.0 * r, -20.0, h - long)),
                )?);
            }
            _ => {
                let size = v3(20.0, 2.0 * r, long);
                self.cut(&block(size, BoxPosition::Corner(v3(6.0, -r, 0.5 * h)))?);
            }
        }
        Ok(())
    }
}

impl MachinedPart {
    /// The part of a seed
    pub fn build(family: Machined, seed: u64) -> Result<Self, ShapeError> {
        let mut d = Dice::new(seed);
        let height = [5.0, 8.0, 12.0][d.row(3)];
        let blank = if family == Machined::Turned {
            3
        } else {
            d.pick(3)
        };
        let part = match blank {
            0 => block(
                v3(60.0, 40.0, height),
                BoxPosition::Corner(v3(-30.0, -20.0, 0.0)),
            )?,
            1 => peg(24.0, height, v3(0.0, 0.0, 0.0))?,
            2 => {
                let outline = Loop::soft_rectangle(60.0, 40.0, 6.0, 6.0)?;
                prism(outline, 0.0, v3(0.0, 0.0, 0.0), height)?
            }
            _ => peg(10.0, height, v3(0.0, 0.0, 0.0))?,
        };
        let mut bench = Bench {
            part,
            base: height,
            top: height,
            refused: 0,
        };
        let (first, kinds) = family.work();
        for _ in 0..2 + d.pick(6) {
            let kind = first + d.pick(kinds);
            bench.step(&mut d, kind)?;
        }
        let solid = match d.pick(4) {
            0 => bench.part.moved(Affine::turn_x(90.0))?,
            1 => bench.part.moved(d.place(50.0))?,
            _ => bench.part,
        };
        Ok(Self {
            solid,
            refused: bench.refused,
        })
    }
}
