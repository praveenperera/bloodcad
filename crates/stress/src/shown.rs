//! The surfaces found in a file, against those that the part was made with
//!
//! The part and its file have the same triangles, and the part has the surface of each on record. So
//! each place of a found surface can be held against the true one

use feruscad_kernel::{ShapeError, Solid, Sureness, Surface, Triangle, V3};

use crate::machined::{Machined, MachinedPart};
use crate::stored::Digits;

/// What the search made of one part
#[derive(Debug, Default)]
pub struct ShownVerdict {
    /// How many round faces the part has
    pub faces: usize,
    /// Those that no surface was found for, over more than half of their area
    pub missed: Vec<String>,
    /// Found surfaces over a drawn curve or a many-sided wall, with every corner on them. No file tells
    /// such a wall from a round one
    pub alike: usize,
    /// Found surfaces that are not where the true ones are
    pub faults: Vec<String>,
}

/// How far a place is off a round surface, and the way straight out of it. `None` for another surface
fn gap(s: Surface, p: V3) -> Option<(f64, V3)> {
    let view = |through: V3, way: V3| {
        let along = (p - through).dot(way);
        let side = p - through - way * along;
        (along, side.len(), side.unit())
    };
    match s {
        Surface::Cylinder { axis, radius, .. } => {
            let (_, out, side) = view(axis.through, axis.direction.vector());
            Some((out - radius, side))
        }
        Surface::Cone { axis, degrees, .. } => {
            let way = axis.direction.vector();
            let (along, out, side) = view(axis.through, way);
            let (sin, cos) = feruscad_kernel::trig::sin_cos_degrees(degrees);
            Some((out * cos - along * sin, side * cos - way * sin))
        }
        Surface::Sphere { center, radius, .. } => {
            Some(((p - center).len() - radius, (p - center).unit()))
        }
        Surface::Torus {
            axis,
            ring_radius,
            tube_radius,
            ..
        } => {
            let (along, _, side) = view(axis.through, axis.direction.vector());
            let middle = axis.through + side * ring_radius;
            let from = p - middle;
            debug_assert!(along.is_finite());
            Some((from.len() - tube_radius, from.unit()))
        }
        Surface::Flat { .. } | Surface::Turned { .. } | Surface::Free | Surface::Unknown { .. } => {
            None
        }
    }
}

fn is_hollow(s: Surface) -> bool {
    match s {
        Surface::Cylinder { hollow, .. }
        | Surface::Cone { hollow, .. }
        | Surface::Sphere { hollow, .. }
        | Surface::Torus { hollow, .. } => hollow,
        _ => false,
    }
}

/// How far a found surface may lie from the true one, in mm. Rounding moves each corner by up to half
/// of the last digit, and a fit over a short arc strays several times as far
fn slack(digits: Digits) -> f64 {
    match digits {
        Digits::Binary => 1e-4,
        Digits::Decimal(places) => (0..places).fold(3.0, |s, _| s / 10.0),
    }
}

/// How far the curve that drawing programs write for a quarter of a circle runs from it, in mm, at the
/// 2 mm of the corners of these parts
const DRAWN: f64 = 6e-4;

fn area(s: &Solid, t: Triangle) -> f64 {
    let [a, b, c] = s.triangle(t);
    (b - a).cross(c - a).len() / 2.0
}

/// Holds the surfaces of a file against those that the part was made with
fn judged(made: &Solid, digits: Digits) -> Result<ShownVerdict, ShapeError> {
    let read = digits.of(made)?;
    let true_of = |t: Triangle| made.surface(made.face_numbers()[t]).expect("a face");
    let slack = slack(digits);
    let mut verdict = ShownVerdict::default();
    let mut left = vec![0.0; made.face_count()];
    let mut whole = left.clone();
    for t in made.triangles() {
        if gap(true_of(t), made.triangle(t)[0]).is_some() {
            let face = made.face_numbers()[t].index();
            whole[face] += area(made, t);
            left[face] += area(made, t);
        }
    }
    for f in read.find_surfaces(None)? {
        let (mut far, mut alike, mut own, mut worst) = (0.0, 0.0, 0.0, 0f64);
        let off = |p: V3| gap(f.surface, p).expect("a round surface").0.abs();
        for &t in &f.triangles {
            let size = area(made, t);
            own += size;
            let [a, b, c] = made.triangle(t);
            let middle = (a + b + c) * (1.0 / 3.0);
            if let Some((out, way)) = gap(true_of(t), middle) {
                // the true surface over the middle of the facet
                let found = off(middle - way * out);
                worst = worst.max(found);
                if found <= slack && is_hollow(true_of(t)) == is_hollow(f.surface) {
                    left[made.face_numbers()[t].index()] -= size;
                } else {
                    far += size;
                }
            } else {
                let gaps = [a, b, c].map(|p| gap(f.surface, p).expect("a round surface").0);
                let outside = gaps.into_iter().fold(0.0, f64::max);
                let under = gaps.into_iter().fold(0.0, |deep: f64, g| deep.max(-g));
                worst = worst.max(outside).max(under);
                // a cut leaves corners on the chord of a facet
                if outside <= slack.max(DRAWN) && under <= 1.3 * f.sag + slack {
                    alike += size;
                } else {
                    far += size;
                }
            }
        }
        verdict.alike += usize::from(alike > 0.5 * own);
        if f.sureness == Sureness::Sure && far > 0.01 * own {
            verdict.faults.push(format!(
                "{:?} with {} facets, {worst:.1e} mm off, {:.0} % of it wrong",
                f.surface,
                f.facets,
                100.0 * far / own
            ));
        }
    }
    for (face, (left, whole)) in left.into_iter().zip(whole).enumerate() {
        if whole > 0.0 {
            verdict.faces += 1;
            if left > 0.5 * whole {
                let own = made
                    .face_numbers()
                    .numbered()
                    .filter(|(_, f)| f.index() == face);
                let (t, count) = own.fold((None, 0), |(_, n), (t, _)| (Some(t), n + 1));
                let surface = t.map(true_of).expect("a face with an area");
                verdict.missed.push(format!(
                    "{surface:?} with {count} triangles, {whole:.4} mm²"
                ));
            }
        }
    }
    Ok(verdict)
}

/// Makes the part of a seed, and judges what its file shows. An error means that there is no such part,
/// or that the rounding of the file folds it
pub fn shown_judge(
    family: Machined,
    seed: u64,
    digits: Digits,
) -> Result<ShownVerdict, ShapeError> {
    judged(&MachinedPart::build(family, seed)?.solid, digits)
}
