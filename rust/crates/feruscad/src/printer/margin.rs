//! The strip along the edges of a bed that parts keep free

use std::fmt;

use feruscad_kernel::{V2, v2};
use feruscad_units::Length;

use super::Bed;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::text::plain;

/// How much room each edge of a bed keeps free, for [`BedMargin::edges`]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BedEdges {
    /// Along the left edge
    pub left: Length,
    /// Along the right edge
    pub right: Length,
    /// Along the front edge, where many printers lay a purge line
    pub front: Length,
    /// Along the back edge
    pub back: Length,
}

/// The strip along the edges of a bed that nothing may print on
///
/// The plates keep parts out of it, with the brims and supports that they ask for, and the check of
/// the bed refuses a part that reaches into it. No edge is below zero.
/// [`Printer::with_bed_margin`](super::Printer::with_bed_margin) knows the bed, and refuses a margin
/// that leaves no room on it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BedMargin(BedEdges);

impl BedMargin {
    /// Parts may go up to every edge
    pub const ZERO: Self = Self(BedEdges {
        left: Length::ZERO,
        right: Length::ZERO,
        front: Length::ZERO,
        back: Length::ZERO,
    });

    /// The same margin along all four edges
    pub fn uniform(by: Length) -> Result<Self> {
        Self::edges(BedEdges {
            left: by,
            right: by,
            front: by,
            back: by,
        })
    }

    /// A margin of its own along each edge
    pub fn edges(edges: BedEdges) -> Result<Self> {
        let mut made = Self(edges);
        for (name, by) in made.named_mut() {
            // also refuses what is no number
            if !(by.in_mm() >= 0.0 && by.in_mm().is_finite()) {
                let reason = format!("the margin along the {name} edge cannot be {}", told(*by));
                let fault = Fault::new(FaultCode::OutOfRange, "bed margin", reason);
                return Err(fault.measured(*by, Length::ZERO));
            }
            // no value is a zero below zero
            *by = Length::mm(by.in_mm() + 0.0);
        }
        Ok(made)
    }

    /// Along the left edge
    pub fn left(self) -> Length {
        self.0.left
    }

    /// Along the right edge
    pub fn right(self) -> Length {
        self.0.right
    }

    /// Along the front edge
    pub fn front(self) -> Length {
        self.0.front
    }

    /// Along the back edge
    pub fn back(self) -> Length {
        self.0.back
    }

    /// Whether parts may go up to every edge
    pub fn is_zero(self) -> bool {
        self == Self::ZERO
    }

    /// Each edge by its name in a profile
    pub(super) fn named(self) -> [(&'static str, Length); 4] {
        let BedEdges {
            left,
            right,
            front,
            back,
        } = self.0;
        [
            ("left", left),
            ("right", right),
            ("front", front),
            ("back", back),
        ]
    }

    fn named_mut(&mut self) -> [(&'static str, &mut Length); 4] {
        let BedEdges {
            left,
            right,
            front,
            back,
        } = &mut self.0;
        [
            ("left", left),
            ("right", right),
            ("front", front),
            ("back", back),
        ]
    }

    /// Refuses a margin that leaves nothing of a bed
    pub(super) fn check(self, bed: Bed) -> Result<()> {
        let pairs = [
            (
                "left and right",
                self.left() + self.right(),
                "wide",
                bed.width,
            ),
            (
                "front and back",
                self.front() + self.back(),
                "deep",
                bed.depth,
            ),
        ];
        for (edges, taken, along, size) in pairs {
            if taken >= size {
                let reason = format!(
                    "the margins {edges} take {} of a bed that is {} {along}, so no part has room",
                    told(taken),
                    told(size)
                );
                let fault = Fault::new(FaultCode::OutOfRange, "bed margin", reason);
                return Err(fault.measured(taken, size));
            }
        }
        Ok(())
    }
}

/// Such as `15 mm along each edge`
impl fmt::Display for BedMargin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let BedEdges {
            left,
            right,
            front,
            back,
        } = self.0;
        let is_uniform = [right, front, back].iter().all(|&by| by == left);
        let [left, right, front, back] = [left, right, front, back].map(told);
        if is_uniform {
            write!(f, "{left} along each edge")
        } else {
            write!(
                f,
                "{left} on the left, {right} on the right, {front} in front and {back} behind"
            )
        }
    }
}

/// A length for a person, such as `15 mm`
fn told(length: Length) -> String {
    format!("{} mm", plain(length.in_mm()))
}

impl Default for BedMargin {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Digested for BedMargin {
    fn digest_into(&self, d: &mut Digester) {
        let Self(BedEdges {
            left,
            right,
            front,
            back,
        }) = self;
        d.all(&[left, right, front, back]);
    }
}

/// The bed with its margin, which the plates and the check of the bed both go by
///
/// The middle of the bed is at x = y = 0, and that of the room inside of the margins may be elsewhere
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PrintArea {
    pub(crate) bed: Bed,
    pub(crate) margin: BedMargin,
}

impl PrintArea {
    /// The front left corner of the room for parts, in mm
    pub(crate) fn low(self) -> V2 {
        v2(
            self.bed.width.in_mm() / -2.0 + self.margin.left().in_mm(),
            self.bed.depth.in_mm() / -2.0 + self.margin.front().in_mm(),
        )
    }

    /// The back right corner of it, in mm
    pub(crate) fn high(self) -> V2 {
        v2(
            self.bed.width.in_mm() / 2.0 - self.margin.right().in_mm(),
            self.bed.depth.in_mm() / 2.0 - self.margin.back().in_mm(),
        )
    }

    /// Its width and depth, in mm
    pub(crate) fn size(self) -> V2 {
        self.high() - self.low()
    }

    /// Its middle, in mm
    pub(crate) fn middle(self) -> V2 {
        (self.low() + self.high()) * 0.5
    }
}
