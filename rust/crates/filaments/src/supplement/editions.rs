//! Several editions of one data sheet, and what they say together about the same bars
//!
//! A maker prints the same results again and again, and one edition may say what another leaves out. The files hold what
//! each of them says. What follows from all of them together is decided here, in one place

use std::fmt;

use feruscad_strength::{Date, EditionsDiffer, Known, Pulled, Temperature, Treated, Values};
use feruscad_units::{Length, Positive, Pressure};

use super::{CatalogBars, Made, Measured, Record, Settings, Standards, treatment};
use crate::catalog::Product;
use crate::published::{Direction, Kind, Published, Unit};

/// Whether an edition came out before the present one
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Age {
    /// Before it
    Older,
    /// After it. The present one is the one that the values were taken from
    Newer,
}

impl fmt::Display for Age {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Older => "older",
            Self::Newer => "newer",
        })
    }
}

/// A copy that the Internet Archive took from the address of the maker, who does not serve the file any more
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptCopy {
    /// Where the copy is
    pub address: String,
    /// When it was taken
    pub taken_on: Date,
    /// The digest that the archive gives for it, which the file that was read here has. SHA-1 in the letters of base 32
    pub digest: String,
}

/// Another melt index than that of the present edition, both in g/10 min
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeltIndex {
    /// In the present edition
    pub present: f64,
    /// In this one
    pub here: f64,
}

/// The sizes of a bar with wide ends that was pulled, all in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PullBar {
    /// Of the whole bar
    pub length: f64,
    /// Between the wide ends
    pub between_ends: f64,
    /// Of the narrow part with straight sides
    pub narrow_length: f64,
    /// Of the ends
    pub width: f64,
    /// Of the narrow part
    pub narrow_width: f64,
    /// Of the roundings between the two
    pub radius: f64,
    /// Of the whole bar
    pub thickness: f64,
}

impl fmt::Display for PullBar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            length,
            between_ends,
            narrow_length,
            width,
            narrow_width,
            radius,
            thickness,
        } = self;
        write!(
            f,
            "{length} x {width} x {thickness} mm, {between_ends} mm between the ends, {narrow_width} mm wide for {narrow_length} mm, roundings of {radius} mm"
        )
    }
}

/// The sizes of a straight bar that was bent, all in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendBar {
    /// Of the whole bar
    pub length: f64,
    /// Between the supports
    pub between_supports: f64,
    /// Of the bar
    pub width: f64,
    /// Of the bar, which is its height in the test
    pub thickness: f64,
}

impl fmt::Display for BendBar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            length,
            between_supports,
            width,
            thickness,
        } = self;
        write!(
            f,
            "{length} x {width} x {thickness} mm, {between_supports} mm between the supports"
        )
    }
}

/// The bars that a sheet draws, for all of its tests of a kind
#[derive(Clone, Debug, PartialEq)]
pub struct Shapes {
    /// Of pulls
    pub pull: Known<PullBar>,
    /// Of bends
    pub bend: Known<BendBar>,
}

impl Shapes {
    /// The first bar that both draw, and not the same
    pub(super) fn other(&self, there: &Self) -> Option<String> {
        fn other<T: PartialEq + fmt::Display>(
            test: &str,
            here: &Known<T>,
            there: &Known<T>,
        ) -> Option<String> {
            let (here, there) = here.said().zip(there.said())?;
            let differs = here != there;
            differs.then(|| format!("{test} of bars of {there} in place of {here}"))
        }
        other("pulls", &self.pull, &there.pull).or_else(|| other("bends", &self.bend, &there.bend))
    }
}

impl fmt::Display for Shapes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { pull, bend } = self;
        write!(f, "bars of pulls: {pull}; bars of bends: {bend}")
    }
}

/// A setting that no field of [`Settings`] has, on which an edition contradicts the present one
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherSetting {
    /// What it is, such as `layers at the top and the bottom`
    pub what: String,
    /// What the present edition says
    pub present: String,
    /// What this one says
    pub here: String,
}

