//! Cuts a part into pieces that a bed can hold, and lines them up again with joints
//!
//! Each seam cuts everything that its plane goes through. The part is cut twice: first without
//! joints, to see which pieces touch and how much room is there, and then with the joints in
//! place, where each side of a seam is one cut with a tool that has all of its joints

mod finish;
mod outline;
mod pins;
mod prints;
mod shaft;
mod tails;
mod touch;

#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Arc;

use feruscad_kernel::{
    self as kernel, Affine, BoxPosition, Direction, Id, Plane, ShapeError, Table, V2, V3, block,
    in_parallel, v3,
};
use feruscad_units::Length;

use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::filament::Filament;
use crate::joint::{Joint, Seam};
use crate::name::Name;
use crate::part::PartOptions;
use crate::piece::{PieceSet, undone};
use crate::place::Move;
use crate::printer::Printer;

use pins::{Pin, PinTool};
use tails::{Tail, TailTool};
use touch::{Touch, rims};

/// Points this close to a plane are on it. Cuts at an angle round their points
const ON_PLANE: f64 = 1e-5;

/// How much farther a tail or pin goes than the material that it joins, so that no two faces only
/// touch
const LAP: f64 = 1.0;

/// The sides of a seam
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Half {
    /// The normal of the plane points away from it
    Behind,
    /// The normal of the plane points into it
    Front,
}

/// A piece before it is a part
#[derive(Clone)]
struct Cell {
    /// Where it lies, for each seam so far
    halves: Vec<Half>,
    solid: Arc<kernel::Solid>,
}

/// The number of a piece, counting along the normal of the first seam, then of the second one, and
/// so on
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct CellId(usize);

impl Id for CellId {
    fn new(row: usize) -> Self {
        Self(row)
    }
    fn row(self) -> usize {
        self.0
    }
}

type Cells = Table<CellId, Cell>;

/// The two pieces that a joint holds together
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Between {
    front: CellId,
    back: CellId,
}

impl Between {
    /// The one that comes last in the files
    fn later(self) -> CellId {
        self.front.max(self.back)
    }
}

/// The joints of one seam in their places, with the sizes that they have for one printer
enum Joints {
    Flat,
    Pins(PinTool, Vec<Pin>),
    Tails(TailTool, Vec<Tail>),
}

impl Joints {
    fn new(joint: &Joint, cutter: &Cutter, printer: &Printer, bias: Length) -> Result<Self> {
        Ok(match joint {
            Joint::Flat => Self::Flat,
            Joint::Pins(p) => Self::Pins(PinTool::new(p, cutter, printer, bias)?, Vec::new()),
            Joint::Dovetails(t) => {
                Self::Tails(TailTool::new(t, cutter, printer, bias)?, Vec::new())
            }
        })
    }

    /// How far they reach away from the plane
    fn reach(&self) -> f64 {
        match self {
            Self::Flat => 0.0,
            Self::Pins(tool, _) => tool.reach(),
            Self::Tails(tool, _) => tool.reach(),
        }
    }
}

/// A plane that a joint has to keep away from, with the joints that lie along it
#[derive(Clone, Copy)]
struct Fence {
    at: V3,
    normal: V3,
    width: f64,
}

/// A seam in a frame of its own, where the plane is z = 0 and tails slide along y
struct Cutter {
    /// Of the part
    name: Name,
    /// Of the seam, counting from 1
    number: usize,
    /// From here to the part
    frame: Affine,
    /// From the part to here
    back: Affine,
    /// Of the part, on the plane
    middle: V2,
    /// Farther than any place of the part is from its middle
    reach: f64,
}

/// The lowest and the highest place along a direction
pub(crate) fn span<'a>(points: impl IntoIterator<Item = &'a V3>, n: V3) -> (f64, f64) {
    points
        .into_iter()
        .map(|p| p.dot(n))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        })
}

