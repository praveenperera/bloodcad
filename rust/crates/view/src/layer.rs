//! The nearest surface at every sample of a view, and the cut through it

use std::mem::take;

use bloodcad_kernel::V3;

use crate::ink::{Ink, Line};
use crate::mesh::bounds_of;
use crate::raster::Patch;

/// What is at a sample, in 32 bits: nothing, a triangle, or the material of a cut
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Owner(u32);

/// What an [`Owner`] stands for
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    Nothing,
    /// The outside of a triangle, by its number over all parts
    Outside(usize),
    /// The inner side of a surface
    Inside,
    /// Material of the part with this number, where it is cut
    CutFace(usize),
    /// Material of two parts at once in a cut
    Shared,
}

impl Owner {
    pub const NOTHING: Self = Self(0xffff_ffff);
    const INSIDE: u32 = 0x4000_0000;
    const CUT_FACE: u32 = 0x8000_0000;
    const SHARED: Self = Self(0xc000_0000);

    /// The side of a triangle that faces the viewer
    pub fn triangle(number: usize, front: bool) -> Self {
        let number = number as u32;
        Self(if front { number } else { number | Self::INSIDE })
    }

    fn cut_face(part: usize) -> Self {
        Self(part as u32 | Self::CUT_FACE)
    }

    #[inline]
    pub fn seen(self) -> Seen {
        match self {
            Self::NOTHING => Seen::Nothing,
            Self(x) if x >= Self::SHARED.0 => Seen::Shared,
            Self(x) if x >= Self::CUT_FACE => Seen::CutFace((x - Self::CUT_FACE) as usize),
            Self(x) if x >= Self::INSIDE => Seen::Inside,
            Self(x) => Seen::Outside(x as usize),
        }
    }

    fn is_inside(self) -> bool {
        (Self::INSIDE..Self::CUT_FACE).contains(&self.0)
    }
}

/// Memory of finished views for those that come next, as fresh memory costs more time than drawing
#[derive(Default)]
pub(crate) struct Spare {
    layers: Vec<(Vec<f64>, Vec<Owner>)>,
    lines: Vec<Line>,
}

impl Spare {
    pub fn layer(&mut self, width: usize, height: usize) -> Layer {
        let (depth, owner) = self.layers.pop().unwrap_or_default();
        Layer {
            width,
            height,
            depth: filled(depth, width * height, f64::NEG_INFINITY),
            owner: filled(owner, width * height, Owner::NOTHING),
        }
    }

    pub fn ink(&mut self, over: &Layer) -> Ink {
        let lines = filled(take(&mut self.lines), over.depth.len(), Line::None);
        Ink::new(over.width, over.height, lines)
    }

    pub fn give_back(&mut self, layers: impl IntoIterator<Item = Layer>, ink: Ink) {
        let layers = layers.into_iter().map(|l| (l.depth, l.owner));
        self.layers.extend(layers);
        self.lines = ink.line;
    }
}

/// This many of a value, in the same memory if there is enough of it
fn filled<T: Copy>(mut memory: Vec<T>, len: usize, value: T) -> Vec<T> {
    if memory.capacity() < len {
        drop(memory);
        return vec![value; len];
    }
    memory.clear();
    memory.resize(len, value);
    memory
}

/// The nearest surface at every sample
pub(crate) struct Layer {
    pub width: usize,
    pub height: usize,
    /// The height toward the viewer in mm, or minus infinity where nothing is
    pub depth: Vec<f64>,
    pub owner: Vec<Owner>,
}

impl Layer {
    /// How many samples show an inner side and have only such samples beside them
    ///
    /// Rounding makes single ones along an outline, as on a thread, however many there are. A
    /// surface that is turned makes a patch
    pub fn turned(&self) -> usize {
        let is = |i: usize| self.owner[i].is_inside();
        let rows = 1..self.height.saturating_sub(1);
        rows.map(|y| {
            let start = y * self.width;
            (start + 1..start + self.width.saturating_sub(1))
                .filter(|&i| {
                    is(i) && is(i - 1) && is(i + 1) && is(i - self.width) && is(i + self.width)
                })
                .count()
        })
        .sum()
    }

