//! The free room on a bed

use feruscad_kernel::{V2, v2};

use super::pack::{SLACK, Shape};
use crate::printer::SPACING;

/// A rectangle on the bed, seen from above
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Patch {
    pub(super) low: V2,
    pub(super) high: V2,
}

impl Patch {
    fn holds(self, b: Self) -> bool {
        self.low.x <= b.low.x
            && self.low.y <= b.low.y
            && self.high.x >= b.high.x
            && self.high.y >= b.high.y
    }

    fn meets(self, b: Self) -> bool {
        self.low.x < b.high.x
            && b.low.x < self.high.x
            && self.low.y < b.high.y
            && b.low.y < self.high.y
    }

    pub(super) fn size(self) -> V2 {
        self.high - self.low
    }

    pub(super) fn middle(self) -> V2 {
        (self.low + self.high) * 0.5
    }

    pub(super) fn moved(self, by: V2) -> Self {
        Self {
            low: self.low + by,
            high: self.high + by,
        }
    }

    pub(super) fn join(self, b: Self) -> Self {
        Self {
            low: v2(self.low.x.min(b.low.x), self.low.y.min(b.low.y)),
            high: v2(self.high.x.max(b.high.x), self.high.y.max(b.high.y)),
        }
    }
}

/// A bed that fills up. `free` are the largest empty rectangles, which overlap each other. They
/// reach `SPACING` over the right and back end of the room, since every part takes that much with it
pub(super) struct Deck {
    free: Vec<Patch>,
}

impl Deck {
    /// A bed where parts may lie in the `room`
    pub(super) fn new(room: Patch) -> Self {
        let more = v2(SPACING + SLACK, SPACING + SLACK);
        let whole = Patch {
            low: room.low,
            high: room.high + more,
        };
        Self { free: vec![whole] }
    }

    /// Takes away the room of a part and `SPACING` on its right and behind it
    pub(super) fn fill(&mut self, part: Patch) {
        let taken = Patch {
            low: part.low,
            high: part.high + v2(SPACING, SPACING),
        };
        let mut next: Vec<Patch> = Vec::new();
        for &f in &self.free {
            if !f.meets(taken) {
                next.push(f);
                continue;
            }
            if taken.low.x > f.low.x {
                let high = v2(taken.low.x, f.high.y);
                next.push(Patch { high, ..f });
            }
            if taken.high.x < f.high.x {
                let low = v2(taken.high.x, f.low.y);
                next.push(Patch { low, ..f });
            }
            if taken.low.y > f.low.y {
                let high = v2(f.high.x, taken.low.y);
                next.push(Patch { high, ..f });
            }
            if taken.high.y < f.high.y {
                let low = v2(f.low.x, taken.high.y);
                next.push(Patch { low, ..f });
            }
        }
        let is_inside = |i: usize| {
            next.iter().enumerate().any(|(j, other)| {
                // of two equal ones, the first stays
                i != j && other.holds(next[i]) && (j < i || !next[i].holds(*other))
            })
        };
        let largest = (0..next.len()).filter(|&i| !is_inside(i));
        self.free = largest.map(|i| next[i]).collect();
    }

    /// Leaves no room at all
    pub(super) fn close(&mut self) {
        self.free.clear();
    }

    /// Whether a part has room there, with `SPACING` to all others
    pub(super) fn has_room(&self, at: Patch) -> bool {
        let need = Patch {
            low: at.low + v2(SLACK, SLACK),
            high: at.high + v2(SPACING - SLACK, SPACING - SLACK),
        };
        self.free.iter().any(|f| f.holds(need))
    }

    /// The place that keeps the parts closest to the front, and then to the left
    pub(super) fn find(&self, shapes: &[Shape]) -> Option<(Shape, V2)> {
        let mut best: Option<((Shape, V2), (f64, f64))> = None;
        for &shape in shapes {
            let size = shape.patch.size();
            for f in &self.free {
                let room = f.size();
                if room.x < size.x + SPACING || room.y < size.y + SPACING {
                    continue;
                }
                let far = (f.low.y + size.y, f.low.x);
                // a turn has to bring something, more than rounding does
                let is_nearer = |reach: (f64, f64)| {
                    far.0 < reach.0 - SLACK || far.0 <= reach.0 + SLACK && far.1 < reach.1 - SLACK
                };
                if best.is_none_or(|(_, reach)| is_nearer(reach)) {
                    best = Some(((shape, f.low), far));
                }
            }
        }
        best.map(|(found, _)| found)
    }
}
