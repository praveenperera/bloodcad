//! Hex nuts, washers and heat-set inserts

use feruscad_units::Length;

use super::fastener::{corners, hexagon, lathe};
use super::size::{MetricSize, not_below_zero};
use crate::digest::{Digested, Digester};
use crate::fault::Result;
use crate::joints::InsertSizes;
use crate::point::Point3;
use crate::solid::Solid;

/// A hex nut after ISO 4032, which stands on the ground around the z axis
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HexNut(pub MetricSize);

/// A plain washer of the normal series after ISO 7089, which lies on the ground around the z axis
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Washer(pub MetricSize);

/// A brass insert that a hot iron melts into a printed hole
///
/// No standard has them. The sizes are those of the standard lengths in the RX series of ruthex,
/// which many others sell too. They hang below the ground, with their top at the origin
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeatSetInsert {
    size: MetricSize,
    /// In mm: over the knurls, the length, the hole and the least wall
    row: InsertRow,
}

/// The columns of the table in hundredths of a millimeter
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct InsertRow {
    outer: u16,
    length: u16,
    hole: u16,
    wall: u16,
}

impl HexNut {
    /// The size of its thread
    pub fn size(self) -> MetricSize {
        self.0
    }

    /// Across the flats, the size of the wrench
    pub fn across_flats(self) -> Length {
        self.row()[0]
    }

    /// The least size across the corners
    pub fn across_corners(self) -> Length {
        self.row()[1]
    }

    /// Across sharp corners, which no nut goes beyond
    pub(super) fn sharp_corners(self) -> Length {
        corners(self.across_flats())
    }

    /// The greatest height
    pub fn height(self) -> Length {
        self.row()[2]
    }

    fn row(self) -> [Length; 3] {
        match self.0 {
            MetricSize::M2 => [4.0, 4.32, 1.6],
            MetricSize::M2_5 => [5.0, 5.45, 2.0],
            MetricSize::M3 => [5.5, 6.01, 2.4],
            MetricSize::M4 => [7.0, 7.66, 3.2],
            MetricSize::M5 => [8.0, 8.79, 4.7],
            MetricSize::M6 => [10.0, 11.05, 5.2],
            MetricSize::M8 => [13.0, 14.38, 6.8],
            MetricSize::M10 => [16.0, 17.77, 8.4],
        }
        .map(Length::mm)
    }

    /// The nut with sharp corners and a smooth hole as wide as the screw
    pub fn solid(self) -> Result<Solid> {
        let hole = Solid::cylinder(
            self.0.diameter() * 0.5,
            self.height() + Length::mm(2.0),
            Point3::new(Length::ZERO, Length::ZERO, Length::mm(-1.0)),
        )?;
        hexagon(self.across_flats(), Length::ZERO, self.height())?.cut(&hole)
    }

    /// What to cut from a part for the nut: a hexagon with a gap on each side, from the ground to a
    /// height
    pub fn pocket(self, gap: Length, height: Length) -> Result<Solid> {
        let gap = not_below_zero("gap around a hex nut", gap)?;
        hexagon(self.across_flats() + gap * 2.0, Length::ZERO, height)
    }
}

impl Washer {
    /// The size of the screw
    pub fn size(self) -> MetricSize {
        self.0
    }

    /// The least diameter of the hole
    pub fn hole(self) -> Length {
        self.row()[0]
    }

    /// The greatest outer diameter
    pub fn diameter(self) -> Length {
        self.row()[1]
    }

    /// The nominal thickness
    pub fn thickness(self) -> Length {
        self.row()[2]
    }

    fn row(self) -> [Length; 3] {
        match self.0 {
            MetricSize::M2 => [2.2, 5.0, 0.3],
            MetricSize::M2_5 => [2.7, 6.0, 0.5],
            MetricSize::M3 => [3.2, 7.0, 0.5],
            MetricSize::M4 => [4.3, 9.0, 0.8],
            MetricSize::M5 => [5.3, 10.0, 1.0],
            MetricSize::M6 => [6.4, 12.0, 1.6],
            MetricSize::M8 => [8.4, 16.0, 1.6],
            MetricSize::M10 => [10.5, 20.0, 2.0],
        }
        .map(Length::mm)
    }

