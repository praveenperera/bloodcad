//! Which filament a body prints with

use std::collections::BTreeMap;

use super::project::{LABEL_RULE, Plate, is_label};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::{Color, Filament, MOST_SLOTS};
use crate::text::cut;

/// The filament of a body in a file
///
/// The slot decides. Name and color tell people which filament to load there, and a file of another
/// producer may leave them out, which a [`Filament`] never does
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Material {
    pub(super) slot: u32,
    pub(super) name: Option<String>,
    pub(super) color: Option<Color>,
}

impl Material {
    /// `slot` is the number of the filament in OrcaSlicer, where the first one is 1
    pub(super) fn new(slot: u64, name: Option<String>, color: Option<Color>) -> Result<Self> {
        let known = u32::try_from(slot)
            .ok()
            .filter(|s| (1..=MOST_SLOTS).contains(s));
        let Some(slot) = known else {
            return Err(Fault::new(
                FaultCode::BadSlot,
                format!("slot {slot}"),
                format!("filament slots go from 1 to {MOST_SLOTS}"),
            ));
        };
        if let Some(name) = name.as_deref().filter(|name| !is_label(name)) {
            let subject = format!("material \"{}\"", cut(name));
            return Err(Fault::new(FaultCode::BadName, subject, LABEL_RULE));
        }
        Ok(Self { slot, name, color })
    }

    /// The number of the filament, from 1
    pub(crate) fn slot(&self) -> u32 {
        self.slot
    }

    /// What it is, if somebody said so
    pub(crate) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Its color, if somebody said so
    pub(crate) fn color(&self) -> Option<Color> {
        self.color
    }
}

impl From<&Filament> for Material {
    fn from(filament: &Filament) -> Self {
        Self {
            slot: filament.slot(),
            name: Some(filament.name().into()),
            color: Some(filament.color()),
        }
    }
}

/// Requires that a slot stands for one filament in all of the project, and lists the filaments by
/// slot
pub(super) fn filaments(plates: &[Plate]) -> Result<Vec<Material>> {
    let mut found: BTreeMap<u32, &Material> = BTreeMap::new();
    for part in plates.iter().flat_map(Plate::parts) {
        for body in part.bodies() {
            let faces = body.faces.iter().map(|f| &f.material);
            for m in faces.chain(&body.material) {
                if *found.entry(m.slot).or_insert(m) != m {
                    let reason = format!(
                        "slot {} has another name or color in an earlier part",
                        m.slot
                    );
                    return Err(Fault::new(FaultCode::BadSlot, part.subject(), reason));
                }
            }
        }
    }
    Ok(found.into_values().cloned().collect())
}
