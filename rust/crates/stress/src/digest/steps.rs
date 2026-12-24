//! The bytes of STEP files

use bloodcad_files::{
    PartName, RoundFaces, StepChild, StepGroup, StepPart, StepWriteError, write_step,
};
use bloodcad_kernel::{Affine, Color, Painted, Placement, Solid, v3};

use super::Hash;
use crate::cases::Family;
use crate::steps::step_solids;

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};
const BLUE: Color = Color {
    red: 0,
    green: 0,
    blue: 255,
};

fn named<'a>(name: &str, shape: &'a Painted, places: Vec<Placement>) -> StepChild<'a> {
    StepChild::Part(StepPart {
        name: name.parse().unwrap_or_default(),
        shape,
        places,
    })
}

fn digest_step(name: &str, children: Vec<StepChild>) -> String {
    let name: PartName = name.parse().unwrap_or_default();
    match write_step(&StepGroup { name, children }, RoundFaces::Facets) {
        Ok(f) => {
            let mut h = Hash::new();
            for b in f.text().bytes() {
                h.add(u64::from(b));
            }
            h.number(f.off);
            let done = h.done("", f.text().len());
            format!("{} {} {done}", f.bodies, f.faces)
        }
        Err(StepWriteError::Empty) => "Empty".into(),
        Err(StepWriteError::Faces(e)) => e.to_string(),
        Err(StepWriteError::TooThin(at)) => {
            let mut h = Hash::new();
            h.place(at);
            h.done("TooThin", 0)
        }
        Err(StepWriteError::OverBudget(limit)) => limit.to_string(),
    }
}

/// Files with the solids of a case, one with a color on some faces, and one with two parts at
/// several places
pub fn digest_steps(family: Family, seed: u64) -> String {
    let solids = step_solids(family, seed);
    let still = || vec![Placement::STILL];
    let mut out: Vec<String> = solids
        .iter()
        .map(|(what, s)| {
            let file = digest_step("part", vec![named("part", &s.painted(), still())]);
            format!("{what} {file}")
        })
        .collect();
    let find = |name: &str| {
        solids
            .iter()
            .find(|(what, _)| *what == name)
            .map(|(_, s)| s)
    };
    let red = |s: &Solid| s.painted().with_color(RED);
    if let (Some(p), Some(q)) = (find("cut"), find("both")) {
        let blue = q.painted().with_color(BLUE);
        if let Ok(joined) = red(p).union(&blue) {
            let file = digest_step("part", vec![named("painted", &joined, still())]);
            out.push(format!("painted {file}"));
        }
        let moved = Affine::turn_z(30.0).then(Affine::shift(v3(1.0, -2.0, 0.3)));
        if let Ok(place) = Placement::new(moved) {
            let red = red(p);
            let parts = vec![
                named("one", &red, vec![Placement::STILL, place]),
                named("two", &blue, vec![place.inverse()]),
            ];
            out.push(format!("group {}", digest_step("both of them", parts)));
        }
    }
    out.join(" | ")
}
