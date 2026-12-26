//! Metric screw sizes with coarse threads

use std::fmt;

use feruscad_units::Length;

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};

/// A metric screw size with the coarse thread of ISO 262
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MetricSize {
    /// 2 mm with a pitch of 0.4 mm
    M2,
    /// 2.5 mm with a pitch of 0.45 mm
    M2_5,
    /// 3 mm with a pitch of 0.5 mm
    M3,
    /// 4 mm with a pitch of 0.7 mm
    M4,
    /// 5 mm with a pitch of 0.8 mm
    M5,
    /// 6 mm with a pitch of 1 mm
    M6,
    /// 8 mm with a pitch of 1.25 mm
    M8,
    /// 10 mm with a pitch of 1.5 mm
    M10,
}

/// How much wider than the screw a clearance hole is, after ISO 273
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HoleFit {
    /// Parts that have to line up
    Fine,
    /// The usual one
    #[default]
    Medium,
    /// Holes that may be off, or that print too small
    Coarse,
}

impl MetricSize {
    /// All sizes, the smallest first
    pub const ALL: [Self; 8] = [
        Self::M2,
        Self::M2_5,
        Self::M3,
        Self::M4,
        Self::M5,
        Self::M6,
        Self::M8,
        Self::M10,
    ];

    /// The size with this nominal diameter, such as 3 mm for M3
    pub fn of(diameter: Length) -> Result<Self> {
        let known = Self::ALL.into_iter().find(|own| own.diameter() == diameter);
        known.ok_or_else(|| {
            let reason = format!("there is no standard hardware for a screw of {diameter}");
            Fault::new(FaultCode::OutOfRange, "metric size", reason)
                .hint("use a screw of 2, 2.5, 3, 4, 5, 6, 8 or 10 mm")
        })
    }

    /// The name, such as `M3`
    pub fn as_str(self) -> &'static str {
        match self {
            Self::M2 => "M2",
            Self::M2_5 => "M2.5",
            Self::M3 => "M3",
            Self::M4 => "M4",
            Self::M5 => "M5",
            Self::M6 => "M6",
            Self::M8 => "M8",
            Self::M10 => "M10",
        }
    }

    /// The nominal diameter, across the crests of the thread
    pub fn diameter(self) -> Length {
        Length::mm(match self {
            Self::M2 => 2.0,
            Self::M2_5 => 2.5,
            Self::M3 => 3.0,
            Self::M4 => 4.0,
            Self::M5 => 5.0,
            Self::M6 => 6.0,
            Self::M8 => 8.0,
            Self::M10 => 10.0,
        })
    }

    /// The pitch of the coarse thread after ISO 262
    pub fn pitch(self) -> Length {
        Length::mm(match self {
            Self::M2 => 0.4,
            Self::M2_5 => 0.45,
            Self::M3 => 0.5,
            Self::M4 => 0.7,
            Self::M5 => 0.8,
            Self::M6 => 1.0,
            Self::M8 => 1.25,
            Self::M10 => 1.5,
        })
    }

    /// The diameter of a clearance hole after ISO 273
    pub fn clearance_hole(self, fit: HoleFit) -> Length {
        let [fine, medium, coarse] = match self {
            Self::M2 => [2.2, 2.4, 2.6],
            Self::M2_5 => [2.7, 2.9, 3.1],
            Self::M3 => [3.2, 3.4, 3.6],
            Self::M4 => [4.3, 4.5, 4.8],
            Self::M5 => [5.3, 5.5, 5.8],
            Self::M6 => [6.4, 6.6, 7.0],
            Self::M8 => [8.4, 9.0, 10.0],
            Self::M10 => [10.5, 11.0, 12.0],
        };
        Length::mm(match fit {
            HoleFit::Fine => fine,
            HoleFit::Medium => medium,
            HoleFit::Coarse => coarse,
        })
    }

    /// The diameter of the hole that a screw cuts or finds its thread in: the nominal one less a pitch
    pub fn thread_hole(self) -> Length {
        self.diameter() - self.pitch()
    }
}

impl fmt::Display for MetricSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Digested for MetricSize {
    fn digest_into(&self, d: &mut Digester) {
        d.text(self.as_str());
    }
}

/// Refuses a length that is not above zero, or is out of reach
pub(super) fn checked(what: &str, length: Length) -> Result<Length> {
    let most = Length::mm(feruscad_kernel::REACH);
    if length > Length::ZERO && length <= most {
        return Ok(length);
    }
    let reason = "it has to be above 0 mm and in reach";
    Err(Fault::new(FaultCode::OutOfRange, what, reason).measured(length, Length::ZERO))
}

/// Refuses a gap or a depth that is below zero, no number, or out of reach
pub(super) fn not_below_zero(what: &str, length: Length) -> Result<Length> {
    let most = Length::mm(feruscad_kernel::REACH);
    if length >= Length::ZERO && length <= most {
        return Ok(length);
    }
    let reason = "it has to be 0 mm or more and in reach";
    let nearest = if length > most { most } else { Length::ZERO };
    Err(Fault::new(FaultCode::OutOfRange, what, reason).measured(length, nearest))
}
