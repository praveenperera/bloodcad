//! Solids that get fewer triangles, against the solid they were and what the kernel says of them

use feruscad_check::{Limits, Mesh as Judge, read_bytes};
use feruscad_kernel::{
    Affine, BoxPosition, FewerOptions, FileError, FileMesh, Id, Loop, Mesh, ORIGIN, Profile,
    RingOptions, RoundOptions, Sampling, ShapeError, SimplifyErrorKind, Solid, Tolerance, block,
    cone, cylinder, extrude, sphere, v2, v3,
};

use crate::cases::{Case, Family};
use crate::dice::Dice;

/// The solids of a run
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thinned {
    /// The union and the cut of a pair, each also from a grid and with every point out of place
    Pair(Family),
    /// Two bodies a hair apart, one of which points at the other
    Gaps,
}

impl Thinned {
    /// Every kind
    pub fn all() -> Vec<Self> {
        let pairs = Family::ALL.into_iter().map(Self::Pair);
        pairs.chain([Self::Gaps]).collect()
    }

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Pair(family) => family.name(),
            Self::Gaps => "gaps",
        }
    }

    /// The solids of a seed, none when the shapes themselves cannot be made
    ///
    /// A grid has at least `cells` cells along the longest side, and up to twice as many
    pub fn solids(self, seed: u64, cells: u64) -> Vec<ThinnedPart> {
        match self {
            Self::Pair(family) => pair_parts(family, seed, cells),
            Self::Gaps => gap_part(seed).into_iter().collect(),
        }
    }
}

/// A solid, and how it gets fewer triangles
pub struct ThinnedPart {
    /// What it is
    pub label: &'static str,
    /// The solid as it is
    pub solid: Solid,
    /// How far its surface may move, in mm
    pub within: f64,
    /// Which edges count as sharp
    pub options: FewerOptions,
    /// How far apart its two bodies are, if that is what the part is about
    pub gap: Option<f64>,
}

/// The same solid with every point up to `by` mm out of place, as from a scanner
fn roughened(s: &Solid, by: f64, d: &mut Dice) -> Result<Solid, ShapeError> {
    let points = s.points().iter().map(|&p| p + d.shift(by)).collect();
    let corners: Vec<u32> = s.corners().iter().map(|c| c.row() as u32).collect();
    let (triangles, _) = corners.as_chunks();
    Mesh::new(points, triangles.to_vec())?.to_solid()
}

fn pair_solids(family: Family, seed: u64, cells: u64) -> Vec<(&'static str, Solid)> {
    let Ok(Case { p, q }) = Case::build(family, seed) else {
        return Vec::new();
    };
    let mut d = Dice::new(seed ^ 77);
    let mut out = Vec::new();
    for ([plain, dense, rough], made) in [
        (
            ["union", "union as a field", "union as a scan"],
            p.union(&q),
        ),
        (["cut", "cut as a field", "cut as a scan"], p.cut(&q)),
    ] {
        let Ok(s) = made else { continue };
        out.push((plain, s.clone()));
        let Ok(grid) = Sampling::across((cells + d.pick(cells)) as usize) else {
            continue;
        };
        let Ok(field) = s.to_field(grid).and_then(|f| f.to_solid()) else {
            continue;
        };
        let step = s.bounds().size().len() / 40.0;
        let by = step * d.between(0.01, 0.1);
        let scan = roughened(&field, by, &mut d);
        out.push((dense, field));
        out.extend(scan.ok().map(|s| (rough, s)));
    }
    out
}

fn pair_parts(family: Family, seed: u64, cells: u64) -> Vec<ThinnedPart> {
    let mut d = Dice::new(seed ^ 5);
    let parts = pair_solids(family, seed, cells).into_iter();
    parts
        .map(|(label, solid)| ThinnedPart {
            label,
            within: (solid.bounds().size().len() * d.tiny(-4.0, -1.5)).clamp(1e-4, 10.0),
            solid,
            options: FewerOptions::default(),
            gap: None,
        })
        .collect()
}

/// Two bodies a hair apart, of which one points at the other with a corner, an edge or a face
fn close_bodies(d: &mut Dice, gap: f64) -> Result<[Solid; 2], ShapeError> {
    let coarse = d.between(0.05, 0.5);
    let tolerance = Tolerance::new(coarse, d.between(12.0, 60.0))?;
    let outer = d.between(3.0, 10.0);
    let middle = BoxPosition::Center(ORIGIN);
    let around = RoundOptions {
        tolerance,
        ..RoundOptions::default()
    };
    let round = match d.pick(3) {
        0 => sphere(
            outer,
            RingOptions {
                tolerance,
                ..RingOptions::default()
            },
        )?,
        1 => {
            let at = v3(0.0, 0.0, -3.0);
            cylinder(outer, 6.0, RoundOptions { at, ..around })?
        }
        _ => block(v3(outer, outer, 6.0), middle)?,
    };
    let is_inside = d.one_in(2);
    let first = if is_inside {
        block(v3(24.0, 24.0, 24.0), middle)?.cut(&round)?
    } else {
        round
    };
    let size = if is_inside { outer / 8.0 } else { outer };
    let pointed = match d.pick(3) {
        0 => {
            let y = size * d.between(0.05, 1.0);
            block(v3(size, y, size * d.between(0.05, 1.0)), middle)?
        }
        1 => cone(size * d.between(0.02, 1.0), 0.0, size, around)?,
        _ => {
            let low = v2(size, -size * d.between(0.01, 0.6));
            let high = v2(size, size * d.between(0.01, 0.6));
            let wedge = Loop::polygon(&[v2(0.0, 0.0), low, high])?;
            extrude(&Profile::new(wedge)?, size, Tolerance::STANDARD)?
        }
    };
    let turn = Affine::turn_x(d.between(0.0, 360.0));
    let second = pointed.moved(turn.then(Affine::turn_z(d.between(0.0, 360.0))))?;
    let aside = if is_inside {
        second.bounds().center() * -1.0
    } else {
        d.shift(1.0).unit() * 40.0
    };
    let second = second.moved(Affine::shift(aside))?;
    let near = first.closest_points(&second)?;
    let way = near.first - near.second;
    let second = second.moved(Affine::shift(way * (1.0 - gap / near.distance)))?;
    Ok([first, second])
}