/// Another edition of the data sheet of a file, from the maker
#[derive(Clone, Debug, PartialEq)]
pub struct Edition {
    /// The names of the file and the edition, such as `polymaker-polylite-pla/v5.3`
    pub id: String,
    /// Whether it came out before the present one
    pub age: Age,
    /// Where the maker has or had it
    pub address: String,
    /// The copy that was read, if the maker does not serve it any more
    pub kept_copy: Option<KeptCopy>,
    /// Its version
    pub revision: String,
    /// When it was read
    pub read_on: Date,
    /// Its melt index, if that is another one
    pub melt_index: Option<MeltIndex>,
    /// The rules of its tests
    pub standards: Standards,
    /// The bars that it draws
    pub shapes: Shapes,
    /// What it says about bars that the present one tells about too
    pub bars: Vec<EditionBars>,
}

impl Edition {
    /// Such as `older edition V5.3`
    pub fn name(&self) -> String {
        format!("{} edition {}", self.age, self.revision)
    }
}

/// Which bars of the present edition an entry of another one is about
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum About {
    /// Those behind the values of the catalog, by the id of their [`CatalogBars`]
    CatalogBars(String),
    /// Those of all records of the file
    Records,
}

/// What another edition says about the same bars
#[derive(Clone, Debug, PartialEq)]
pub struct EditionBars {
    /// Which ones
    pub about: About,
    /// How they were printed
    pub settings: Box<Settings>,
    /// What it contradicts beside that
    pub other_settings: Vec<OtherSetting>,
    /// What was done to them before the test, as written
    pub conditioning: Known<String>,
    /// Whether that was a treatment that changes the plastic
    pub treated: Known<Treated>,
    /// Every result that the present edition has too, and no other
    pub results: Vec<EditionResult>,
    /// Every result of the present edition that this one does not have, or not in a way that can be compared
    pub lacks: Vec<(Kind, Direction)>,
    /// Where it says so
    pub found: String,
    /// What a reader has to know before relying on it
    pub note: Known<String>,
}

/// One result, in the numbers of an edition
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditionResult {
    /// What was measured
    pub kind: Kind,
    /// How the bars lay
    pub direction: Direction,
    /// The unit of both numbers
    pub unit: Unit,
    /// The average
    pub average: f64,
    /// The number behind the `±`
    pub plus_minus: Option<f64>,
}

impl EditionResult {
    /// The average with its `±` and the unit
    pub fn numbers(&self) -> String {
        let Self {
            unit,
            average,
            plus_minus,
            ..
        } = self;
        match plus_minus {
            Some(plus_minus) => format!("{average} ± {plus_minus} {unit}"),
            None => format!("{average} {unit}"),
        }
    }

    pub(crate) fn is_of_the_same(&self, other: &Self) -> bool {
        self.kind == other.kind && self.direction == other.direction
    }

    /// Those of the catalog for a product from one document. A result without a direction is no test of printed bars
    pub(crate) fn of_catalog(product: &Product, address: &str) -> Vec<Self> {
        let own = product.mechanical.iter();
        own.filter(|v| v.source_url == address && v.direction != Direction::NotSaid)
            .map(Self::of_value)
            .collect()
    }

    pub(crate) fn of_value(value: &Published) -> Self {
        Self {
            kind: value.property,
            direction: value.direction,
            unit: value.unit,
            average: value.value,
            plus_minus: value.plus_minus,
        }
    }

    /// The one of a record. Nothing if it is no average of a stress in a direction
    pub(crate) fn of_record(record: &Record) -> Option<Self> {
        let (kind, results) = match &record.measured {
            Measured::Strength(r) => (Kind::TensileStrength, r),
            Measured::Stiffness(r) => (Kind::TensileModulus, r),
            Measured::BendingStrength(r) => (Kind::FlexuralStrength, r),
            Measured::BendingStiffness(r) => (Kind::FlexuralModulus, r),
            _ => return None,
        };
        let Values::Average { of, spread, .. } = &results.values else {
            return None;
        };
        Some(Self {
            kind,
            direction: direction(&record.pulled)?,
            unit: Unit::Mpa,
            average: of.get().in_mpa(),
            plus_minus: spread.said().map(|s| s.by().in_mpa()),
        })
    }
}

fn direction(pulled: &Pulled) -> Option<Direction> {
    match pulled {
        Pulled::InLayers(_) => Some(Direction::Flat),
        Pulled::AcrossLayers => Some(Direction::Upright),
        Pulled::NotSaid => None,
    }
}

/// Whether two printed numbers are the same one. A change of the unit may move the last digits of an `f64`
fn is_same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

impl fmt::Display for EditionResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.kind, self.direction, self.numbers())
    }
}