impl Cutter {
    fn new(name: &Name, number: usize, seam: &Seam, solid: &kernel::Solid) -> Result<Self> {
        let mut out = Self {
            name: name.clone(),
            number,
            frame: Affine::IDENTITY,
            back: Affine::IDENTITY,
            middle: V2::default(),
            reach: 0.0,
        };
        let at = seam.plane().0;
        let normal = at.normal().vector();
        let plane = if let Joint::Dovetails(t) = seam.joint() {
            let slide = t.slide.0.vector();
            let along = slide - normal * slide.dot(normal);
            if along.len() <= 0.1 {
                let reason = format!(
                    "the tails of seam {number} slide along the cut, so `slide` cannot point \
                     across it"
                );
                return Err(out.refused(FaultCode::BadOptions, reason));
            }
            Direction::new(along.cross(normal))
                .and_then(|x| Plane::new(at.origin(), x, at.normal()))
                .step(&out.step())?
        } else {
            at
        };
        let around = solid.bounds();
        out.frame = Affine::onto(plane);
        out.back = undone(out.frame);
        out.middle = plane.to_local(around.center());
        out.reach = around.size().len() + 10.0;
        Ok(out)
    }

    /// The step that errors of the kernel come from
    fn step(&self) -> String {
        format!("part {}, seam {}", self.name, self.number)
    }

    fn refused(&self, code: FaultCode, reason: impl Into<String>) -> Fault {
        Fault::new(code, format!("part {}", self.name), reason)
    }

    /// The fault of a joint whose gap is too small
    fn no_gap(&self, fault: &Fault) -> Fault {
        let mut told = self.refused(
            fault.code,
            format!("in seam {}, {}", self.number, fault.reason),
        );
        for hint in &fault.hints {
            told = told.hint(hint);
        }
        told
    }

    /// Where a place on the seam lies in the part
    fn place(&self, at: V3) -> FaultPlace {
        FaultPlace::Space(self.frame.point(at).into())
    }

    /// The space behind the plane, larger than the part
    fn lower(&self) -> std::result::Result<kernel::Solid, ShapeError> {
        let size = 2.0 * self.reach;
        // the plane may lie far from the part, and is still in its middle after this
        let center = v3(self.middle.x, self.middle.y, -self.reach);
        block(v3(size, size, size), BoxPosition::Center(center))
    }

    /// Cuts every cell that the plane goes through
    fn halve(&self, cells: &Cells) -> Result<Cells> {
        let step = self.step();
        let tool = self.lower().and_then(|s| s.moved(self.frame)).step(&step)?;
        let (out, is_through) = self.divide(cells, &tool, &tool).step(&step)?;
        if !is_through {
            let reason = format!("seam {} does not go through it", self.number);
            return Err(self.refused(FaultCode::BadOptions, reason));
        }
        Ok(out)
    }

    /// The same with joints. The front piece loses what `taken` has, and the piece behind keeps
    /// what `kept` has
    fn halve_with(&self, cells: &Cells, joints: &Joints) -> Result<Cells> {
        let cut = || {
            let (taken, kept) = self.tools(joints)?;
            self.divide(cells, &taken.moved(self.frame)?, &kept.moved(self.frame)?)
        };
        Ok(cut().step(&self.step())?.0)
    }

    /// The new cells, and whether the plane went through any
    fn divide(
        &self,
        cells: &Cells,
        taken: &kernel::Solid,
        kept: &kernel::Solid,
    ) -> std::result::Result<(Cells, bool), ShapeError> {
        let made = in_parallel(cells.as_slice(), |cell| self.divide_one(cell, taken, kept));
        let mut out = Cells::new();
        let mut is_through = false;
        for one in made {
            let (cells, is_cut) = one?;
            out.extend(cells);
            is_through |= is_cut;
        }
        Ok((out, is_through))
    }