    /// The washer
    pub fn solid(self) -> Result<Solid> {
        let [hole, outer, high] = self.row().map(Length::in_mm);
        let (hole, outer) = (hole / 2.0, outer / 2.0);
        lathe(&[(hole, 0.0), (outer, 0.0), (outer, high), (hole, high)])
    }
}

impl HeatSetInsert {
    /// The insert for a screw of this size. There is none for M10
    pub fn new(size: MetricSize) -> Result<Self> {
        let [outer, length, hole, wall] = match size {
            MetricSize::M2 => [360, 400, 320, 130],
            MetricSize::M2_5 => [460, 570, 400, 160],
            MetricSize::M3 => [460, 570, 400, 160],
            MetricSize::M4 => [630, 810, 560, 210],
            MetricSize::M5 => [710, 950, 640, 260],
            MetricSize::M6 => [870, 1270, 800, 330],
            MetricSize::M8 => [1010, 1270, 960, 450],
            MetricSize::M10 => {
                let reason = "the table of heat-set inserts ends at M8";
                return Err(crate::fault::Fault::new(
                    crate::fault::FaultCode::OutOfRange,
                    "heat-set insert",
                    reason,
                )
                .hint("use a hex nut in a pocket for M10"));
            }
        };
        let row = InsertRow {
            outer,
            length,
            hole,
            wall,
        };
        Ok(Self { size, row })
    }

    /// The size of the thread inside
    pub fn size(self) -> MetricSize {
        self.size
    }

    /// The diameter over the knurls
    pub fn diameter(self) -> Length {
        hundredths(self.row.outer)
    }

    /// How long it is
    pub fn length(self) -> Length {
        hundredths(self.row.length)
    }

    /// The diameter of the hole that it melts into
    pub fn hole_diameter(self) -> Length {
        hundredths(self.row.hole)
    }

    /// The least material around it
    pub fn wall(self) -> Length {
        hundredths(self.row.wall)
    }

    /// The least diameter of a round boss that holds it, with the wall counted from the knurls
    pub fn boss_diameter(self) -> Length {
        self.diameter() + self.wall() * 2.0
    }

    /// Its sizes for a pocket of [`InsertOptions`](crate::InsertOptions)
    pub fn sizes(self) -> InsertSizes {
        InsertSizes {
            diameter: self.diameter(),
            length: self.length(),
            hole: self.hole_diameter(),
            thread: self.size.diameter(),
        }
    }

    /// The insert as a sleeve that is as wide as its knurls. It shares material with the part that it
    /// melts into
    pub fn solid(self) -> Result<Solid> {
        let inner = self.size.diameter().in_mm() / 2.0;
        let (outer, low) = (self.diameter().in_mm() / 2.0, -self.length().in_mm());
        lathe(&[(inner, low), (outer, low), (outer, 0.0), (inner, 0.0)])
    }

    /// What to cut from a part: a hole that is deeper than the insert by `spare`, for the plastic
    /// that it pushes down and the tip of the screw. It reaches 1 mm past the face
    pub fn hole(self, spare: Length) -> Result<Solid> {
        let spare = not_below_zero("spare depth below a heat-set insert", spare)?;
        let radius = self.hole_diameter().in_mm() / 2.0;
        let low = -(self.length() + spare).in_mm();
        lathe(&[(0.0, low), (radius, low), (radius, 1.0), (0.0, 1.0)])
    }
}

fn hundredths(count: u16) -> Length {
    Length::mm(f64::from(count) / 100.0)
}

impl Digested for HexNut {
    fn digest_into(&self, d: &mut Digester) {
        let Self(size) = self;
        size.digest_into(d);
    }
}

impl Digested for HeatSetInsert {
    fn digest_into(&self, d: &mut Digester) {
        let Self { size, row } = self;
        let InsertRow {
            outer,
            length,
            hole,
            wall,
        } = row;
        size.digest_into(d);
        for own in [outer, length, hole, wall] {
            d.count(usize::from(*own));
        }
    }
}
