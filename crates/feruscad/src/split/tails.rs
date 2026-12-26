//! Finds places for tails that slide in along the cut

use feruscad_kernel::{self as kernel, AtLeast, AtMost, ShapeError, V3, v3};
use feruscad_units::Length;

use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::joint::Dovetails;
use crate::printer::{Fit, Gap, Printer};
use crate::require::{GAP_WITHIN, GapLimits};

use super::pins::near_plane;
use super::shaft::Shaft;
use super::touch::Touch;
use super::{Between, Cells, Cutter, Fence, Half, LAP, bodies_of, by_size};

/// Tails in numbers, for the gaps of a printer
pub(super) struct TailTool {
    half: f64,
    gap: f64,
    depth: f64,
    wall: f64,
    count: usize,
}

/// A tail around the line x = `x`, from the free space before `start` to `end`
#[derive(Clone, Copy)]
pub(super) struct Tail {
    pub(super) x: f64,
    pub(super) start: f64,
    pub(super) end: f64,
    pub(super) between: Between,
}

impl TailTool {
    pub(super) fn new(
        t: &Dovetails,
        cutter: &Cutter,
        printer: &Printer,
        bias: Length,
    ) -> Result<Self> {
        let (gap, wall) = (printer.gap_with(t.gap, bias).in_mm(), t.wall.in_mm());
        if gap >= wall || (gap <= 0.0 && t.gap == Gap::Fit(Fit::Press)) {
            let reason = format!(
                "the gap of {} does not go with the dovetails of seam {}, which have to slide",
                Length::mm(gap),
                cutter.number
            );
            return Err(cutter.refused(FaultCode::BadOptions, reason));
        }
        GapLimits::for_gap(printer, t.gap, bias, 0.0, GAP_WITHIN).map_err(|e| cutter.no_gap(&e))?;
        Ok(Self {
            half: t.width.in_mm() / 2.0,
            gap,
            depth: t.depth.in_mm(),
            wall,
            count: t.count,
        })
    }

    pub(super) fn gap(&self) -> f64 {
        self.gap
    }

    /// How far the slots reach away from the plane
    pub(super) fn reach(&self) -> f64 {
        self.depth + self.gap
    }

    /// A slot is wider than its tail by the same gap at a right angle to all its walls
    fn slot_shaft(&self) -> Shaft {
        Shaft::new(self.half, self.gap, self.depth)
    }

    fn tail_shaft(&self) -> Shaft {
        Shaft::new(self.half, 0.0, self.depth)
    }

    /// Where a tail ends. The end leans, so for the same gap there it is this much shorter
    fn stop(&self, tail: &Tail) -> f64 {
        tail.end - self.gap * 2f64.sqrt()
    }

    /// The bar of a slot, which begins in the free space before it
    pub(super) fn slot(&self, t: &Tail) -> std::result::Result<kernel::Solid, ShapeError> {
        self.slot_shaft()
            .bar(t.x, t.end, t.end - t.start + LAP, LAP)
    }

    /// The bar of a tail
    pub(super) fn tail(&self, t: &Tail) -> std::result::Result<kernel::Solid, ShapeError> {
        let stop = self.stop(t);
        self.tail_shaft().bar(t.x, stop, stop - t.start + LAP, LAP)
    }

    /// How much material a tail meets on its way in, in mm³
    ///
    /// All tails of a piece move together, so each one starts as far out as the longest one needs
    pub(super) fn in_the_way(
        &self,
        cutter: &Cutter,
        tails: &[Tail],
        tail: &Tail,
        cells: &Cells,
        pieces: &kernel::Table<super::CellId, std::sync::Arc<kernel::Solid>>,
    ) -> std::result::Result<f64, ShapeError> {
        let k = cutter.row();
        // what joins later is not there yet
        let group = &cells[tail.between.back].halves[..k];
        let longest = tails
            .iter()
            .filter(|t| &cells[t.between.back].halves[..k] == group)
            .map(|t| t.end - t.start)
            .fold(0.0, f64::max);
        let stop = self.stop(tail);
        let way = self
            .tail_shaft()
            .bar(tail.x, stop, stop - tail.start + longest + LAP, -0.01)?
            .moved(cutter.frame)?;
        let mut met = 0.0;
        for (cell, piece) in cells.iter().zip(pieces) {
            if cell.halves[k] == Half::Front || &cell.halves[..k] != group {
                continue;
            }
            met += match piece.intersect(&way) {
                Ok(s) => s.volume(),
                Err(e) if e.kind == kernel::ShapeErrorKind::Nothing => 0.0,
                Err(e) => return Err(e),
            };
        }
        Ok(met)
    }

