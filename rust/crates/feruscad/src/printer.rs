//! What a printer does to sizes

mod profile;

use std::fmt;
use std::ops::RangeInclusive;

use feruscad_kernel::LayerHeight;
use feruscad_units::{Clearance, Length, Positive};

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::joint::Joint;

/// How tight two printed parts sit in each other
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fit {
    /// Goes together with force and stays, such as a pin for good
    Press,
    /// Goes together by hand and holds by friction, such as a plug
    Snug,
    /// Moves freely without wobbling much, such as a drawer or a lid
    Sliding,
    /// Drops in or turns with room to spare, such as a hinge
    Loose,
}

impl Fit {
    /// All classes, from tight to loose
    pub const ALL: [Self; 4] = [Self::Press, Self::Snug, Self::Sliding, Self::Loose];

    /// The name in profiles and reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Press => "press",
            Self::Snug => "snug",
            Self::Sliding => "sliding",
            Self::Loose => "loose",
        }
    }
}

impl fmt::Display for Fit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Digested for Fit {
    fn digest_into(&self, d: &mut Digester) {
        d.text(self.as_str());
    }
}

/// The room between two walls: as the printer needs it for a class, or a number that no printer
/// changes
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    /// What the printer needs for the class
    Fit(Fit),
    /// Exactly this much
    Exact(Clearance),
}

impl From<Fit> for Gap {
    fn from(fit: Fit) -> Self {
        Self::Fit(fit)
    }
}

impl From<Clearance> for Gap {
    fn from(gap: Clearance) -> Self {
        Self::Exact(gap)
    }
}

impl Digested for Gap {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Fit(fit) => {
                d.text("fit");
                fit.digest_into(d);
            }
            Self::Exact(gap) => {
                d.text("exact");
                gap.gap().digest_into(d);
            }
        }
    }
}

/// The space that a printer can print in
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    /// From left to right
    pub width: Length,
    /// From front to back
    pub depth: Length,
    /// From the bed up
    pub height: Length,
}

/// A number of a printer, and whether somebody measured it
#[derive(Clone, Copy, Debug, PartialEq)]
struct Setting {
    mm: f64,
    is_given: bool,
}

impl Digested for Setting {
    fn digest_into(&self, d: &mut Digester) {
        let Self { mm, is_given } = self;
        d.number(*mm);
        is_given.digest_into(d);
    }
}

const fn assumed(mm: f64) -> Setting {
    Setting {
        mm,
        is_given: false,
    }
}

/// What a printer does to sizes
///
/// Values that nobody has measured are defaults, and every report says which ones
#[derive(Clone, Debug, PartialEq)]
pub struct Printer {
    name: Option<String>,
    bed: [Setting; 3],
    /// In the order of `Fit::ALL`
    gaps: [Setting; 4],
    hole: Setting,
    relief: Setting,
    layer: Setting,
}

impl Digested for Printer {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            name,
            bed,
            gaps,
            hole,
            relief,
            layer,
        } = self;
        d.all(&[name, bed, gaps, hole, relief, layer]);
    }
}

/// The least gap for a part that goes in by hand, in mm. A check of a clearance allows 0.02 mm of
/// error, and has to tell the gap from none
pub(crate) const LEAST_GAP: f64 = 0.03;

/// What each value may be, in mm
const BED_RANGE: RangeInclusive<f64> = 20.0..=5000.0;
const HOLE_RANGE: RangeInclusive<f64> = -1.0..=2.0;
const RELIEF_RANGE: RangeInclusive<f64> = 0.0..=1.0;
const LAYER_RANGE: RangeInclusive<f64> = 0.05..=1.0;

/// Only parts that go together with force may overlap
fn gap_range(fit: Fit) -> RangeInclusive<f64> {
    let least = if fit == Fit::Press { -0.5 } else { LEAST_GAP };
    least..=2.0
}

/// The first class whose gap is smaller than that of the tighter one before it, and that one
fn out_of_order(gaps: &[Setting; 4]) -> Option<(usize, usize)> {
    (1..4)
        .find(|&i| gaps[i].mm < gaps[i - 1].mm)
        .map(|i| (i, i - 1))
}

/// The least that a piece of a split part has of its length without its joint, in mm
const LEAST_SHARE: f64 = 1.0;

/// The room between parts on the bed and beside them, in mm
pub(crate) const SPACING: f64 = 5.0;

impl Printer {
    /// A printer that nobody has measured, with a bed of 256 mm each way
    pub fn unmeasured() -> Self {
        Self {
            name: None,
            bed: [assumed(256.0); 3],
            gaps: [0.0, 0.1, 0.2, 0.3].map(assumed),
            hole: assumed(0.2),
            relief: assumed(0.15),
            layer: assumed(0.2),
        }
    }

    /// Reads a profile from JSON. What it leaves out stays a default
    ///
    /// `docs/printers.md` says what goes into one. A field that no profile has is refused, as a
    /// slip in its name would leave a default in place of a measured value
    pub fn parse(text: &str) -> Result<Self> {
        profile::read(text)
    }

    /// The same with a bed of its own size
    pub fn with_bed(self, bed: Bed) -> Result<Self> {
        let take = |name: &str, x: Length| given(&format!("bed {name}"), x, BED_RANGE);
        Ok(Self {
            bed: [
                take("width", bed.width)?,
                take("depth", bed.depth)?,
                take("height", bed.height)?,
            ],
            ..self
        })
    }

