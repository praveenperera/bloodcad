//! Whether a part stays where it stands while it prints

use feruscad_kernel::{Bounds, ON_BED, Solid, Triangle, V3, trig, v2};

use super::balance::Weight;
use super::file::Filed;
use super::{Outcome, inside_lying, mm, root};
use crate::part::Brim;
use crate::printer::Printer;
use crate::report::{Answer, Basis, Limits, Subject};
use crate::text::{brief, settled};
use feruscad_kernel::Id;

/// How firmly a piece of a part stands on the bed while it prints
#[derive(Clone, Copy)]
struct Foot {
    /// The side of a square foot that holds as well against a push from its weakest side, in mm
    side: f64,
    /// How high the piece is, in mm
    height: f64,
    /// The rectangle around the foot
    bounds: Bounds,
}

/// A nozzle that catches the top of a part pushes with the height as its lever, so a foot needs
/// this much section modulus in mm³ for each mm of height
///
/// It is a rule of thumb from 220 parts. Of those whose feet are below it, OrcaSlicer gives most a
/// brim by itself, and of the others only a few springs and chains with a low height
const FIRMNESS: f64 = 3.0;

/// A square of 1 mm has this section modulus over its corners, the weakest way, in mm³
const SQUARE: f64 = 0.117_851_130_197_757_92;

/// A piece up to this many times as high as its foot is wide does not tip
const SQUAT: f64 = 5.0;

/// The triangles of each piece that hangs together by its corners, in the order of their first ones
pub(super) fn pieces_of(s: &Solid) -> Vec<Vec<Triangle>> {
    let mut parent: Vec<usize> = (0..s.points().len()).collect();
    let corners = |t: Triangle| t.sides().map(|h| s.corners()[h].row());
    for t in s.triangles() {
        let [a, b, c] = corners(t);
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let from = root(&mut parent, from);
            let to = root(&mut parent, to);
            parent[from] = to;
        }
    }
    let mut number: Vec<Option<usize>> = vec![None; parent.len()];
    let mut out: Vec<Vec<Triangle>> = Vec::new();
    for t in s.triangles() {
        let first = root(&mut parent, corners(t)[0]);
        let i = *number[first].get_or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[i].push(t);
    }
    out
}

/// Whether a face lies on the bed
pub(super) fn is_on_bed(face: [V3; 3]) -> bool {
    face.iter().all(|p| p.z.abs() <= ON_BED)
}

impl Foot {
    /// The least side of the square foot that a piece of this height needs
    fn needed(self) -> f64 {
        trig::cbrt(self.height * FIRMNESS / SQUARE).min(self.height / SQUAT)
    }

    /// How firmly it stands for its height
    fn share(self) -> f64 {
        self.side / self.needed()
    }

    /// The foot of a piece that rests on these faces. None for faces without an area
    fn of(faces: &[[V3; 3]], height: f64) -> Option<Self> {
        let around = |p: V3| Bounds { low: p, high: p };
        let bounds = faces
            .iter()
            .flatten()
            .map(|&p| around(p))
            .reduce(Bounds::join)?;
        let o = bounds.center();
        // area, first and second moments seen from the middle of the box
        let (mut area, mut mx, mut my) = (0.0, 0.0, 0.0);
        let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
        for f in faces {
            let [a, b, c] = f.map(|p| p - o);
            let half = (b - a).cross(c - a).z.abs() / 2.0;
            let (sx, sy) = (a.x + b.x + c.x, a.y + b.y + c.y);
            area += half;
            mx += half * sx / 3.0;
            my += half * sy / 3.0;
            xx += half * (sx * sx + a.x * a.x + b.x * b.x + c.x * c.x) / 12.0;
            yy += half * (sy * sy + a.y * a.y + b.y * b.y + c.y * c.y) / 12.0;
            xy += half * (sx * sy + a.x * a.y + b.x * b.y + c.x * c.y) / 12.0;
        }
        if area.is_nan() || area <= 0.0 {
            return None;
        }
        let middle = v2(mx / area, my / area);
        xx -= area * middle.x * middle.x;
        yy -= area * middle.y * middle.y;
        xy -= area * middle.x * middle.y;
        let whole = xx * yy - xy * xy;
        if whole.is_nan() || whole <= 0.0 {
            return None;
        }
        // a push of 1 from the worst side pulls this much at a point of the foot, as when a beam
        // bends askew
        let most = faces.iter().flatten().fold(0.0_f64, |most, p| {
            let (x, y) = (p.x - o.x - middle.x, p.y - o.y - middle.y);
            most.max(v2((yy * x - xy * y) / whole, (xx * y - xy * x) / whole).len())
        });
        Some(Self {
            side: trig::cbrt(1.0 / most / SQUARE),
            height,
            bounds,
        })
    }
}

