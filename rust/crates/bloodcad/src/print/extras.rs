//! What a slicer has to print around a part, which goes into the files for it

use crate::fault::{Fault, FaultCode, Result};
use crate::part::{Brim, Supports};
use crate::text::short;

/// The widest brim, in mm. OrcaSlicer takes no wider one
pub(crate) const MOST_BRIM: f64 = 100.0;

/// The narrowest brim, in mm. A slicer prints nothing for one that is narrower than a line
const LEAST_BRIM: f64 = 0.5;

/// Supports and a brim
///
/// What is not said stays as the slicer has it, and no file mentions it
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extras {
    supports: Option<Supports>,
    brim: Option<Brim>,
}

/// Refuses a width that no slicer prints
pub(crate) fn check_brim(brim: Brim) -> Result<()> {
    match brim {
        Brim::Width(wide) if !(LEAST_BRIM..=MOST_BRIM).contains(&wide.in_mm()) => {
            let (least, most) = (short(LEAST_BRIM), short(MOST_BRIM));
            let reason = format!("a brim is {least} to {most} mm wide. `Off` is for none");
            Err(Fault::new(FaultCode::OutOfRange, "brim", reason))
        }
        Brim::Width(_) | Brim::Auto | Brim::Off => Ok(()),
    }
}

impl Extras {
    pub(crate) fn new(supports: Option<Supports>, brim: Option<Brim>) -> Result<Self> {
        brim.map_or(Ok(()), check_brim)?;
        Ok(Self { supports, brim })
    }

    pub(super) fn supports(self) -> Option<Supports> {
        self.supports
    }

    pub(super) fn brim(self) -> Option<Brim> {
        self.brim
    }

    /// The settings of an object by the names of OrcaSlicer, which reads them from any 3MF file
    pub(super) fn orca_settings(self) -> Vec<(&'static str, String)> {
        // both are said for supports, since the settings of the slicer may have the other one on
        let supports: &[(&str, &str)] = match self.supports {
            Some(Supports::Everywhere) => &[
                ("enable_support", "1"),
                ("support_on_build_plate_only", "0"),
            ],
            Some(Supports::FromBed) => &[
                ("enable_support", "1"),
                ("support_on_build_plate_only", "1"),
            ],
            Some(Supports::Off) => &[("enable_support", "0")],
            None => &[],
        };
        let mut out: Vec<(&str, String)> = supports
            .iter()
            .map(|&(name, value)| (name, value.into()))
            .collect();
        match self.brim {
            Some(Brim::Auto) => out.push(("brim_type", "auto_brim".into())),
            Some(Brim::Width(wide)) => out.extend([
                ("brim_type", "outer_only".into()),
                ("brim_width", short(wide.in_mm())),
            ]),
            Some(Brim::Off) => out.push(("brim_type", "no_brim".into())),
            None => {}
        }
        out
    }
}