fn gap_part(seed: u64) -> Option<ThinnedPart> {
    let mut d = Dice::new(seed ^ 91);
    let gap = d.between(0.05, 0.8);
    let [first, second] = close_bodies(&mut d, gap).ok()?;
    Some(ThinnedPart {
        label: "two bodies",
        solid: first.union(&second).ok()?,
        within: gap * d.between(0.2, 4.0),
        options: FewerOptions {
            sharp: d.between(20.0, 90.0),
        },
        gap: Some(gap),
    })
}

/// What became of one solid
#[derive(Clone, Debug, PartialEq)]
pub enum ThinnedVerdict {
    /// It is as close and as clean as the kernel says, and lost this many triangles
    Right {
        /// How many are gone
        gone: usize,
    },
    /// The kernel refused
    Refused(SimplifyErrorKind),
    /// It is not what the kernel says
    Wrong(String),
}

/// The surface as a file has it, or nothing for a solid that no file can hold
fn filed(s: &Solid) -> Result<Option<Judge>, FileError> {
    let bytes = FileMesh::new([s])?.to_stl();
    let read = read_bytes(&bytes, "solid.stl", &Limits::USUAL).unwrap_or_default();
    Ok(read.into_iter().next().map(|m| m.mesh))
}

/// How exactly a distance is measured, as a share of the allowed one
const EXACT: f64 = 0.02;

/// What is wrong with a solid that is said to be at most `farthest` mm from the one of the part
///
/// The distances come from `feruscad-check`, which has its own files, trees and bounds
pub fn fault_of(part: &ThinnedPart, new: &Solid, farthest: f64) -> Option<String> {
    let old = &part.solid;
    if new.shell_count() != old.shell_count() || new.euler() != old.euler() {
        return Some("holes or bodies changed".into());
    }
    if farthest.is_nan() || farthest > part.within {
        return Some(format!("{farthest} mm is more than allowed"));
    }
    let swept = old.area() * farthest * 1.1 + 1e-6;
    let (before, after) = (old.volume(), new.volume());
    if (after - before).abs() > swept {
        return Some(format!("volume {before} became {after}"));
    }
    if let Some(gap) = part.gap {
        // a judge runs without a budget
        let bodies = new.bodies().expect("nobody stops it");
        let [a, b] = &bodies[..] else {
            return Some(format!("{} bodies are left", bodies.len()));
        };
        let left = a.closest_points(b).expect("nobody stops it").distance;
        if left < gap / 2.0 - 1e-6 {
            return Some(format!("a gap of {gap} mm became {left}"));
        }
    }
    // a wall thinner than the rounding in files, as in the old solid
    let Ok(Some(before)) = filed(old) else {
        return None;
    };
    let after = match filed(new) {
        Ok(Some(mesh)) => mesh,
        Ok(None) => return Some("its file cannot be read".into()),
        Err(e) => return Some(format!("only the old solid fits into a file: {e}")),
    };
    let report = after.report();
    if !report.is_clean() && before.report().is_clean() {
        return Some(format!("not clean: {:?}", report.faults()));
    }
    // files round to 32 bits, which moves points more the farther they are from the origin
    let bounds = old.bounds();
    let blur = 1e-5 + 2.0 * bounds.low.len().max(bounds.high.len()) / 8_388_608.0;
    let allowed = farthest + blur;
    let off = |from: &Judge, to: &Judge, which: &str| {
        let far = from.farthest_from(to, allowed, (EXACT * part.within).max(blur));
        match far {
            Ok(far) if far.at_least <= allowed => None,
            Ok(far) => Some(format!(
                "the {which} surface is {} mm away, not {farthest}",
                far.at_least
            )),
            Err(e) => Some(format!("the {which} surface: {e}")),
        }
    };
    off(&before, &after, "old").or_else(|| off(&after, &before, "new"))
}

/// Takes triangles from a solid and judges what is left
pub fn thinned_judge(part: &ThinnedPart) -> ThinnedVerdict {
    let made = part.solid.with_fewer_triangles(part.within, &part.options);
    let made = match made {
        Ok(made) => made,
        Err(e) => return ThinnedVerdict::Refused(e.kind),
    };
    let before = part.solid.triangle_count();
    if made.removed + made.solid.triangle_count() != before {
        return ThinnedVerdict::Wrong(format!("counted {} triangles", made.removed));
    }
    match fault_of(part, &made.solid, made.farthest) {
        Some(fault) => ThinnedVerdict::Wrong(fault),
        None => ThinnedVerdict::Right { gone: made.removed },
    }
}
