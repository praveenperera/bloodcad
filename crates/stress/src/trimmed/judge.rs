//! What must hold for the solid of a trimmed body: it lies on the exact shape that the body was
//! made from

use std::collections::BTreeSet;

use feruscad_kernel::{TrimmedErrorKind, V2, V3, v2, v3};

use super::prism::Hole;
use super::sides::Side;
use super::{Trimmed, TrimmedCase};
use crate::dice::Dice;
use crate::judge::{Filed, in_file, surrounds};

/// How many exact places stand for each side of an outline
const PLACES: u32 = 200;
/// How far those can lie from the outline between them, in mm
const ON_SHAPE: f64 = 1e-3;
/// How many places in space a solid is compared at, and how many beside its facets
const LOOKS: usize = 40;

/// What the judge says about the solid of a seed
#[derive(Clone, Debug, Default)]
pub struct TrimmedVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// Whether the random numbers gave no surface
    pub is_unbuilt: bool,
    /// Whether a solid came out
    pub is_solid: bool,
    /// Whether it was refused for a reason that is true of it
    pub is_refused: bool,
    /// How many places were compared
    pub samples: usize,
}

/// The exact shape, by a rule that shares nothing with how the body is stored
pub(super) struct Truth {
    form: Form,
    faces: usize,
    euler: i64,
}

enum Form {
    Prism {
        outline: Vec<V2>,
        hole: Option<Hole>,
        z: f64,
        slope: V2,
    },
    Turned {
        /// The half of the cut beside the axis, with the first place after the last one
        outline: Vec<V2>,
        /// Whether the last piece of the outline is the axis and no surface
        ends_on_axis: bool,
        hole: Option<Hole>,
        stretch: [f64; 2],
    },
    Hill(Hill),
}

/// The height of a spline over a rectangle
pub(super) struct Hill {
    pub(super) size: [f64; 2],
    pub(super) degrees: [usize; 2],
    pub(super) knots: [Vec<f64>; 2],
    pub(super) heights: Vec<Vec<f64>>,
}

/// The share that a control has in a place, by its definition
fn share(knots: &[f64], i: usize, degree: usize, at: f64) -> f64 {
    if degree == 0 {
        let last = knots[knots.len() - 1];
        let is_end = at >= last && knots[i] < last && knots[i + 1] == last;
        return f64::from(u8::from(is_end || knots[i] <= at && at < knots[i + 1]));
    }
    let part = |top: f64, bottom: f64| if bottom > 0.0 { top / bottom } else { 0.0 };
    let rising = part(at - knots[i], knots[i + degree] - knots[i]);
    let falling = part(
        knots[i + degree + 1] - at,
        knots[i + degree + 1] - knots[i + 1],
    );
    let mut sum = 0.0;
    if rising != 0.0 {
        sum += rising * share(knots, i, degree - 1, at);
    }
    if falling != 0.0 {
        sum += falling * share(knots, i + 1, degree - 1, at);
    }
    sum
}

impl Hill {
    fn height(&self, x: f64, y: f64) -> f64 {
        let row = |way: usize, part: f64| -> Vec<f64> {
            let knots = &self.knots[way];
            let at = part.clamp(0.0, 1.0) * knots[knots.len() - 1];
            (0..knots.len() - self.degrees[way] - 1)
                .map(|i| share(knots, i, self.degrees[way], at))
                .collect()
        };
        let (us, vs) = (row(0, x / self.size[0]), row(1, y / self.size[1]));
        self.heights
            .iter()
            .zip(us)
            .map(|(hs, u)| hs.iter().zip(&vs).map(|(h, v)| h * u * v).sum::<f64>())
            .sum()
    }
}