/// A `±` that is larger in another edition, for the same average. The larger one counts
#[derive(Clone, Debug, PartialEq)]
pub struct LargerSpread {
    /// Which edition has it, such as `newer edition V5.5`
    pub edition: String,
    /// The result there
    pub result: EditionResult,
}

/// What editions of the same series as the present one say together with it
#[derive(Clone, Debug, PartialEq)]
pub struct SameSeries {
    /// The names of those editions
    pub others: Vec<String>,
    /// How the bars were printed. What editions contradict counts as not said
    pub settings: Box<Settings>,
    /// What was done to them before the test
    pub conditioning: Known<String>,
    /// Whether that was a treatment that changes the plastic
    pub treated: Known<Treated>,
    /// What counts as not said because editions contradict each other
    pub differ: Vec<EditionsDiffer>,
    /// Every `±` that is larger in one of those editions
    pub larger: Vec<LargerSpread>,
    /// Each of those editions with its address, in words
    pub read: Vec<String>,
}

/// What all editions of a sheet say together about some bars
#[derive(Clone, Debug, PartialEq)]
pub enum Together {
    /// Every average, direction, standard and shape is the same in all of them, so it is one series of tests, and one may say what another leaves out
    OneSeries {
        /// The names of the others
        others: Vec<String>,
        /// How the bars were printed. What editions contradict counts as not said
        settings: Box<Settings>,
        /// What was done to them before the test
        conditioning: Known<String>,
        /// Whether that was a treatment that changes the plastic
        treated: Known<Treated>,
        /// What counts as not said because editions contradict each other
        differ: Vec<EditionsDiffer>,
        /// Every `±` that is larger in another edition
        larger: Vec<LargerSpread>,
        /// Each of the other editions with its address, in words
        read: Vec<String>,
    },
    /// An edition gives another standard or shape of the bars. Nobody knows which bars it tells about, so none of them adds anything
    OtherTests {
        /// Which edition gives what in place of what
        why: String,
    },
    /// An edition gives another average. A spool with this name may be the plastic of either, so both count against a part,
    /// and no part holds by one of them until somebody says which edition belongs to the spool
    OtherAverages {
        /// Which edition gives what in place of what
        why: String,
        /// The ids of the editions with another average
        editions: Vec<String>,
        /// Editions of the same series as the present one, merged with it so their larger spreads, contradicting
        /// settings, conditioning and treatment are preserved
        same_series: Option<SameSeries>,
    },
}

/// What the present edition says about some bars
pub(super) struct Present<'a> {
    settings: &'a Settings,
    conditioning: &'a Known<String>,
    treated: &'a Known<Treated>,
    /// The standard and what it is for, once for each
    standards: Vec<(Kind, &'a Known<String>)>,
    pub(super) results: Vec<EditionResult>,
}

impl<'a> Present<'a> {
    pub(super) fn of_bars(bars: &'a CatalogBars, results: Vec<EditionResult>) -> Self {
        Self {
            settings: &bars.settings,
            conditioning: &bars.conditioning,
            treated: &bars.treated,
            standards: [Kind::TensileStrength, Kind::FlexuralStrength]
                .map(|kind| (kind, bars.standards.of(kind)))
                .into(),
            results,
        }
    }

    /// Nothing for bars that were not printed. `results` are those of all records of the file
    pub(super) fn of_record(record: &'a Record, results: Vec<EditionResult>) -> Option<Self> {
        let Known::Is(Made::Printed(settings)) = &record.made else {
            return None;
        };
        Some(Self {
            settings,
            conditioning: &record.conditioning,
            treated: &record.treated,
            standards: EditionResult::of_record(record)
                .map(|result| (result.kind, &record.standard))
                .into_iter()
                .collect(),
            results,
        })
    }

    /// The first standard that is another one there. One that only one of the two names is another one too
    pub(super) fn other_standard(&self, there: &Standards) -> Option<String> {
        let mut own = self.standards.iter();
        own.find_map(|(kind, own)| {
            let there = there.of(*kind);
            (there != *own).then(|| format!("{kind} by {there} in place of {own}"))
        })
    }

