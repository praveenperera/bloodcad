//! What a printer does to sizes

mod margin;
mod material;
mod profile;

use std::fmt;
use std::ops::RangeInclusive;

use feruscad_kernel::{LayerHeight, LongestBridge};
use feruscad_units::{Angle, Clearance, Length, Positive, Quantity};

pub(crate) use margin::PrintArea;
pub use margin::{BedEdges, BedMargin};
pub use material::Material;

use crate::checks::OVERHANG_DEGREES;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::Filament;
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

impl Setting {
    fn length(self) -> Length {
        Length::mm(self.mm)
    }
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
    /// What profiles could not say from the start. None for what nobody gave
    margin: Option<BedMargin>,
    nozzle: Option<Length>,
    /// From upright
    overhang: Option<Angle>,
    bridge: Option<Length>,
    /// In the order of `Material::ALL`
    bias: [Option<Length>; 4],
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
            margin,
            nozzle,
            overhang,
            bridge,
            bias,
        } = self;
        d.all(&[name, bed, gaps, hole, relief, layer]);
        d.added("bed margin", margin.as_ref());
        d.added("nozzle", nozzle.as_ref());
        d.added("most overhang", overhang.as_ref());
        d.added("longest bridge", bridge.as_ref());
        for (material, by) in Material::ALL.iter().zip(bias) {
            d.added(&format!("bias for {}", material.as_str()), by.as_ref());
        }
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
const MARGIN_RANGE: RangeInclusive<f64> = 0.0..=5000.0;
const NOZZLE_RANGE: RangeInclusive<f64> = 0.1..=2.0;
const BRIDGE_RANGE: RangeInclusive<f64> = 0.0..=200.0;
const BIAS_RANGE: RangeInclusive<f64> = -0.5..=0.5;
/// In degrees from upright
const OVERHANG_RANGE: RangeInclusive<f64> = 15.0..=80.0;