/// How each separate piece stands that touches the bed, on a part that lies on z = 0
fn feet(s: &Solid) -> Vec<Foot> {
    let mut resting: Vec<(Triangle, Vec<[V3; 3]>, f64)> = Vec::new();
    for own in pieces_of(s) {
        let on_bed = own.iter().filter(|&&t| is_on_bed(s.triangle(t)));
        let faces: Vec<[V3; 3]> = on_bed.clone().map(|&t| s.triangle(t)).collect();
        let Some(&first) = on_bed.clone().next() else {
            continue;
        };
        let height = own
            .iter()
            .flat_map(|&t| s.triangle(t))
            .fold(0.0_f64, |most, p| p.z.max(most));
        resting.push((first, faces, height));
    }
    // of two that stand alike, the one that rests on the first triangle is told about
    resting.sort_by_key(|&(first, ..)| first);
    resting
        .iter()
        .filter_map(|(_, faces, height)| Foot::of(faces, *height))
        .collect()
}

impl Filed<'_> {
    /// Whether the part stays where it stands while it prints
    ///
    /// There is one warning at most. Weight beside the foot comes first, since a part that is only
    /// tall may still print
    pub(super) fn check_standing(&self, printer: &Printer) -> Option<Answer> {
        // the piece that stands the least firmly for its height
        let foot = feet(&self.lying).into_iter().reduce(|worst, f| {
            if worst.share() <= f.share() { worst } else { f }
        });
        let (weight, basis) = match self.weight(printer) {
            Weight::Beside {
                balance,
                supports,
                missing,
            } => {
                // supports do nothing for a foot that is also too small, and all the other cures do
                let is_tall = foot.is_some_and(|f| !self.is_firm(f));
                return Some(self.beside(balance, supports && !is_tall, missing));
            }
            Weight::Supported => (
                ". Its weight is beside the foot, and the supports that it asks for hold that",
                Basis::Sampled,
            ),
            Weight::Over => ("", Basis::Exhaustive),
        };
        foot.map(|f| self.check_foot(f, weight, basis))
    }

    /// Whether the part asks for a brim, which holds a foot that is too small
    fn has_brim(&self) -> bool {
        matches!(self.piece.options.brim, Some(Brim::Auto | Brim::Width(_)))
    }

    fn is_firm(&self, f: Foot) -> bool {
        self.has_brim() || settled(f.side) >= settled(f.needed())
    }

    /// Whether the part stands firmly for its height
    fn check_foot(&self, f: Foot, weight: &str, basis: Basis) -> Answer {
        let (outcome, fault) = if self.is_firm(f) {
            (Outcome::Passed, "")
        } else {
            (
                Outcome::Warned,
                ". That is tall for its foot, so it may come loose or tip over while it prints. `print` lays it down, and a `brim`, automatic or 5 mm wide, holds it on the bed",
            )
        };
        // rounded down, as a foot that is just enough must not look too small
        let least = (f.needed() * 100.0).floor() / 100.0;
        let text = format!(
            "wide is the square foot that would hold as well as what lies on the bed, {}. The part is {} mm high{fault}{weight}",
            inside_lying(f.bounds),
            brief(f.height)
        );
        Answer {
            measured: Some(mm(settled(f.side))),
            limits: (!self.has_brim()).then(|| Limits::AtLeast(mm(least))),
            place: Some(f.bounds.center().into()),
            ..outcome.answer(basis, Subject::Foot, &[&self.piece.name], text)
        }
    }
}
