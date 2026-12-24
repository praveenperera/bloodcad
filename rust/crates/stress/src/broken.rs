//! Parts whose triangles were damaged in a known way, and what a repair makes of them

use bloodcad_kernel::{
    Affine, BoxPosition, Mesh, Plane, PlaneName, RepairErrorKind, RepairOptions, RingOptions,
    ShapeError, Solid, V3, block, sphere, v3,
};

use crate::dice::Dice;
use crate::machined::{Machined, MachinedPart};
use crate::truth::Truth;

/// What happened to the triangles
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    /// No two triangles share a point any more, some are turned over and some come twice
    Cracked,
    /// Edges have a point in the middle on one side only
    Split,
    /// Triangles are missing, one by one or around a corner
    Holed,
    /// Triangles hang on some edges
    Flapped,
    /// A flat wall inside cuts the part in two
    Walled,
    /// Two parts run into each other, and one can be inside out
    Heaped,
    /// Triangles below a height are missing or turned over, and the part is cut there
    Sawn,
    /// Some triangles around a hollow are turned over, and the whole file can be inside out
    Hollow,
}

impl Damage {
    /// Every kind
    pub const ALL: [Self; 8] = [
        Self::Cracked,
        Self::Split,
        Self::Holed,
        Self::Flapped,
        Self::Walled,
        Self::Heaped,
        Self::Sawn,
        Self::Hollow,
    ];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Cracked => "cracked",
            Self::Split => "split",
            Self::Holed => "holed",
            Self::Flapped => "flapped",
            Self::Walled => "walled",
            Self::Heaped => "heaped",
            Self::Sawn => "sawn",
            Self::Hollow => "hollow",
        }
    }
}

/// Points of loose triangles move by at most this along each axis, so no two that were one are
/// farther apart than the 0.001 mm that a repair welds
const CRACK: f64 = 0.000_25;

/// A damaged part, and the solid that a right repair gives
pub struct BrokenPart {
    /// The triangles as they are
    pub mesh: Mesh,
    /// How to repair them
    pub options: RepairOptions,
    /// What was there before, or what a cut or union of sound solids gives
    pub whole: Solid,
    /// Whether the triangles look the same as those of another part. One of two bodies is inside out,
    /// and a surface lies in it that could be its cavity, or most triangles around a hollow say that it
    /// is a body
    pub is_ambiguous: bool,
}

fn turned([a, b, c]: [V3; 3]) -> [V3; 3] {
    [a, c, b]
}

/// Triangles that share no point
fn loose(places: &[[V3; 3]]) -> Result<Mesh, ShapeError> {
    let ids = (0..places.len() as u32).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]);
    Mesh::new(places.as_flattened().to_vec(), ids.collect())
}

/// A height somewhere in the middle of a solid, and a block that reaches from there down
fn level(s: &Solid, d: &mut Dice) -> Result<(f64, Solid), ShapeError> {
    let bounds = s.bounds();
    let z = bounds.low.z + d.between(0.3, 0.7) * (bounds.high.z - bounds.low.z);
    let corner = BoxPosition::Corner(v3(-500.0, -500.0, z - 1000.0));
    Ok((z, block(v3(1000.0, 1000.0, 1000.0), corner)?))
}

/// Whether a surface of one solid lies inside another solid as a whole
fn holds_some(outer: &Solid, inner: &Solid) -> bool {
    let truth = Truth::solid(outer);
    inner.surfaces().iter().any(|m| {
        let step = m.points().len().div_ceil(SPOTS);
        m.points().iter().step_by(step).all(|&p| truth.at(p) < 0.0)
    })
}