/// The nozzle that most printers come with, in mm
pub(crate) const USUAL_NOZZLE: f64 = 0.4;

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
            margin: None,
            nozzle: None,
            overhang: None,
            bridge: None,
            bias: [None; 4],
        }
    }

    /// Reads a profile from JSON. What it leaves out stays a default
    ///
    /// `docs/printers.md` says what goes into one. A field that no profile has is refused, as a
    /// slip in its name would leave a default in place of a measured value
    pub fn parse(text: &str) -> Result<Self> {
        profile::read(text)
    }

    /// The same with a bed of its own size, which has to leave room inside of the bed margin
    pub fn with_bed(self, bed: Bed) -> Result<Self> {
        let take = |name: &str, x: Length| given(&format!("bed {name}"), x, BED_RANGE);
        let made = Self {
            bed: [
                take("width", bed.width)?,
                take("depth", bed.depth)?,
                take("height", bed.height)?,
            ],
            ..self
        };
        made.bed_margin().check(made.bed())?;
        Ok(made)
    }

    /// The same with a strip along the edges of the bed that no part may reach into, such as for a
    /// purge line or clips. Refuses one that leaves no room on the bed
    ///
    /// ```
    /// use feruscad::{BedMargin, Printer, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let printer = Printer::unmeasured().with_bed_margin(BedMargin::uniform(mm(15.0))?)?;
    /// assert_eq!(printer.bed_margin().front(), mm(15.0));
    /// let all = BedMargin::uniform(mm(128.0))?;
    /// assert!(printer.with_bed_margin(all).is_err());
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_bed_margin(self, margin: BedMargin) -> Result<Self> {
        margin.check(self.bed())?;
        Ok(Self {
            margin: Some(margin),
            ..self
        })
    }

    /// The same with the diameter of its nozzle, from 0.1 to 2 mm. The check of thin walls asks for
    /// what it can lay down
    pub fn with_nozzle(self, diameter: Length) -> Result<Self> {
        let nozzle = given("nozzle", diameter, NOZZLE_RANGE)?.length();
        Ok(Self {
            nozzle: Some(nozzle),
            ..self
        })
    }

    /// The same with the farthest that a wall may lean out without supports, from upright and from 15
    /// to 80 degrees
    pub fn with_max_overhang(self, angle: Angle) -> Result<Self> {
        if !OVERHANG_RANGE.contains(&angle.in_degrees()) {
            let (least, most) = OVERHANG_RANGE.into_inner();
            let reason =
                format!("it lies outside of its range from {least} to {most} degrees from upright");
            let near = if angle.in_degrees() < least {
                least
            } else {
                most
            };
            let fault = Fault::new(FaultCode::OutOfRange, "max overhang", reason);
            return Err(fault.measured(angle, Angle::degrees(near)));
        }
        Ok(Self {
            overhang: Some(angle),
            ..self
        })
    }

    /// The same with the longest bridge that it prints without supports, up to 200 mm
    pub fn with_max_bridge(self, length: Length) -> Result<Self> {
        let bridge = given("max bridge", length, BRIDGE_RANGE)?.length();
        Ok(Self {
            bridge: Some(bridge),
            ..self
        })
    }

    /// The same with what the gap of each class of fit needs more, or less, for parts of a material,
    /// from -0.5 to 0.5 mm on each side
    pub fn with_material_clearance_bias(self, material: Material, by: Length) -> Result<Self> {
        let mut bias = self.bias;
        let given = given(&format!("clearance bias for {material}"), by, BIAS_RANGE)?;
        bias[material as usize] = Some(given.length());
        Ok(Self { bias, ..self })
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
    #[must_use]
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

    /// The same for a wall of a filament, whose material may need another gap
    ///
    /// The bias of the material goes on top of each class, and an exact gap stays as it is. The
    /// checks ask for the same, so a model whose parts name a material takes its gaps from here
    ///
    /// Between two walls of different filaments they ask for the larger one of both gaps
    ///
    /// ```
    /// use feruscad::{Color, Filament, Fit, Material, Printer, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let printer = Printer::unmeasured().with_material_clearance_bias(Material::Petg, mm(0.05))?;
    /// let petg = Filament::new(1, "White PETG", Color::rgb(255, 255, 255))?;
    /// assert_eq!(printer.gap_in(Fit::Sliding, &petg), mm(0.25));
    /// assert_eq!(printer.gap(Fit::Sliding), mm(0.2));
    /// # Ok(())
    /// # }
    /// ```
    pub fn gap_in(&self, gap: impl Into<Gap>, filament: &Filament) -> Length {
        self.gap_with(gap.into(), self.bias_for([Some(filament)]))
    }

    /// The gap with a bias on top, unless it is one that no printer changes
    pub(crate) fn gap_with(&self, gap: Gap, bias: Length) -> Length {
        match gap {
            Gap::Fit(_) => self.gap(gap) + bias,
            Gap::Exact(_) => self.gap(gap),
        }
    }

    /// How much more the gap of each class needs on one side for parts of this material. Below zero,
    /// it needs less, and zero when nobody gave one
    pub fn material_clearance_bias(&self, material: Material) -> Length {
        self.bias[material as usize].unwrap_or(Length::ZERO)
    }

    /// How much wider a class of fit is between bodies of these filaments, with an entry for each
    /// body. The one that needs the most decides. A body without a filament, or with one of no known
    /// family, needs what is usual, and so do no bodies at all
    pub(crate) fn bias_for<'f>(
        &self,
        filaments: impl IntoIterator<Item = Option<&'f Filament>>,
    ) -> Length {
        let bias = filaments.into_iter().map(|own| {
            let material = own.and_then(Filament::material);
            material.map_or(Length::ZERO, |m| self.material_clearance_bias(m))
        });
        bias.reduce(|a, b| if b > a { b } else { a })
            .unwrap_or(Length::ZERO)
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

    /// The strip along its edges that parts keep free
    pub fn bed_margin(&self) -> BedMargin {
        self.margin.unwrap_or_default()
    }

    /// Whether somebody gave that strip, also when it is zero, and it is no default
    pub fn has_own_bed_margin(&self) -> bool {
        self.margin.is_some()
    }

    /// The bed with its margin
    pub(crate) fn area(&self) -> PrintArea {
        PrintArea {
            bed: self.bed(),
            margin: self.bed_margin(),
        }
    }

    /// The diameter of its nozzle, which is 0.4 mm when nobody gave one
    pub fn nozzle(&self) -> Length {
        self.nozzle.unwrap_or(Length::mm(USUAL_NOZZLE))
    }

    /// The farthest that a wall may lean out without supports, from upright. It is 50 degrees when
    /// nobody gave one
    pub fn max_overhang(&self) -> Angle {
        let usual = Angle::degrees(90.0 - OVERHANG_DEGREES);
        self.overhang.unwrap_or(usual)
    }

    /// The longest bridge that it prints without supports, if somebody gave one. Without it, checks
    /// take 20 mm
    pub fn max_bridge(&self) -> Option<Length> {
        self.bridge
    }

    /// The longest bridge that checks let pass without supports
    pub(crate) fn longest_bridge(&self) -> LongestBridge {
        self.bridge.map_or(LongestBridge::USUAL, |length| {
            LongestBridge::new(length.in_mm()).expect("the profile keeps its bridge in range")
        })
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
    /// with 5 mm to spare on both sides inside of the bed margin
    ///
    /// Dovetails and fixed pins make a piece longer, so it takes the joint of the seams too. Refuses
    /// a length that is no number above zero, and a joint that takes up the whole bed
    pub fn pieces_for(&self, length: Length, joint: &Joint) -> Result<usize> {
        let length = Positive::new(length).map_err(|e| Fault::from(e).about("pieces, length"))?;
        let length = length.get().in_mm();
        let size = self.area().size();
        let room = size.x.min(size.y) - 2.0 * SPACING;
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

    /// Every value by its name in a profile, in the order of its fields
    pub(crate) fn settings(&self) -> Vec<PrinterValue> {
        let measured = |(name, s): (String, Setting)| PrinterValue {
            name,
            value: Length::mm(s.mm).into(),
            is_given: s.is_given,
            is_optional: false,
        };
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
        let margin = self.bed_margin().named().map(|(edge, by)| PrinterValue {
            name: format!("{MARGIN}.{edge}"),
            value: by.into(),
            is_given: self.margin.is_some(),
            is_optional: true,
        });
        let single = [
            PrinterValue {
                name: "nozzle_mm".into(),
                value: self.nozzle().into(),
                is_optional: true,
                is_given: self.nozzle.is_some(),
            },
            PrinterValue {
                name: "max_overhang_deg".into(),
                value: self.max_overhang().into(),
                is_optional: true,
                is_given: self.overhang.is_some(),
            },
            PrinterValue {
                name: "max_bridge_mm".into(),
                value: Length::mm(self.longest_bridge().mm()).into(),
                is_optional: true,
                is_given: self.bridge.is_some(),
            },
        ];
        let bias = Material::ALL.map(|m| PrinterValue {
            name: format!("{BIAS}.{}", m.as_str()),
            value: self.material_clearance_bias(m).into(),
            is_optional: true,
            is_given: self.bias[m as usize].is_some(),
        });
        bed.chain(gaps)
            .chain(rest.map(|(name, s)| (name.into(), s)))
            .map(measured)
            .chain(margin)
            .chain(single)
            .chain(bias)
            .collect()
    }

    /// Every length with its name in a profile, and with the default where nobody measured it
    ///
    /// Those that a profile may leave out without being incomplete are only here when it has them, such
    /// as the margin of the bed. [`Self::left_out`] names the others
    pub fn values(&self) -> Vec<(String, Length)> {
        let known = |own: PrinterValue| {
            let length = own.value.typed().ok()?;
            (own.is_given || !own.is_optional).then_some((own.name, length))
        };
        self.settings().into_iter().filter_map(known).collect()
    }

    /// The names of the values that should be measured and that nobody has, so that the default counts
    pub fn defaults(&self) -> Vec<String> {
        let all = self.settings().into_iter();
        all.filter(|own| !own.is_given && !own.is_optional)
            .map(|own| own.name)
            .collect()
    }

    /// The names of the values that a profile may have and this one leaves out, such as `nozzle_mm`
    ///
    /// The checks go by their usual numbers then, and `report.json` marks them as defaults
    pub fn left_out(&self) -> Vec<String> {
        let all = self.settings().into_iter();
        all.filter(|own| !own.is_given && own.is_optional)
            .map(|own| own.name)
            .collect()
    }
}

/// The names of the fields of a profile that hold several values
const MARGIN: &str = "bed_margin_mm";
const BIAS: &str = "material_clearance_bias_mm";

/// A value of a printer for people and programs
pub(crate) struct PrinterValue {
    pub(crate) name: String,
    /// What the checks go by, so the usual one when nobody gave another
    pub(crate) value: Quantity,
    pub(crate) is_given: bool,
    /// A profile without it is complete
    pub(crate) is_optional: bool,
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