    /// Draws a triangle. `slack` is how much nearer it must be than what is there
    pub fn draw(&mut self, p: &Patch, number: usize, slack: f64) {
        // an inner side that meets the outline of the part lies behind the outer one there
        let back = if p.front { 0.0 } else { 2.0 * slack };
        let name = Owner::triangle(number, p.front);
        for row in p.rows() {
            let samples = row.y * self.width + row.from..row.y * self.width + row.to;
            let there = self.depth[samples.clone()]
                .iter_mut()
                .zip(&mut self.owner[samples]);
            for (x, (depth, owner)) in (row.from..).zip(there) {
                let z = p.height(&row, x) - back;
                if z > *depth + slack {
                    *depth = z;
                    *owner = name;
                }
            }
        }
    }

    /// Draws the part of a triangle that a cut leaves over
    pub fn draw_cut(
        &mut self,
        p: &Patch,
        number: usize,
        slack: f64,
        blade: &Blade,
        tally: &mut Tally,
    ) {
        let back = if p.front { 0.0 } else { 2.0 * slack };
        let name = Owner::triangle(number, p.front);
        // a face that lies in the plane stays if it faces the viewer, and goes with the rest if not
        let farthest = if p.front { blade.slack } else { -blade.slack };
        let step = if p.front { -1 } else { 1 };
        for row in p.rows() {
            let samples = row.y * self.width + row.from..row.y * self.width + row.to;
            let there = self.depth[samples.clone()]
                .iter_mut()
                .zip(&mut self.owner[samples])
                .zip(tally.row(row.y, row.from, row.to));
            let past = blade.a * 0.5 + blade.b * (row.y as f64 + 0.5) + blade.d;
            for (x, ((depth, owner), count)) in (row.from..).zip(there) {
                let z = p.height(&row, x);
                if past + blade.a * x as f64 + blade.c * z > farthest {
                    continue;
                }
                *count += step;
                if z - back > *depth + slack {
                    *depth = z - back;
                    *owner = name;
                }
            }
        }
    }

    /// Fills the cut through one part with its cut face
    pub fn close_cut(&mut self, blade: &Blade, tally: &Tally, part: usize, slack: f64) {
        // seen from behind or edge-on, the cut face is hidden
        if blade.c <= 1e-9 {
            return;
        }
        for (k, _) in tally.count.iter().enumerate().filter(|(_, n)| **n > 0) {
            let (x, y) = (tally.left + k % tally.width, tally.top + k / tally.width);
            let past = blade.a * (x as f64 + 0.5) + blade.b * (y as f64 + 0.5) + blade.d;
            let z = -past / blade.c;
            let i = y * self.width + x;
            let is_cut = matches!(self.owner[i].seen(), Seen::CutFace(_) | Seen::Shared);
            if is_cut && (z - self.depth[i]).abs() <= slack {
                self.owner[i] = Owner::SHARED;
            } else if z > self.depth[i] + slack {
                self.depth[i] = z;
                self.owner[i] = Owner::cut_face(part);
            }
        }
    }

    /// Whether a place on the surface can be seen
    ///
    /// The surface next to an edge may stand in front of it by a fraction of a sample, so the
    /// farthest of the samples around it decides
    pub fn shows(&self, x: i64, y: i64, z: f64) -> bool {
        let (width, height) = (self.width as i64, self.height as i64);
        if x < 1 || y < 1 || x >= width - 1 || y >= height - 1 {
            return true;
        }
        let start = (y - 1) as usize * self.width + (x - 1) as usize;
        (0..3).any(|v| {
            let from = start + v * self.width;
            self.depth[from..from + 3].iter().any(|&d| d <= z)
        })
    }
}