    /// The same for one cell
    fn divide_one(
        &self,
        cell: &Cell,
        taken: &kernel::Solid,
        kept: &kernel::Solid,
    ) -> std::result::Result<(Vec<Cell>, bool), ShapeError> {
        let n = self.frame.z;
        let level = self.frame.origin.dot(n);
        let (low, high) = span(cell.solid.points(), n);
        if low > level - ON_PLANE || high < level + ON_PLANE {
            let half = if low > level - ON_PLANE {
                Half::Front
            } else {
                Half::Behind
            };
            return Ok((vec![cell.with(half, cell.solid.clone())], false));
        }
        let halves = in_parallel(&[Half::Behind, Half::Front], |&half| {
            let made = match half {
                Half::Behind => cell.solid.intersect(kept),
                Half::Front => cell.solid.cut(taken),
            };
            made.and_then(|s| Ok((half, bodies_of(&s)?)))
        });
        let mut out = Vec::new();
        for one in halves {
            let (half, bodies) = one?;
            out.extend(bodies.into_iter().map(|b| cell.with(half, Arc::new(b))));
        }
        Ok((out, true))
    }

    /// This seam as another one sees it, with joints that reach so far
    fn fence_for(&self, seen: &Self, width: f64) -> Fence {
        Fence {
            at: seen.back.point(self.frame.origin),
            normal: seen.back.vector(self.frame.z),
            width,
        }
    }

    /// The row of this seam in [`Cell::halves`]
    fn row(&self) -> usize {
        self.number - 1
    }