    /// The first average that is another one there. An edition that lacks a result, or has one that cannot be compared
    /// here, was not read to the end, and is an error
    pub(super) fn other_average(&self, there: &EditionBars) -> Result<Option<String>, String> {
        let mut other = None;
        for own in &self.results {
            let is_own = |(kind, direction): &&(Kind, Direction)| {
                *kind == own.kind && *direction == own.direction
            };
            let lacks = there.lacks.iter().filter(is_own).count();
            let mut same = there.results.iter().filter(|r| r.is_of_the_same(own));
            let first = same.next();
            if first.is_none() && lacks == 1 {
                continue;
            }
            let (Some(result), None, 0) = (first, same.next(), lacks) else {
                return Err(format!("it needs one result to compare with {own}"));
            };
            if result.unit != own.unit {
                return Err(format!("{result} has another unit than {own}"));
            }
            if !is_same(result.average, own.average) && other.is_none() {
                other = Some(format!("{result} in place of {own}"));
            }
        }
        let has = |r: &EditionResult| self.results.iter().any(|own| own.is_of_the_same(r));
        if let Some(more) = there.results.iter().find(|r| !has(r)) {
            return Err(format!("nothing here can be compared with {more}"));
        }
        let is_here = |(kind, direction): &&(Kind, Direction)| {
            let mut own = self.results.iter();
            own.any(|r| r.kind == *kind && r.direction == *direction)
        };
        match there.lacks.iter().find(|lacks| !is_here(lacks)) {
            Some((kind, direction)) => Err(format!(
                "it says that it lacks {kind} {direction}, which the present edition does not have either"
            )),
            None => Ok(other),
        }
    }

    /// What they say together, where every average, standard and shape is the same
    ///
    /// A setting that editions contradict does not part a series: the same averages down to the last digit are no
    /// second series of tests. It counts as not said, and all of what they say is shown
    pub(super) fn with(&self, others: &[(&Edition, &EditionBars)]) -> Together {
        let SameSeries {
            others,
            settings,
            conditioning,
            treated,
            differ,
            larger,
            read,
        } = self.merge_series(others);
        Together::OneSeries {
            others,
            settings,
            conditioning,
            treated,
            differ,
            larger,
            read,
        }
    }

    /// Merges same-series editions with the present one
    pub(super) fn merge_series(&self, others: &[(&Edition, &EditionBars)]) -> SameSeries {
        let mut merge = Merge {
            others,
            differ: Vec::new(),
        };
        let s = self.settings;
        let mm = |length: &Positive<Length>| format!("{} mm", length.get().in_mm());
        let settings = Settings {
            printer: merge.one(
                "printer",
                &s.printer,
                |b| &b.settings.printer,
                String::clone,
            ),
            nozzle: merge.one("width of the nozzle", &s.nozzle, |b| &b.settings.nozzle, mm),
            layer: merge.one("height of the layers", &s.layer, |b| &b.settings.layer, mm),
            walls: merge.one("walls", &s.walls, |b| &b.settings.walls, u64::to_string),
            infill_percent: merge.one(
                "filling",
                &s.infill_percent,
                |b| &b.settings.infill_percent,
                |percent| format!("{percent} %"),
            ),
            pattern: merge.one(
                "pattern of the filling",
                &s.pattern,
                |b| &b.settings.pattern,
                String::clone,
            ),
            raster: merge.one(
                "angles of the lines",
                &s.raster,
                |b| &b.settings.raster,
                String::clone,
            ),
            nozzle_heat: merge.one(
                "heat of the nozzle",
                &s.nozzle_heat,
                |b| &b.settings.nozzle_heat,
                Temperature::to_string,
            ),
            bed_heat: merge.one(
                "heat of the bed",
                &s.bed_heat,
                |b| &b.settings.bed_heat,
                Temperature::to_string,
            ),
            speed: merge.one(
                "speed",
                &s.speed,
                |b| &b.settings.speed,
                |speed| format!("{speed} mm/s"),
            ),
        };
        merge.other_settings();
        let conditioning = merge.one(
            "what was done to the bars",
            self.conditioning,
            |b| &b.conditioning,
            String::clone,
        );
        let treated = merge.one(
            "treatment",
            self.treated,
            |b| &b.treated,
            |t| treatment(&Known::Is(t.clone())).to_string(),
        );
        SameSeries {
            others: others.iter().map(|(edition, _)| edition.name()).collect(),
            settings: Box::new(settings),
            conditioning,
            treated,
            differ: merge.differ,
            larger: self.larger(others),
            read: others.iter().map(|(e, bars)| as_read(e, bars)).collect(),
        }
    }

