//! What a part prints with

use std::fmt;
use std::str::FromStr;

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::printer::Material;
use crate::text::cut;

/// A color with parts from 0 to 255
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
    /// How much red
    pub red: u8,
    /// How much green
    pub green: u8,
    /// How much blue
    pub blue: u8,
}

impl Color {
    /// From its three parts
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

impl FromStr for Color {
    type Err = Fault;

    /// Reads a color as in a web page, such as `#1E50B4`
    fn from_str(text: &str) -> Result<Self> {
        let digits = text
            .strip_prefix('#')
            .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()));
        let number = digits.and_then(|d| u32::from_str_radix(d, 16).ok());
        // the short form is for people, and readers of the files do not expect it
        let Some(number) = number else {
            let subject = format!("color \"{}\"", cut(text));
            let reason = "a color looks like #1E90FF";
            return Err(Fault::new(FaultCode::BadOptions, subject, reason));
        };
        let [_, red, green, blue] = number.to_be_bytes();
        Ok(Self { red, green, blue })
    }
}

impl fmt::Display for Color {
    /// As in a web page, such as `#1E50B4`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.red, self.green, self.blue)
    }
}

impl Digested for Color {
    fn digest_into(&self, d: &mut Digester) {
        let Self { red, green, blue } = *self;
        d.bytes(&[red, green, blue]);
    }
}

/// The most filament slots that slicers tell apart
pub(crate) const MOST_SLOTS: u32 = 32;

/// The longest name of a filament in bytes, which is what `parts.json` takes
const MOST_LETTERS: usize = 64;

/// A filament in a slot of the printer. Name and color tell people what to load there
///
/// A slot stands for one filament in all of a design
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Filament {
    slot: u32,
    name: String,
    color: Color,
}

impl Filament {
    /// `slot` counts from 1 to 32
    pub fn new(slot: u32, name: &str, color: Color) -> Result<Self> {
        if !(1..=MOST_SLOTS).contains(&slot) {
            return Err(Fault::new(
                FaultCode::BadSlot,
                format!("slot {slot}"),
                format!("slots go from 1 to {MOST_SLOTS}"),
            ));
        }
        let name = name.trim();
        if name.is_empty() || name.len() > MOST_LETTERS || name.chars().any(char::is_control) {
            let reason = "the name of a filament has 1 to 64 bytes in one line";
            return Err(Fault::new(
                FaultCode::BadName,
                format!("slot {slot}"),
                reason,
            ));
        }
        Ok(Self {
            slot,
            name: name.into(),
            color,
        })
    }

    /// The number of the slot, from 1
    pub fn slot(&self) -> u32 {
        self.slot
    }

    /// What it is, such as `White PETG`
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The family that its name says it is of, such as PETG for `White PETG`. None for a name
    /// without a family that profiles know, or with several of them
    ///
    /// A printer may need other gaps for it, as [`Printer::gap_in`](crate::Printer::gap_in) tells
    pub fn material(&self) -> Option<Material> {
        Material::in_name(&self.name)
    }

    /// Its color
    pub fn color(&self) -> Color {
        self.color
    }

    /// Its name and color in a sentence
    pub(crate) fn told(&self) -> String {
        format!("\"{}\" in {}", self.name, self.color)
    }
}

impl Digested for Filament {
    fn digest_into(&self, d: &mut Digester) {
        let Self { slot, name, color } = self;
        d.all(&[&(*slot as usize), name, color]);
    }
}
