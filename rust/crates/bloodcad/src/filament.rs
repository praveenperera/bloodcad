//! What a part prints with

use std::fmt;

use crate::fault::{Fault, FaultCode, Result};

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

impl fmt::Display for Color {
    /// As in a web page, such as `#1E50B4`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.red, self.green, self.blue)
    }
}

/// The most filament slots that slicers tell apart
const MOST_SLOTS: u32 = 32;

/// The longest name of a filament
const MOST_LETTERS: usize = 100;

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
            let reason = "the name of a filament has 1 to 100 letters in one line";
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

    /// Its color
    pub fn color(&self) -> Color {
        self.color
    }
}