    fn larger(&self, others: &[(&Edition, &EditionBars)]) -> Vec<LargerSpread> {
        let mut larger = Vec::new();
        for own in &self.results {
            let there = others.iter().filter_map(|(edition, bars)| {
                let result = *bars.results.iter().find(|r| r.is_of_the_same(own))?;
                Some((edition, result))
            });
            // a number without a ± stays one, since nobody calls it an average here
            let is_larger = |(_, r): &(&&Edition, EditionResult)| {
                own.plus_minus.zip(r.plus_minus).is_some_and(|(a, b)| b > a)
            };
            let by = |r: &EditionResult| r.plus_minus.unwrap_or_default();
            let most = there
                .filter(is_larger)
                .max_by(|(_, a), (_, b)| by(a).total_cmp(&by(b)));
            larger.extend(most.map(|(edition, result)| LargerSpread {
                edition: edition.name(),
                result,
            }));
        }
        larger
    }
}

fn as_read(edition: &Edition, bars: &EditionBars) -> String {
    let Edition {
        id: _,
        age: _,
        address,
        kept_copy,
        revision: _,
        read_on,
        melt_index: _,
        standards: _,
        shapes: _,
        bars: _,
    } = edition;
    let mut read = format!("{}, {address}", edition.name());
    if let Some(KeptCopy {
        address,
        taken_on,
        digest: _,
    }) = kept_copy
    {
        read += &format!(
            ", which the maker does not serve any more, in the copy of {taken_on} at {address}"
        );
    }
    read += &format!(", read on {read_on}: {}", bars.found);
    if let Known::Is(note) = &bars.note {
        read += &format!(". {note}");
    }
    read
}

/// Settles one thing after the other between the present edition and the others
struct Merge<'a> {
    others: &'a [(&'a Edition, &'a EditionBars)],
    differ: Vec<EditionsDiffer>,
}

impl<'a> Merge<'a> {
    fn one<T: Clone + PartialEq + 'a>(
        &mut self,
        what: &str,
        present: &Known<T>,
        of: impl Fn(&'a EditionBars) -> &'a Known<T>,
        show: impl Fn(&T) -> String,
    ) -> Known<T> {
        let others = (self.others.iter())
            .filter_map(|(edition, bars)| Some((&edition.revision, of(bars).said()?)));
        let others: Vec<(&String, &T)> = others.collect();
        let mut said = present.said().into_iter().chain(others.iter().map(|o| o.1));
        let Some(first) = said.next() else {
            return Known::NotSaid;
        };
        if said.all(|value| value == first) {
            return Known::Is(first.clone());
        }
        let others = others.into_iter();
        self.differ.push(EditionsDiffer {
            what: what.into(),
            now: present
                .said()
                .map_or(Known::NotSaid, |v| Known::Is(show(v))),
            others: others
                .map(|(edition, v)| (edition.clone(), show(v)))
                .collect(),
        });
        Known::NotSaid
    }

    /// Those that have no field of their own, each of which contradicts the present edition
    fn other_settings(&mut self) {
        for (edition, bars) in self.others {
            for OtherSetting {
                what,
                present,
                here,
            } in &bars.other_settings
            {
                let said = (edition.revision.clone(), here.clone());
                let now = Known::Is(present.clone());
                let mut known = self.differ.iter_mut();
                match known.find(|d| d.what == *what && d.now == now) {
                    Some(differ) => differ.others.push(said),
                    None => self.differ.push(EditionsDiffer {
                        what: what.clone(),
                        now,
                        others: vec![said],
                    }),
                }
            }
        }
    }
}

impl Together {
    /// Merged settings, conditioning and treatment from same-series editions, if any
    pub(crate) fn merged(&self) -> Option<(&Settings, &Known<String>, &Known<Treated>)> {
        match self {
            Self::OneSeries {
                settings,
                conditioning,
                treated,
                ..
            } => Some((settings, conditioning, treated)),
            Self::OtherAverages {
                same_series: Some(series),
                ..
            } => Some((&series.settings, &series.conditioning, &series.treated)),
            Self::OtherTests { .. }
            | Self::OtherAverages {
                same_series: None, ..
            } => None,
        }
    }

    /// Behind the name of the document, so that every answer names every edition that it rests on
    pub(crate) fn as_title(&self) -> String {
        let others = match self {
            Self::OneSeries { others, .. } => others,
            Self::OtherAverages {
                same_series: Some(series),
                ..
            } => &series.others,
            Self::OtherTests { .. }
            | Self::OtherAverages {
                same_series: None, ..
            } => return String::new(),
        };
        let others: Vec<String> = others.iter().map(|o| format!("its {o}")).collect();
        format!(", with {}", others.join(" and "))
    }