/// How far a place is from a row of straight pieces
fn off_outline(p: V2, row: &[V2]) -> f64 {
    row.windows(2)
        .map(|e| {
            let way = e[1] - e[0];
            let long = way.dot(way);
            let t = if long > 0.0 {
                ((p - e[0]).dot(way) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            p.distance_to(e[0] + way * t)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Whether an outline that ends where it starts goes around a place
fn is_around(p: V2, row: &[V2]) -> bool {
    row.windows(2)
        .filter(|e| (e[0].y > p.y) != (e[1].y > p.y))
        .filter(|e| {
            let t = (p.y - e[0].y) / (e[1].y - e[0].y);
            e[0].x + (e[1].x - e[0].x) * t > p.x
        })
        .count()
        % 2
        == 1
}

impl Truth {
    pub(super) fn prism(
        sides: &[Side],
        hole: Option<Hole>,
        z: f64,
        slope: V2,
        faces: usize,
    ) -> Self {
        let mut outline: Vec<V2> = sides.iter().flat_map(|s| s.places(PLACES)).collect();
        outline.push(outline[0]);
        Self {
            faces,
            euler: if hole.is_some() { 0 } else { 2 },
            form: Form::Prism {
                outline,
                hole,
                z,
                slope,
            },
        }
    }

    pub(super) fn lathe(sides: &[Side], hole: Option<Hole>, faces: usize) -> Self {
        let (from, to) = (sides[0].from, sides[sides.len() - 1].to);
        let mut outline = vec![v2(0.0, from.y)];
        outline.extend(sides.iter().flat_map(|s| s.places(PLACES)));
        outline.extend([to, v2(0.0, to.y), v2(0.0, from.y)]);
        Self {
            faces,
            euler: if hole.is_some() { 0 } else { 2 },
            form: Form::Turned {
                outline,
                ends_on_axis: true,
                hole,
                stretch: [1.0; 2],
            },
        }
    }

    pub(super) fn turned(side: &Side, stretch: [f64; 2]) -> Self {
        let lids = [side.from, side.to].iter().filter(|p| p.x > 0.0).count();
        let mut out = Self::lathe(std::slice::from_ref(side), None, 1 + lids);
        if let Form::Turned { stretch: own, .. } = &mut out.form {
            *own = stretch;
        }
        out
    }

    /// An oval beside the axis
    pub(super) fn ring(center: V2, wide: f64, high: f64, stretch: [f64; 2]) -> Self {
        let around = Side {
            from: v2(1.0, 0.0),
            to: v2(1.0, 0.0),
            shape: super::sides::Shape::Round {
                center: v2(0.0, 0.0),
                hollow: false,
            },
        };
        let mut outline: Vec<V2> = around
            .places(4 * PLACES)
            .into_iter()
            .map(|p| center + v2(wide * p.x, high * p.y))
            .collect();
        outline.push(outline[0]);
        Self {
            faces: 1,
            euler: 0,
            form: Form::Turned {
                outline,
                ends_on_axis: false,
                hole: None,
                stretch,
            },
        }
    }

    pub(super) fn bumpy(hill: Hill) -> Self {
        Self {
            form: Form::Hill(hill),
            faces: 6,
            euler: 2,
        }
    }

    /// How much more than the real distance `gap` can tell
    fn spread(&self) -> f64 {
        match &self.form {
            Form::Turned {
                stretch: [a, b], ..
            } => a.max(*b).max(1.0) / a.min(*b).min(1.0),
            Form::Prism { .. } | Form::Hill(_) => 1.0,
        }
    }

    fn is_inside(&self, p: V3) -> bool {
        let flat = v2(p.x, p.y);
        let misses = |hole: &Option<Hole>| {
            let hole = hole.as_ref();
            hole.is_none_or(|h| flat.distance_to(h.center) > h.radius)
        };
        match &self.form {
            Form::Prism {
                outline,
                hole,
                z,
                slope,
            } => {
                let top = z + slope.dot(flat);
                p.z > 0.0 && p.z < top && is_around(flat, outline) && misses(hole)
            }
            Form::Turned {
                outline,
                hole,
                stretch,
                ..
            } => {
                let away = v2(p.x / stretch[0], p.y / stretch[1]).len();
                is_around(v2(away, p.z), outline) && misses(hole)
            }
            Form::Hill(h) => {
                let [wide, deep] = h.size;
                let is_over = p.x > 0.0 && p.x < wide && p.y > 0.0 && p.y < deep;
                is_over && p.z > 0.0 && p.z < h.height(p.x, p.y)
            }
        }
    }

    /// The least and the most that the surface, or a plane that carries a part of it, can be away
    fn gap(&self, p: V3) -> [f64; 2] {
        let flat = v2(p.x, p.y);
        let beside = |hole: &Option<Hole>| {
            let hole = hole.as_ref();
            hole.map_or(f64::INFINITY, |h| {
                (flat.distance_to(h.center) - h.radius).abs()
            })
        };
        match &self.form {
            Form::Prism {
                outline,
                hole,
                z,
                slope,
            } => {
                let top = (p.z - z - slope.dot(flat)).abs() / v2(1.0, slope.len()).len();
                let off = off_outline(flat, outline).min(beside(hole));
                [off.min(p.z.abs()).min(top); 2]
            }
            Form::Turned {
                outline,
                ends_on_axis,
                hole,
                stretch: [a, b],
            } => {
                let away = v2(p.x / a, p.y / b).len();
                let surface = outline.len() - usize::from(*ends_on_axis);
                let off = off_outline(v2(away, p.z), &outline[..surface]);
                [
                    (off * a.min(*b).min(1.0)).min(beside(hole)),
                    (off * a.max(*b).max(1.0)).min(beside(hole)),
                ]
            }
            Form::Hill(h) => {
                let [wide, deep] = h.size;
                let walls = [p.x, p.x - wide, p.y, p.y - deep, p.z].map(f64::abs);
                let wall = walls.into_iter().fold(f64::INFINITY, f64::min);
                let over = |x: f64, y: f64| h.height(p.x + x, p.y + y);
                let up = (p.z - over(0.0, 0.0)).abs();
                // the steepest slope around, as the nearest place can be to the side
                let step = 1e-3;
                let slope = v2(
                    over(step, 0.0) - over(-step, 0.0),
                    over(0.0, step) - over(0.0, -step),
                )
                .len()
                    / (2.0 * step);
                [
                    wall.min(up / (1.0 + slope) / 2.0),
                    wall.min(up / v2(1.0, slope).len()),
                ]
            }
        }
    }
}

/// Makes the solid of a seed and judges it
pub fn trimmed_judge(family: Trimmed, seed: u64) -> TrimmedVerdict {
    let mut v = TrimmedVerdict::default();
    match family.case(seed) {
        Ok(c) => v.judge(&c, seed),
        Err(_) => v.is_unbuilt = true,
    }
    v
}

impl TrimmedVerdict {
    fn fault(&mut self, text: impl Into<String>) {
        self.faults.push(text.into());
    }

    fn judge(&mut self, c: &TrimmedCase, seed: u64) {
        match c.body.off(c.tolerance) {
            // sewing moves corners by less than what it reaches
            Ok(off) if off < 1e-5 => {}
            Ok(off) => self.fault(format!("an edge misses its face by {off}")),
            Err(e) => self.fault(format!("nobody knows how far edges are off: {e}")),
        }
        let s = match c.body.to_solid(c.tolerance) {
            Ok(s) => s,
            Err(e) => {
                self.is_refused = true;
                let is_reason =
                    c.is_unclear && matches!(e.kind, TrimmedErrorKind::EitherSide { .. });
                if !is_reason {
                    self.fault(format!("refused: {e}"));
                }
                return;
            }
        };
        self.is_solid = true;
        match in_file(&s) {
            Filed::Sound => {}
            Filed::TouchesItself => self.fault("touches itself"),
            Filed::TooThin => self.fault("too thin for a file"),
            Filed::Wrong(faults) => self.fault(format!("{faults:?}")),
        }
        // joined faces leave numbers behind that nobody uses
        let used: BTreeSet<_> = s.face_numbers().iter().collect();
        let own = (s.shell_count(), s.euler(), used.len());
        let wanted = (1, c.truth.euler, c.truth.faces);
        if own != wanted {
            self.fault(format!("has {own:?} and not {wanted:?}"));
        }
        let [x, y, z, origin] = c.frame.columns();
        let local = |p: V3| {
            let from = p - origin;
            v3(from.dot(x), from.dot(y), from.dot(z))
        };
        let chord = c.chord;
        let worst = |places: &mut dyn Iterator<Item = V3>| {
            places.map(|p| c.truth.gap(local(p))[1]).fold(0.0, f64::max)
        };
        let corner = worst(&mut s.points().iter().copied());
        // where the corners of two rims do not face each other, a seam meets one of them between two
        // places
        let most = if c.is_apart { chord } else { ON_SHAPE };
        if corner > most {
            self.fault(format!("a corner is {corner} off"));
        }
        let middles: Vec<V3> = s
            .places()
            .map(|t| (t[0] + t[1] + t[2]) * (1.0 / 3.0))
            .collect();
        let middle = worst(&mut middles.iter().copied());
        if middle > 1.6 * chord * c.truth.spread() {
            self.fault(format!("a facet is {middle} off"));
        }
        self.samples += s.points().len() + middles.len();

        let mut d = Dice::new(seed ^ 0x5eed);
        let (low, size) = (s.bounds().low, s.bounds().size());
        let mut looks: Vec<V3> = (0..LOOKS)
            .map(|_| {
                let part = [(); 3].map(|()| d.between(-0.1, 1.1));
                low + v3(size.x * part[0], size.y * part[1], size.z * part[2])
            })
            .collect();
        for i in 0..LOOKS {
            let row = d.row(middles.len());
            let [a, b, c] = s.places().nth(row).expect("the row is below the count");
            let out = (b - a).cross(c - a).unit();
            let side = if i % 2 == 0 { 2.5 } else { -2.5 };
            looks.push(middles[row] + out * (side * chord));
        }
        for p in looks {
            let own = local(p);
            if c.truth.gap(own)[0] < 1.7 * chord {
                continue;
            }
            self.samples += 1;
            let turns = surrounds(&s, p);
            let wanted = f64::from(u8::from(c.truth.is_inside(own)));
            if (turns - wanted).abs() > 0.01 {
                self.fault(format!("surrounds {own:?} {turns} times"));
                return;
            }
        }
    }
}