/// A cut in the coordinates of a layer. Places where `x * a + y * b + z * c + d` is positive are gone
#[derive(Clone, Copy)]
pub(crate) struct Blade {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub slack: f64,
}

impl Blade {
    /// How far a place is beyond the plane
    #[inline]
    pub fn past(&self, p: V3) -> f64 {
        self.a * p.x + self.b * p.y + self.c * p.z + self.d
    }

    /// Whether a point lies in the plane
    pub fn holds(&self, p: V3) -> bool {
        self.past(p).abs() <= self.slack
    }

    /// The part of a line that a cut leaves over
    ///
    /// A line that only starts in the plane and leads away from what is left goes completely
    pub fn keep(&self, a: V3, b: V3) -> Option<[V3; 2]> {
        let (p, q) = (self.past(a), self.past(b));
        if self.holds(a) && self.holds(b) {
            return Some([a, b]);
        }
        if p >= -self.slack && q >= -self.slack {
            return None;
        }
        if p <= 0.0 && q <= 0.0 {
            return Some([a, b]);
        }
        let middle = a + (b - a) * (p / (p - q));
        Some(if p > 0.0 { [middle, b] } else { [a, middle] })
    }

    /// Where a cut crosses a triangle, if it does so along a line
    pub fn crossing(&self, t: [V3; 3]) -> Option<[V3; 2]> {
        // a triangle that only touches the plane has a side in it, or nothing
        let past = t.map(|p| self.past(p));
        let [p, q, r] = past;
        if p.min(q).min(r) >= -self.slack || p.max(q).max(r) <= self.slack {
            return None;
        }
        // a corner in the plane belongs to the side below it
        let mut ends = [(0, 1), (1, 2), (2, 0)]
            .into_iter()
            .filter(|&(a, b)| (past[a] > 0.0) != (past[b] > 0.0))
            .map(|(a, b)| t[a] + (t[b] - t[a]) * (past[a] / (past[a] - past[b])));
        Some([ends.next()?, ends.next()?])
    }
}

/// How deep each sample of the cutting plane lies inside one part
///
/// Looking on from the plane, every surface that is left behind and every one that is entered count
/// against each other. The sum is positive exactly where the plane passes through material
pub(crate) struct Tally {
    left: usize,
    top: usize,
    width: usize,
    count: Vec<i32>,
}

impl Tally {
    /// Room for what lies over these places of a layer
    pub fn over(places: &[V3], width: usize, height: usize) -> Self {
        let b = bounds_of(places.iter().copied());
        let span = |low: f64, high: f64, size: usize| {
            let from = (low.floor() - 1.0).max(0.0) as usize;
            (from, ((high.ceil() + 1.0).max(0.0) as usize).min(size))
        };
        let (left, right) = span(b.low.x, b.high.x, width);
        let (top, bottom) = span(b.low.y, b.high.y, height);
        let width = right.saturating_sub(left);
        Self {
            left,
            top,
            width,
            count: vec![0; width * bottom.saturating_sub(top)],
        }
    }

    fn row(&mut self, y: usize, from: usize, to: usize) -> &mut [i32] {
        let start = (y - self.top) * self.width;
        &mut self.count[start + from - self.left..start + to - self.left]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_samples_of_an_inner_side_are_rounding_and_a_patch_is_not() {
        let mut l = Spare::default().layer(200, 40);
        let mut paint =
            |owner: Owner, rows: std::ops::Range<usize>, columns: std::ops::Range<usize>| {
                for y in rows {
                    l.owner[y * 200 + columns.start..y * 200 + columns.end].fill(owner);
                }
                l.turned()
            };
        let inside = Owner::triangle(7, false);
        assert_eq!(paint(inside, 10..12, 0..200), 0);
        // the material of a cut beside them is no inner side
        assert_eq!(paint(Owner::cut_face(0), 12..13, 0..200), 0);
        assert_eq!(paint(inside, 20..25, 50..56), 12);
    }
}