    /// The same with a measured gap for one class. A press fit may have a gap below zero, which is
    /// an overlap
    ///
    /// Give looser classes first when they get wider, as no class may be tighter than the one
    /// before it
    pub fn with_gap(self, fit: Fit, gap: Length) -> Result<Self> {
        let place = fit as usize;
        let mut gaps = self.gaps;
        gaps[place] = given(&format!("{fit} gap"), gap, gap_range(fit))?;
        if let Some((i, before)) = out_of_order(&gaps) {
            let reason = format!(
                "the gap for {} is smaller than the one for {}",
                Fit::ALL[i],
                Fit::ALL[before]
            );
            let found = Length::mm(gaps[i].mm);
            return Err(Fault::new(FaultCode::BadOptions, "printer", reason)
                .measured(found, Length::mm(gaps[before].mm)));
        }
        Ok(Self { gaps, ..self })
    }

    /// The same with a measured allowance for round holes, which come out smaller than modeled
    pub fn with_hole_allowance(self, by: Length) -> Result<Self> {
        Ok(Self {
            hole: given("hole allowance", by, HOLE_RANGE)?,
            ..self
        })
    }

    /// The same with a name, for the report
    pub fn named(self, name: &str) -> Self {
        Self {
            name: Some(name.trim().into()),
            ..self
        }
    }

    /// The name, if it has one
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The space between two walls that face each other. Below zero, they overlap by that much
    ///
    /// It is for one side, so a square peg is twice this narrower than its hole
    pub fn gap(&self, gap: impl Into<Gap>) -> Length {
        match gap.into() {
            Gap::Fit(fit) => Length::mm(self.gaps[fit as usize].mm),
            Gap::Exact(gap) => gap.gap(),
        }
    }

    /// The diameter to model for a round hole that should measure `diameter` after printing, since
    /// holes shrink
    ///
    /// It is for a hole that stands upright on the bed
    pub fn hole(&self, diameter: Length) -> Length {
        diameter + Length::mm(self.hole.mm)
    }

    /// The space that it can print in
    pub fn bed(&self) -> Bed {
        let [width, depth, height] = self.bed.map(|s| Length::mm(s.mm));
        Bed {
            width,
            depth,
            height,
        }
    }

    /// The height of the first layer
    pub fn first_layer(&self) -> Length {
        Length::mm(self.layer.mm)
    }

    /// The height of a layer for checks. A slicer takes thinner ones than the first where it wants
    pub(crate) fn thin_layer(&self) -> LayerHeight {
        LayerHeight::new(self.layer.mm.min(0.2)).expect("the profile keeps its layers in range")
    }

    /// How much wider than modeled the first layer comes out on each side
    pub fn first_layer_spread(&self) -> Length {
        Length::mm(self.relief.mm)
    }

    /// How many pieces a length needs, so that each one fits on the bed in any turn by 90 degrees,
    /// with 5 mm to spare on both sides
    ///
    /// Dovetails and fixed pins make a piece longer, so it takes the joint of the seams too. Refuses
    /// a length that is no number above zero, and a joint that takes up the whole bed
    pub fn pieces_for(&self, length: Length, joint: &Joint) -> Result<usize> {
        let length = Positive::new(length).map_err(|e| Fault::from(e).about("pieces, length"))?;
        let length = length.get().in_mm();
        let room = self.bed[0].mm.min(self.bed[1].mm) - 2.0 * SPACING;
        if length <= room + 1e-9 {
            return Ok(1);
        }
        let reach = joint.reach().in_mm();
        let left = room - reach;
        if left < LEAST_SHARE {
            let reason = format!(
                "a joint that reaches {} into its neighbor leaves no room for a piece on the bed",
                joint.reach()
            );
            return Err(Fault::new(FaultCode::OutOfRange, "pieces, joint", reason)
                .measured(joint.reach(), Length::mm((room - LEAST_SHARE).max(0.0))));
        }
        Ok((length / left - 1e-9).ceil() as usize)
    }

    /// Every value by its name in a profile
    fn settings(&self) -> Vec<(String, Setting)> {
        let bed = ["width", "depth", "height"]
            .iter()
            .zip(self.bed)
            .map(|(name, s)| (format!("bed_mm.{name}"), s));
        let gaps = Fit::ALL
            .iter()
            .zip(self.gaps)
            .map(|(fit, s)| (format!("fits_mm.{fit}"), s));
        let rest = [
            ("hole_allowance_mm", self.hole),
            ("first_layer.relief_mm", self.relief),
            ("first_layer.height_mm", self.layer),
        ];
        bed.chain(gaps)
            .chain(rest.map(|(name, s)| (name.into(), s)))
            .collect()
    }

    /// Every value with its name in a profile
    pub fn values(&self) -> Vec<(String, Length)> {
        self.settings()
            .into_iter()
            .map(|(name, s)| (name, Length::mm(s.mm)))
            .collect()
    }

    /// The names of the values that nobody has measured
    pub fn defaults(&self) -> Vec<String> {
        self.settings()
            .into_iter()
            .filter(|(_, s)| !s.is_given)
            .map(|(name, _)| name)
            .collect()
    }
}

/// Takes a number and remembers that it was given
fn given(name: &str, value: Length, range: RangeInclusive<f64>) -> Result<Setting> {
    let mm = value.in_mm();
    if range.contains(&mm) {
        // no value is a zero below zero
        return Ok(Setting {
            mm: mm + 0.0,
            is_given: true,
        });
    }
    let (least, most) = range.into_inner();
    let near = Length::mm(if mm < least { least } else { most });
    let reason = format!("it lies outside of its range from {least} mm to {most} mm");
    Err(Fault::new(FaultCode::OutOfRange, name, reason).measured(value, near))
}