impl BrokenPart {
    /// The part of a seed. Fails when the sound one cannot be made
    pub fn build(damage: Damage, seed: u64) -> Result<Self, ShapeError> {
        let part = MachinedPart::build(Machined::Mixed, seed)?.solid;
        let mut d = Dice::new(seed);
        let given: Vec<[V3; 3]> = part.places().collect();
        let mut places = Vec::with_capacity(given.len());
        let mut options = RepairOptions::default();
        let undoubted = RepairOptions {
            largest_hole: 1000.0,
            largest_doubt: f64::INFINITY,
            ..options
        };
        let mut whole = None;
        let mut is_ambiguous = false;
        let mesh = match damage {
            Damage::Cracked => {
                for t in given {
                    let is_turned = d.one_in(5);
                    let moved = t.map(|p| p + d.shift(CRACK));
                    places.push(if is_turned { turned(moved) } else { moved });
                    if d.one_in(20) {
                        places.push(if d.one_in(2) { turned(moved) } else { moved });
                    }
                }
                loose(&places)?
            }
            Damage::Split => {
                for t in given {
                    if d.one_in(4) {
                        let k = d.row(3);
                        let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
                        let m = a + (b - a) * d.between(0.2, 0.8);
                        places.extend([[a, m, c], [m, b, c]]);
                    } else {
                        places.push(t);
                    }
                }
                Mesh::from_places(&places)?
            }
            Damage::Holed => {
                options = undoubted;
                places = given;
                for _ in 0..1 + d.pick(3) {
                    let t = places[d.row(places.len())];
                    if d.one_in(2) {
                        places.retain(|&other| other != t);
                    } else {
                        let reach = d.between(0.0, 3.0);
                        places.retain(|other| !other.iter().any(|&p| (p - t[0]).len() <= reach));
                    }
                    if places.is_empty() {
                        break;
                    }
                }
                Mesh::from_places(&places)?
            }
            Damage::Flapped => {
                options = undoubted;
                places = given;
                for _ in 0..1 + d.pick(2) {
                    let t = places[d.row(places.len())];
                    let k = d.row(3);
                    let flap = [t[k], t[(k + 1) % 3], t[k] + d.shift(5.0)];
                    places.push(if d.one_in(2) { turned(flap) } else { flap });
                }
                Mesh::from_places(&places)?
            }
            Damage::Walled => {
                options = undoubted;
                let (z, below) = level(&part, &mut d)?;
                places.extend(part.intersect(&below)?.places());
                let is_wall = |t: &[V3; 3]| t.iter().all(|p| (p.z - z).abs() <= 1e-9);
                places.extend(part.cut(&below)?.places().filter(|t| !is_wall(t)));
                Mesh::from_places(&places)?
            }
            Damage::Heaped => {
                let other = MachinedPart::build(Machined::Mixed, seed + 1)?.solid;
                let other = other.moved(Affine::shift(d.shift(10.0)))?;
                whole = Some(part.union(&other)?);
                places = given;
                let is_turned = d.one_in(2);
                is_ambiguous =
                    is_turned && (holds_some(&part, &other) || holds_some(&other, &part));
                places.extend(
                    other
                        .places()
                        .map(|t| if is_turned { turned(t) } else { t }),
                );
                loose(&places)?
            }
            Damage::Sawn => {
                let (z, below) = level(&part, &mut d)?;
                options.cut = Some(Plane::named(PlaneName::Xy, z)?);
                whole = Some(part.cut(&below)?);
                for t in given {
                    let is_below = t.iter().all(|p| p.z < z);
                    if !(is_below && d.one_in(3)) {
                        places.push(if d.one_in(5) { turned(t) } else { t });
                    }
                }
                Mesh::from_places(&places)?
            }
            Damage::Hollow => {
                options = undoubted;
                let at = part.bounds().center() + d.shift(3.0);
                let size = d.between(0.5, 4.0);
                let core = if d.one_in(2) {
                    block(v3(size, size, size), BoxPosition::Center(at))?
                } else {
                    let round = RingOptions {
                        at,
                        ..RingOptions::default()
                    };
                    sphere(size, round)?
                };
                let hollow = part.cut(&core)?;
                let is_lining = |t: &[V3; 3]| {
                    core.places()
                        .any(|c| c.contains(&t[0]) && c.contains(&t[1]) && c.contains(&t[2]))
                };
                let share = d.between(0.0, 1.0);
                let area = |[a, b, c]: [V3; 3]| (b - a).cross(c - a).len();
                let (mut lining, mut over) = (0.0, 0.0);
                let is_inside_out = d.one_in(2);
                for t in hollow.places() {
                    let mut is_turned = false;
                    if is_lining(&t) {
                        lining += area(t);
                        is_turned = d.between(0.0, 1.0) < share;
                        if is_turned {
                            over += area(t);
                        }
                    }
                    places.push(if is_turned == is_inside_out {
                        t
                    } else {
                        turned(t)
                    });
                }
                is_ambiguous = over >= 0.75 * lining && holds_some(&part, &core);
                whole = Some(hollow);
                Mesh::from_places(&places)?
            }
        };
        Ok(Self {
            mesh,
            options,
            whole: whole.unwrap_or(part),
            is_ambiguous,
        })
    }
}

