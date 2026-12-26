//! Values as a data sheet prints them, in the words of the Open Filament Database
//!
//! Field names and terms are those of its `mechanical_schema.json`. A field that the database leaves out is `None` here,
//! which always means that the source does not say it

use std::fmt;

use feruscad_strength::Temperature;
use feruscad_units::Pressure;
use serde::{Deserialize, Serialize};

use crate::supplement::date;

/// What was measured
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Stiffness in a pull
    TensileModulus,
    /// Strength in a pull
    TensileStrength,
    /// Where a pull starts to leave a lasting change
    YieldStrength,
    /// How much longer a bar was when it broke
    ElongationAtBreak,
    /// Stiffness in a bend
    FlexuralModulus,
    /// The largest stress in a bend
    FlexuralStrength,
    /// Impact without a notch
    ImpactStrength,
    /// Impact with a notch
    ImpactStrengthNotched,
    /// Heat at which a bar gives way under 0.45 MPa
    #[serde(rename = "heat_deflection_045")]
    HeatDeflection045,
    /// Heat at which a bar gives way under 1.8 MPa
    #[serde(rename = "heat_deflection_18")]
    HeatDeflection18,
    /// Heat at which a needle sinks in
    VicatSoftening,
}

impl Kind {
    /// Every kind, in the order of the reports
    pub const ALL: [Self; 11] = [
        Self::TensileStrength,
        Self::TensileModulus,
        Self::YieldStrength,
        Self::ElongationAtBreak,
        Self::FlexuralStrength,
        Self::FlexuralModulus,
        Self::ImpactStrength,
        Self::ImpactStrengthNotched,
        Self::HeatDeflection045,
        Self::HeatDeflection18,
        Self::VicatSoftening,
    ];

