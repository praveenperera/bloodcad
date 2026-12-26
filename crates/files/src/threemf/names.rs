//! Names and filaments that slicers of the Orca and Bambu family keep in a file of their own

use std::collections::HashMap;
use std::num::NonZeroU8;

use crate::error::{ImportError, ImportErrorKind};
use crate::xml::{Element, Step, Walk};

use super::model::MOST_PLACED;
use super::name_in;

/// Most filaments that these slicers tell apart
const MOST_SLOTS: usize = 32;

/// What the slicer says about objects and meshes
#[derive(Default)]
pub(super) struct Names {
    /// By the number of the object
    pub(super) objects: HashMap<usize, Label>,
    /// By the object and the mesh in it, since two objects may use one mesh in different filaments
    pub(super) parts: HashMap<(usize, usize), Role>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Label {
    pub(super) name: String,
    pub(super) slot: Option<NonZeroU8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Role {
    pub(super) label: Label,
    /// It is no modifier or the like
    pub(super) is_solid: bool,
}

impl Names {
    pub(super) fn read(text: &str) -> Result<Self, ImportError> {
        let mut names = Self::default();
        let mut walk = Walk::new(text);
        let mut object = None;
        let mut part = None;
        loop {
            let e = match walk.next()? {
                Step::Open(e) => e,
                Step::Close { .. } => continue,
                Step::End => return Ok(names),
            };
            // a build with more objects or meshes is refused, so nobody needs the names of more
            if names.objects.len().max(names.parts.len()) > MOST_PLACED {
                return Err(e.fault(ImportErrorKind::TooMany { most: MOST_PLACED }));
            }
            if walk.is_inside(&["config", "object"]) {
                object = e.count("id")?;
                names.objects.extend(object.map(|o| (o, Label::default())));
            } else if walk.is_inside(&["config", "object", "part"]) {
                part = object.zip(e.count("id")?);
                let is_solid = e.text("subtype")?.is_none_or(|kind| kind == "normal_part");
                let label = Label::default();
                names
                    .parts
                    .extend(part.map(|p| (p, Role { label, is_solid })));
            } else if walk.is_inside(&["config", "object", "metadata"]) {
                if let Some(label) = object.and_then(|o| names.objects.get_mut(&o)) {
                    label.add(&e)?;
                }
            } else if walk.is_inside(&["config", "object", "part", "metadata"])
                && let Some(role) = part.and_then(|p| names.parts.get_mut(&p))
            {
                role.label.add(&e)?;
            }
        }
    }
}

impl Label {
    /// Takes in a line of the file, which may give the name or the filament
    fn add(&mut self, e: &Element<'_>) -> Result<(), ImportError> {
        match e.text("key")?.as_deref() {
            Some("name") => self.name = name_in(e, "value")?,
            Some("extruder") => {
                let n = e.count("value")?.unwrap_or(0);
                if n > MOST_SLOTS {
                    return Err(e.fault(ImportErrorKind::BadNumber));
                }
                // zero stands for the filament of the whole object
                self.slot = NonZeroU8::new(n as u8);
            }
            _ => {}
        }
        Ok(())
    }
}