    /// For the report: what was read, what the editions contradict, and which `±` counts
    pub(crate) fn as_note(&self) -> String {
        let (differ, read) = match self {
            Self::OneSeries { differ, read, .. } => (differ, read),
            Self::OtherTests { why } => {
                return format!(
                    "another edition of this sheet tells about other tests, so it tells nothing about these bars: {why}"
                );
            }
            Self::OtherAverages {
                why, same_series, ..
            } => {
                let mut note = format!(
                    "editions of this sheet give other averages for a product of this name, so all of them count against a part, and none holds by one until somebody says which edition belongs to the spool: {why}"
                );
                if let Some(series) = same_series {
                    note += &format!(
                        ". Same-series editions read for the present one: {}",
                        series.read.join("; ")
                    );
                    if !series.differ.is_empty() {
                        let differ: Vec<String> =
                            series.differ.iter().map(ToString::to_string).collect();
                        note += &format!(
                            ". Same-series editions contradict each other, so these count as not said: {}",
                            differ.join("; ")
                        );
                    }
                }
                return note;
            }
        };
        let mut note = format!(
            "every average, standard and drawn bar is the same in other editions of this sheet, so what one of them says about the bars holds for all: {}",
            read.join("; ")
        );
        if !differ.is_empty() {
            let differ: Vec<String> = differ.iter().map(ToString::to_string).collect();
            note += &format!(
                ". The editions contradict each other, so these count as not said: {}",
                differ.join("; ")
            );
        }
        note
    }

    /// What editions contradict, which counts as not said
    pub(crate) fn differ(&self) -> &[EditionsDiffer] {
        match self {
            Self::OneSeries { differ, .. } => differ,
            Self::OtherAverages {
                same_series: Some(series),
                ..
            } => &series.differ,
            Self::OtherTests { .. }
            | Self::OtherAverages {
                same_series: None, ..
            } => &[],
        }
    }

    /// The larger `±` for this result, if another edition has one
    pub(crate) fn larger(&self, kind: Kind, direction: Direction) -> Option<&LargerSpread> {
        let larger = match self {
            Self::OneSeries { larger, .. } => larger,
            Self::OtherAverages {
                same_series: Some(series),
                ..
            } => &series.larger,
            Self::OtherTests { .. }
            | Self::OtherAverages {
                same_series: None, ..
            } => return None,
        };
        larger
            .iter()
            .find(|l| l.result.kind == kind && l.result.direction == direction)
    }
}

impl LargerSpread {
    /// As a stress. Nothing for a result that is none
    pub(crate) fn stress(&self) -> Option<Pressure> {
        self.result.unit.stress(self.result.plus_minus?)
    }
}

/// In one line for the index, with everything that an answer could depend on
impl fmt::Display for Edition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            id: _,
            age: _,
            address,
            kept_copy,
            revision: _,
            read_on: _,
            melt_index,
            standards: Standards { pull, bend },
            shapes,
            bars,
        } = self;
        write!(f, "{}, {address}", self.name())?;
        if let Some(KeptCopy {
            address,
            taken_on,
            digest,
        }) = kept_copy
        {
            write!(f, ", copy of {taken_on} at {address}, digest {digest}")?;
        }
        if let Some(MeltIndex { present, here }) = melt_index {
            write!(f, ", melt index {here} g/10 min and {present} now")?;
        }
        write!(f, ", pulls by {pull}, bends by {bend}, {shapes}")?;
        for bars in bars {
            let EditionBars {
                about,
                settings,
                other_settings,
                conditioning,
                treated,
                results,
                lacks,
                found: _,
                note: _,
            } = bars;
            let about = match about {
                About::CatalogBars(id) => id,
                About::Records => "the records",
            };
            let results: Vec<String> = results.iter().map(ToString::to_string).collect();
            write!(
                f,
                "; bars of {about}: {settings}, before the test: {conditioning}, treatment: {}, results: {}",
                treatment(treated),
                results.join(", ")
            )?;
            for (kind, direction) in lacks {
                write!(f, ", no {kind} {direction}")?;
            }
            for OtherSetting {
                what,
                present,
                here,
            } in other_settings
            {
                write!(f, ", {what}: {here} and {present} now")?;
            }
        }
        Ok(())
    }
}