/// How a repair of a damaged part ended
#[derive(Clone, Debug, PartialEq)]
pub enum BrokenVerdict {
    /// As it should be
    Right,
    /// Off by no more than the volume that the report leaves open
    Doubted,
    /// Another part, but nothing in the triangles tells. A boss that is gone as a whole leaves a flat
    /// hole in a flat face, and a body in one that is inside out looks like its cavity
    Untold,
    /// Refused with a reason
    Refused(RepairErrorKind),
    /// Not the part that it should be
    Wrong(String),
}

/// How many corners of each solid are held against the surface of the other
const SPOTS: usize = 40;

/// The farthest that some corners of a solid lie from the surface of another one
fn farthest(from: &Solid, to: &Solid) -> f64 {
    let truth = Truth::solid(to);
    let step = from.points().len().div_ceil(SPOTS);
    let corners = from.points().iter().step_by(step);
    corners.fold(0.0, |far, &p| truth.at(p).abs().max(far))
}

/// Repairs a damaged part and holds the result against the sound one
pub fn broken_judge(damage: Damage, seed: u64) -> Result<BrokenVerdict, ShapeError> {
    let BrokenPart {
        mesh,
        options,
        whole,
        is_ambiguous,
    } = BrokenPart::build(damage, seed)?;
    let made = match mesh.repair(&options) {
        Ok(made) => made,
        Err(e) => return Ok(BrokenVerdict::Refused(e.kind)),
    };
    let s = made.solid;
    let off = s.volume() - whole.volume();
    // no point lies farther off than it was moved: by the damage, by welding, or onto the cut
    let moved = made.report.farthest_move
        + match damage {
            Damage::Cracked => CRACK,
            Damage::Sawn => 0.001,
            _ => 0.0,
        };
    // an edge is cut at a point up to 0.001 mm beside it, which adds a sliver
    let slivers = 0.001 * made.report.split_edges as f64;
    let slack = moved * whole.area() + slivers + 1e-9 * whole.volume() + 1e-6;
    // where two faces lean by a few degrees, their common corner moves along them many times as far
    let reach = 10.0 * moved + 1e-4;
    if let Some(place) = s.self_crossing() {
        return Ok(BrokenVerdict::Wrong(format!("crosses itself at {place:?}")));
    }
    // covers use the corners of the rim, so none of them can lie elsewhere
    let far = farthest(&s, &whole);
    if far > reach {
        if is_ambiguous {
            return Ok(BrokenVerdict::Untold);
        }
        return Ok(BrokenVerdict::Wrong(format!("a corner {far:.4} mm off")));
    }
    let doubt = made.report.volume_doubt;
    if off.abs() <= slack {
        // a cut at a slope can leave a tip that is thinner than what a repair moves
        let thinnest = |b: &Solid| {
            let size = b.bounds().size();
            size.x.min(size.y).min(size.z)
        };
        let bodies = whole.bodies();
        let real = bodies.iter().filter(|b| thinnest(b) > moved);
        let far = real.map(|b| farthest(b, &s)).fold(0.0, f64::max);
        // a hole at a corner takes the corner away, and the doubt has to say so
        if far > reach && doubt <= slack {
            return Ok(BrokenVerdict::Wrong(format!(
                "misses a corner by {far:.4} mm"
            )));
        }
        return Ok(BrokenVerdict::Right);
    }
    if off.abs() <= doubt + slack {
        return Ok(BrokenVerdict::Doubted);
    }
    if is_ambiguous || damage == Damage::Holed && doubt <= slack {
        return Ok(BrokenVerdict::Untold);
    }
    Ok(BrokenVerdict::Wrong(format!(
        "{off:.3} mm³ off, with {doubt:.3} left open of {:.1}",
        whole.volume()
    )))
}
