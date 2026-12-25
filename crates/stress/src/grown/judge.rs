//! What must hold for parts from fields, by formulas and triangle counts that the kernel does not
//! know

use feruscad_kernel::{FieldErrorKind, Solid};

use super::{Grown, Trial};
use crate::dice::Dice;
use crate::judge::{Fault, Filed, in_file, surrounds};
use crate::truth::Truth;

/// Points in space and points of the surface that are compared with the exact shape
const LOOKS: usize = 60;

/// How far rounding may put an exact place off, in mm
const ROUNDING: f64 = 1e-3;

/// What the judge says about the parts of a seed
#[derive(Clone, Debug, Default)]
pub struct GrownVerdict {
    /// What is wrong with a part, by the name of the operation
    pub faults: Vec<(&'static str, Wrong)>,
    /// How many parts came out
    pub made: usize,
    /// How many parts were refused because something is too thin for the cells
    pub too_thin: usize,
    /// How many were refused because nothing is left
    pub nothing: usize,
    /// How many were refused for another reason
    pub refused: usize,
    /// How many points were compared with the exact shape
    pub samples: usize,
    /// How many parts cannot be written to a file as they are
    pub no_file: usize,
    /// The largest share of its promise that a part uses
    pub worst: f64,
}

/// What is wrong with a part
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrong {
    /// Its file does not hold a sound surface
    File(Fault),
    /// Points lie on the wrong side of the surface, by up to this many times the error that the
    /// part tells
    Side(f64),
    /// Points of the surface lie this many times the error that the part tells off the exact one
    Astray(f64),
}

/// Makes the parts of a seed and judges them. Nothing if what goes in is refused
pub fn grown_judge(family: Grown, seed: u64) -> Option<GrownVerdict> {
    let trials = family.trials(seed).ok()?;
    let mut v = GrownVerdict::default();
    for Trial { name, made, truth } in trials {
        match made {
            Ok(s) => {
                v.made += 1;
                match in_file(&s) {
                    Filed::Sound => {}
                    Filed::TouchesItself | Filed::TooThin => v.no_file += 1,
                    Filed::Wrong(faults) => {
                        v.faults
                            .extend(faults.into_iter().map(|f| (name, Wrong::File(f))));
                    }
                }
                if let Some(truth) = truth {
                    v.compare(name, &s, &truth, seed);
                }
            }
            Err(e) => match e.kind {
                FieldErrorKind::TooThin(_) => v.too_thin += 1,
                FieldErrorKind::Nothing => v.nothing += 1,
                _ => v.refused += 1,
            },
        }
    }
    Some(v)
}

impl GrownVerdict {
    fn compare(&mut self, name: &'static str, s: &Solid, truth: &Truth, seed: u64) {
        let error = s.most_grid_error() + ROUNDING;
        let mut d = Dice::new(seed ^ 0x5eed);
        let room = s.bounds();
        let (mut side, mut astray) = (0f64, 0f64);
        for i in 0..LOOKS {
            let t = s.triangles().nth(d.row(s.triangle_count()));
            let [a, b, c] = s.triangle(t.expect("the row is below the count"));
            let on = (a + b + c) * (1.0 / 3.0);
            astray = astray.max(truth.at(on).abs() / error);
            let at = if i % 3 == 0 {
                room.low
                    + feruscad_kernel::v3(
                        d.between(0.0, room.size().x),
                        d.between(0.0, room.size().y),
                        d.between(0.0, room.size().z),
                    )
            } else {
                on + d.shift(3.0 * error)
            };
            let exact = truth.at(at);
            if (exact < 0.0) != (surrounds(s, at) > 0.5) {
                side = side.max(exact.abs() / error);
            }
            self.samples += 2;
        }
        self.worst = self.worst.max(side).max(astray);
        if side > 1.0 {
            self.faults.push((name, Wrong::Side(side)));
        }
        if astray > 1.0 {
            self.faults.push((name, Wrong::Astray(astray)));
        }
    }
}