    /// Finds the places of tails where two pieces touch, side by side along x
    pub(super) fn add_places(
        &self,
        cutter: &Cutter,
        touch: &Touch,
        front: &kernel::Solid,
        back: &kernel::Solid,
        fences: &[Fence],
        tails: &mut Vec<Tail>,
    ) -> Result<()> {
        let wall = self.wall;
        let xs = touch.edges().iter().flatten().map(|p| p.x);
        let (left, right) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        let slot = self.slot_shaft();
        let (under, over) = (near_plane(back, slot.deep + wall), near_plane(front, wall));
        for i in 0..self.count {
            let x = left + (right - left) * (i as f64 + 0.5) / self.count as f64;
            // the edge of the material along the slot, at several places across it
            let (mut end, mut last) = (f64::INFINITY, f64::NEG_INFINITY);
            for j in 0..9 {
                let across = x + (slot.low + wall) * (f64::from(j) / 4.0 - 1.0);
                let ways = touch.along(across);
                let Some(&(from, to)) = ways.last() else {
                    let at = v3(x, touch.edges()[0][0].y, 0.0);
                    let what = format!(
                        "the material is not wide enough for the slot with {} on both sides",
                        Length::mm(wall)
                    );
                    return Err(no_tail(cutter, at, &what));
                };
                end = end.min(to);
                last = last.max(from);
            }
            // the closed end of the slot lies in the last wall that it crosses
            let stop = end - wall;
            let least = slot.deep + 2.0 * wall;
            if end - last < least {
                // rounded apart, so that they never look the same
                let found = Length::mm(AtMost((end - last).max(0.0)).number());
                let least = Length::mm(AtLeast(least).number());
                let what = format!(
                    "the material is {found} long there, and the slot with its closed end needs {least}"
                );
                let fault = no_tail(cutter, v3(x, last, 0.0), &what);
                return Err(fault.measured(found, least));
            }
            let open = slot
                .bar(x, stop, 2.0 * cutter.reach, LAP)
                .and_then(|bar| back.intersect(&bar))
                .step(&cutter.step())?;
            let start = slot_start(&open).step(&cutter.step())?;
            let deep = -self.depth - self.gap;
            for f in fences {
                for z in [deep, 0.0] {
                    for y in [start, stop] {
                        for px in [x - slot.low, x + slot.low] {
                            let far = (v3(px, y, z) - f.at).dot(f.normal).abs();
                            if far < f.width + wall {
                                let what = "another seam or its joints are in the way";
                                return Err(no_tail(cutter, v3(x, y, 0.0), what));
                            }
                        }
                    }
                }
            }
            if let Some(at) = slot.thin_place(x, start..stop, wall, &under, &over) {
                let what = format!(
                    "less than {} would be left beside the slot or above the tail",
                    Length::mm(wall)
                );
                return Err(no_tail(cutter, at, &what));
            }
            let is_in_the_way = |t: &&Tail| {
                let is_beside = (x - t.x).abs() < 2.0 * slot.low + wall;
                is_beside && start < t.end + wall && t.start < stop + wall
            };
            if let Some(other) = tails.iter().find(is_in_the_way) {
                let there = crate::Point3::from(cutter.frame.point(v3(other.x, other.end, 0.0)));
                let what = format!("the slot of the tail around {there} is in the way");
                return Err(no_tail(cutter, v3(x, stop, 0.0), &what));
            }
            tails.push(Tail {
                x,
                start,
                end: stop,
                between: Between {
                    front: touch.front.cell,
                    back: touch.back.cell,
                },
            });
        }
        Ok(())
    }
}

/// Where a slot has to begin, so that its tail can come in from the free space there
///
/// `open` is what the slot has of the piece, if it goes on without a beginning. It may cross
/// material that the tail never has to pass, such as the near side of a frame when the slot is in
/// the far side
fn slot_start(open: &kernel::Solid) -> std::result::Result<f64, kernel::Limit> {
    let mut stretches: Vec<(f64, f64)> = bodies_of(open)?
        .iter()
        .map(|b| (b.bounds().low.y, b.bounds().high.y))
        .collect();
    stretches.sort_by(|a, b| by_size(b.1, a.1));
    let (mut start, end) = stretches[0];
    for (from, to) in stretches {
        // a gap shorter than the tail is no way in
        if start - to < end - start {
            start = start.min(from);
        }
    }
    Ok(start)
}

fn no_tail(cutter: &Cutter, at: V3, what: &str) -> Fault {
    let reason = format!("seam {} has no room for a dovetail: {what}", cutter.number);
    cutter
        .refused(FaultCode::NoRoom, reason)
        .at(cutter.place(at))
        .hint("move the seam, or use smaller or fewer tails")
}