    /// Finds the places of the joints. `plain` are all cells without joints
    fn plan(&self, joints: &mut Joints, plain: &Cells, fences: &[Fence]) -> Result<()> {
        if matches!(joints, Joints::Flat) {
            return Ok(());
        }
        let k = self.row();
        let locals: Table<CellId, kernel::Solid> = plain
            .iter()
            .map(|p| p.solid.moved(self.back))
            .collect::<std::result::Result<_, _>>()
            .step(&self.step())?;
        let on = |half: Half| {
            plain
                .ids()
                .filter(move |&i| plain[i].halves[k] == half)
                .flat_map(|i| rims(i, &locals[i], half))
                .collect::<Vec<_>>()
        };
        let (fronts, backs) = (on(Half::Front), on(Half::Behind));
        for front in &fronts {
            for back in &backs {
                let elsewhere = |i: CellId| {
                    let halves = plain[i].halves.iter().enumerate();
                    halves.filter(|&(seam, _)| seam != k).map(|(_, &h)| h)
                };
                if !elsewhere(front.cell).eq(elsewhere(back.cell)) {
                    continue;
                }
                let touch = Touch::of(front, back);
                // pieces that only meet at an edge or a corner have nothing to join
                if touch.edges().is_empty() {
                    continue;
                }
                let (front, back) = (&locals[front.cell], &locals[back.cell]);
                match joints {
                    Joints::Flat => {}
                    Joints::Pins(tool, places) => {
                        places.extend(tool.places(self, &touch, front, back, fences)?);
                    }
                    Joints::Tails(tool, places) => {
                        tool.add_places(self, &touch, front, back, fences, places)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// What the front piece loses, and what the piece behind keeps, in the frame of the seam
    fn tools(
        &self,
        joints: &Joints,
    ) -> std::result::Result<(kernel::Solid, kernel::Solid), ShapeError> {
        let lower = self.lower()?;
        let (mut taken, mut kept) = (lower.clone(), lower);
        match joints {
            Joints::Flat => {}
            Joints::Pins(tool, places) => {
                for pin in places {
                    let hole = tool.hole(pin.at)?;
                    taken = taken.union(&hole)?;
                    kept = if tool.is_fixed() {
                        kept.union(&tool.fixed_pin(pin.at)?)?
                    } else {
                        kept.cut(&hole)?
                    };
                }
            }
            Joints::Tails(tool, places) => {
                for tail in places {
                    taken = taken.cut(&tool.tail(tail)?)?;
                    kept = kept.cut(&tool.slot(tail)?)?;
                }
            }
        }
        Ok((taken, kept))
    }
}

impl Cell {
    fn with(&self, half: Half, solid: Arc<kernel::Solid>) -> Self {
        let halves = self.halves.iter().copied().chain([half]).collect();
        Self { halves, solid }
    }
}

fn by_size(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// The separate bodies, in an order that does not depend on how a Boolean numbers its triangles
fn bodies_of(s: &kernel::Solid) -> std::result::Result<Vec<kernel::Solid>, kernel::Limit> {
    let mut out: Vec<(f64, kernel::Solid)> = s
        .bodies()?
        .into_iter()
        .map(|b| (b.bounds().center().dot(v3(1.0, 0.01, 0.0001)), b))
        .collect();
    out.sort_by(|a, b| by_size(a.0, b.0));
    Ok(out.into_iter().map(|(_, b)| b).collect())
}

/// The cell with joints that was `plain` before. Most of its corners are still there
fn matching(plain: &Cell, cells: &Cells) -> Option<Arc<kernel::Solid>> {
    let key = |p: &V3| [p.x, p.y, p.z].map(|x| (x * 1000.0).round() as i64);
    let there: HashSet<[i64; 3]> = plain.solid.points().iter().map(key).collect();
    let mut best: Option<(usize, &Cell)> = None;
    for cell in cells.iter().filter(|c| c.halves == plain.halves) {
        let is_known = |p: &&V3| there.contains(&key(p));
        let same = cell.solid.points().iter().filter(is_known).count();
        if best.is_none_or(|(most, _)| same > most) {
            best = Some((same, cell));
        }
    }
    best.map(|(_, cell)| cell.solid.clone())
}

/// A length as messages show it
fn told(mm: f64) -> Length {
    // files round points by about 0.00001 mm, and what is smaller is not nothing
    let near = (mm * 1e4).round() / 1e4;
    Length::mm(if near == 0.0 { mm } else { near })
}

/// A part that is cut, before the printer is known
pub(crate) struct Whole<'a> {
    pub(crate) name: &'a Name,
    pub(crate) solid: &'a Arc<kernel::Solid>,
    pub(crate) filament: Option<&'a Filament>,
    pub(crate) seams: &'a [Seam],
    /// How all pieces print
    pub(crate) options: &'a PartOptions,
    /// The turns of the first pieces, in place of the common one
    pub(crate) prints: &'a [Move],
}

impl Whole<'_> {
    /// Cuts the part, and adds each piece and each loose pin with the checks of the joints
    pub(crate) fn split_into(&self, printer: &Printer, set: &mut PieceSet) -> Result<()> {
        let cutters: Vec<Cutter> = self
            .seams
            .iter()
            .zip(1..)
            .map(|(seam, number)| Cutter::new(self.name, number, seam, self.solid))
            .collect::<Result<_>>()?;
        let one = || {
            Cells::from(vec![Cell {
                halves: Vec::new(),
                solid: self.solid.clone(),
            }])
        };

        let bias = printer.bias_for([self.filament]);
        // first without joints, to see which places touch and how much room is there
        let mut plain = one();
        for c in &cutters {
            plain = c.halve(&plain)?;
        }
        let mut joints: Vec<Joints> = Vec::with_capacity(cutters.len());
        for (k, c) in cutters.iter().enumerate() {
            let earlier = cutters.iter().zip(&joints);
            let mut fences: Vec<Fence> = earlier
                .map(|(other, its)| other.fence_for(c, its.reach()))
                .collect();
            fences.extend(cutters[k + 1..].iter().map(|other| other.fence_for(c, 0.0)));
            let mut own = Joints::new(self.seams[k].joint(), c, printer, bias)?;
            c.plan(&mut own, &plain, &fences)?;
            joints.push(own);
        }

        // then with joints, where each side is one cut with a tool that has them all
        let mut cells = one();
        for (c, own) in cutters.iter().zip(&joints) {
            cells = c.halve_with(&cells, own)?;
        }
        let cut_apart = || {
            let fault = Fault::new(
                FaultCode::NoRoom,
                format!("part {}", self.name),
                "its joints cut a piece apart",
            );
            fault.hint("use smaller or fewer joints")
        };
        if cells.len() != plain.len() {
            return Err(cut_apart());
        }
        let pieces: Table<CellId, Arc<kernel::Solid>> = plain
            .iter()
            .map(|p| matching(p, &cells).ok_or_else(cut_apart))
            .collect::<Result<_>>()?;
        self.finish(&cutters, &joints, &plain, &pieces, printer, set)
    }
}