    /// In words
    pub fn name(self) -> &'static str {
        match self {
            Self::TensileModulus => "stiffness in a pull",
            Self::TensileStrength => "strength in a pull",
            Self::YieldStrength => "yield strength",
            Self::ElongationAtBreak => "elongation at break",
            Self::FlexuralModulus => "stiffness in a bend",
            Self::FlexuralStrength => "strength in a bend",
            Self::ImpactStrength => "impact strength",
            Self::ImpactStrengthNotched => "impact strength with a notch",
            Self::HeatDeflection045 => "heat deflection at 0.45 MPa",
            Self::HeatDeflection18 => "heat deflection at 1.8 MPa",
            Self::VicatSoftening => "Vicat softening",
        }
    }

    /// Whether a sheet can give this in that unit
    pub fn takes(self, unit: Unit) -> bool {
        match self {
            Self::TensileModulus
            | Self::TensileStrength
            | Self::YieldStrength
            | Self::FlexuralModulus
            | Self::FlexuralStrength => {
                matches!(unit, Unit::Mpa | Unit::Gpa | Unit::Psi | Unit::Ksi)
            }
            Self::ElongationAtBreak => unit == Unit::Percent,
            Self::ImpactStrength | Self::ImpactStrengthNotched => {
                matches!(
                    unit,
                    Unit::KilojoulesPerM2 | Unit::JoulesPerM | Unit::FootPoundsPerInch
                )
            }
            Self::HeatDeflection045 | Self::HeatDeflection18 | Self::VicatSoftening => {
                matches!(unit, Unit::Celsius | Unit::Fahrenheit)
            }
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// How the bar lay on the bed, as the database says it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Direction {
    /// Flat, so that the pull runs along the layers
    #[serde(rename = "XY")]
    Flat,
    /// On its edge. The pull runs along the layers here too
    #[serde(rename = "XZ")]
    OnEdge,
    /// Upright, so that the pull tears layer from layer
    #[serde(rename = "Z")]
    Upright,
    /// The source does not say, or the bar was molded. This is evidence for no direction
    #[serde(rename = "unknown")]
    NotSaid,
}

impl Direction {
    /// Every direction, in the order of the reports
    pub const ALL: [Self; 4] = [Self::Flat, Self::OnEdge, Self::Upright, Self::NotSaid];

    /// In words
    pub fn name(self) -> &'static str {
        match self {
            Self::Flat => "along the layers",
            Self::OnEdge => "along the layers, on edge",
            Self::Upright => "across the layers",
            Self::NotSaid => "direction not said",
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The unit that a sheet uses
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Unit {
    /// Megapascals
    #[serde(rename = "MPa")]
    Mpa,
    /// Gigapascals
    #[serde(rename = "GPa")]
    Gpa,
    /// Pounds per square inch
    #[serde(rename = "psi")]
    Psi,
    /// Thousands of pounds per square inch
    #[serde(rename = "ksi")]
    Ksi,
    /// Percent
    #[serde(rename = "%")]
    Percent,
    /// Impact per area
    #[serde(rename = "kJ/m2")]
    KilojoulesPerM2,
    /// Impact per width
    #[serde(rename = "J/m")]
    JoulesPerM,
    /// Impact per width
    #[serde(rename = "ft-lb/in")]
    FootPoundsPerInch,
    /// Degrees Celsius
    #[serde(rename = "°C")]
    Celsius,
    /// Degrees Fahrenheit
    #[serde(rename = "°F")]
    Fahrenheit,
}

impl Unit {
    /// As it stands behind a number
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Mpa => "MPa",
            Self::Gpa => "GPa",
            Self::Psi => "psi",
            Self::Ksi => "ksi",
            Self::Percent => "%",
            Self::KilojoulesPerM2 => "kJ/m2",
            Self::JoulesPerM => "J/m",
            Self::FootPoundsPerInch => "ft-lb/in",
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }

    /// So many of it as a stress. Nothing for a unit of something else
    pub fn stress(self, count: f64) -> Option<Pressure> {
        match self {
            Self::Mpa => Some(Pressure::mpa(count)),
            Self::Gpa => Some(Pressure::gpa(count)),
            Self::Psi => Some(Pressure::psi(count)),
            Self::Ksi => Some(Pressure::ksi(count)),
            _ => None,
        }
    }

    /// So many of it in degrees Celsius. Nothing for a unit of something else
    pub fn celsius(self, count: f64) -> Option<f64> {
        match self {
            Self::Celsius => Some(count),
            Self::Fahrenheit => Some((count - 32.0) * 5.0 / 9.0),
            _ => None,
        }
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

/// How the bars were made
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Process {
    /// Printed
    Printed,
    /// Molded, so without lines and layers
    Moulded,
    /// The source does not say
    Unknown,
}

/// How much water the plastic held
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// Dried
    Dry,
    /// Left in air of a set moisture
    Conditioned,
}

/// Whose document it is
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    /// The maker's own
    Primary,
    /// A copy at a shop or in the press
    Secondary,
}

/// The bars, as far as the source describes them
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Specimen {
    /// How they were made
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<Process>,
    /// The printer
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printer: Option<String>,
    /// In mm
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nozzle_diameter: Option<f64>,
    /// In mm
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_height: Option<f64>,
    /// From 0 to 100
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infill_percent: Option<f64>,
    /// Number of walls
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perimeters: Option<u32>,
    /// As written, such as `±45°`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raster_angle: Option<String>,
    /// Of the nozzle, in °C
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print_temperature: Option<f64>,
    /// In °C
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bed_temperature: Option<f64>,
    /// In °C
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chamber_temperature: Option<f64>,
    /// In mm/s
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print_speed: Option<f64>,
    /// Drying, annealing or moisture before the test, as written
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditioning: Option<String>,
}

impl Specimen {
    /// What is wrong with it, if anything
    fn fault(&self) -> Option<String> {
        let above_zero = [
            ("nozzle_diameter", self.nozzle_diameter),
            ("layer_height", self.layer_height),
            ("print_speed", self.print_speed),
        ];
        let heats = [
            ("print_temperature", self.print_temperature),
            ("bed_temperature", self.bed_temperature),
            ("chamber_temperature", self.chamber_temperature),
        ];
        let is_size = |number: f64| number.is_finite() && number > 0.0;
        let is_heat = |number: f64| Temperature::celsius(number).is_some();
        let is_part = |number: f64| (0.0..=100.0).contains(&number);
        let find = |all: &[(&'static str, Option<f64>)], is_right: &dyn Fn(f64) -> bool| {
            let mut said = all.iter().filter_map(|(name, n)| Some((*name, (*n)?)));
            said.find(|(_, number)| !is_right(*number))
        };
        let wrong = find(&above_zero, &is_size)
            .or_else(|| find(&heats, &is_heat))
            .or_else(|| find(&[("infill_percent", self.infill_percent)], &is_part));
        wrong.map(|(name, number)| format!("{name}: {number} cannot be"))
    }

    /// Whether it says more than that the bars were printed or molded
    pub(crate) fn has_settings(&self) -> bool {
        let silent = Self {
            process: self.process,
            ..Self::default()
        };
        *self != silent
    }
}

/// One value of a data sheet, as published
///
/// It is of the product line. No value of the database is a test of one color
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Published {
    /// What was measured
    pub property: Kind,
    /// How the bar lay
    pub direction: Direction,
    /// The number, in `unit`
    pub value: f64,
    /// What stands behind `±`. What it means is not told
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plus_minus: Option<f64>,
    /// The unit of the sheet
    pub unit: Unit,
    /// The rules of the test
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard: Option<String>,
    /// How much water it held
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
    /// The bars
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specimen: Option<Specimen>,
    /// Whose document it is
    pub source_type: SourceType,
    /// Where it can be read
    pub source_url: String,
    /// The line of the document
    pub source_quote: String,
    /// The day on which it was read, as `2026-12-18`
    pub retrieved: String,
    /// What the database adds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl Published {
    /// How the bars were made. A source without a word on it is [`Process::Unknown`]
    pub fn process(&self) -> Process {
        self.specimen
            .as_ref()
            .and_then(|s| s.process)
            .unwrap_or(Process::Unknown)
    }

    /// As it stands in the sheet, such as `49.8 ± 0.4 MPa`
    pub fn as_printed(&self) -> String {
        let (value, unit) = (self.value, self.unit);
        match self.plus_minus {
            Some(spread) => format!("{value} ± {spread} {unit}"),
            None => format!("{value} {unit}"),
        }
    }

    /// What is wrong with it, if anything
    pub(crate) fn fault(&self) -> Option<String> {
        let Self {
            property,
            unit,
            value,
            ..
        } = self;
        if !property.takes(*unit) {
            return Some(format!("{property} cannot be in {unit}"));
        }
        // the JSON format has no word for them, and a value made in a program may still hold one
        if !value.is_finite() || self.plus_minus.is_some_and(|s| !s.is_finite() || s < 0.0) {
            return Some(format!("{property} is no number that can be used"));
        }
        let is_heat = matches!(unit, Unit::Celsius | Unit::Fahrenheit);
        if !is_heat && *value <= 0.0 {
            return Some(format!("{property} of {value} is not above zero"));
        }
        if self.source_url.trim().is_empty() || self.source_quote.trim().is_empty() {
            return Some(format!("{property} has no source"));
        }
        if let Some(what) = self.specimen.as_ref().and_then(Specimen::fault) {
            return Some(format!("{property}, specimen, {what}"));
        }
        date(&self.retrieved)
            .is_none()
            .then(|| format!("\"{}\" is no day", self.retrieved))
    }
}
