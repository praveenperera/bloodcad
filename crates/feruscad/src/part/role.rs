//! Whether a part prints, or is bought or there already

use super::{Berth, Body, Make, Part, PartOptions, USUAL_BODY_GAP};
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::{Color, Filament};
use crate::place::Move;
use crate::solid::Solid;

/// A reference part looks like bare metal when nobody chose a color, unlike any part without a filament
const METAL: Color = Color::rgb(126, 142, 160);

/// Whether a part of a design prints
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum PartRole {
    /// It prints, so every check looks at it and it is in the files for the slicer
    #[default]
    Printed,
    /// It is bought or there already, such as a motor, a bearing or a rail
    ///
    /// Overlaps, fits and motions count it like any other part, and it is in the files of the finished
    /// object. No check asks whether it prints, and it is on no plate
    Reference,
}

impl PartRole {
    /// Its name in the files of an export
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Printed => "printed",
            Self::Reference => "reference",
        }
    }
}

/// The role of a part with all that parts of that role have, so that nothing about printing can be on one
/// that nobody prints
#[derive(Clone, Debug)]
pub(crate) enum Stock {
    /// In a place of its own, as it is several times the size of the other
    Printed(Box<Printing>),
    Reference(Hardware),
}

impl Stock {
    pub(super) fn printed(own: Printing) -> Self {
        Self::Printed(Box::new(own))
    }
}

/// A part that prints
#[derive(Clone, Debug)]
pub(crate) struct Printing {
    pub(crate) make: Make,
    /// What the bodies without a filament of their own print with
    pub(crate) filament: Option<Filament>,
    pub(crate) options: PartOptions,
}

/// A part that is bought or there already
#[derive(Clone, Debug)]
pub(crate) struct Hardware {
    /// None of them has a filament
    pub(super) bodies: Vec<Body>,
    /// From where it was modeled to its place in the finished object
    pub(super) place: Move,
    /// What all of it looks like, if somebody chose that
    pub(super) color: Option<Color>,
}

impl Hardware {
    pub(crate) fn color(&self) -> Color {
        self.color.unwrap_or(METAL)
    }
}

impl Digested for Hardware {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            bodies,
            place,
            color,
        } = self;
        d.text("reference");
        d.all(&[bodies, place, color]);
    }
}

impl PartOptions {
    /// The first option that somebody chose for the way to print or for the checks of that. The place in
    /// the finished object is none
    fn for_printing(&self) -> Option<&'static str> {
        // taken apart without `..`, so that a new option cannot be forgotten here
        let Self {
            print,
            bed,
            place: _,
            berth,
            pieces,
            body_gap,
            least_contact,
            most_overhang,
            most_reach,
            most_mid_air,
            least_width,
            supports,
            brim,
            relief,
        } = self;
        let chosen = [
            // the turn of a named face is that of the bed
            (bed.is_some(), "bed"),
            (*print != Move::NONE, "print"),
            (matches!(berth, Berth::On(_)), "plate"),
            (matches!(berth, Berth::At { .. }), "spot"),
            (*pieces != 1, "pieces"),
            (*body_gap != USUAL_BODY_GAP, "body_gap"),
            (
                *least_contact != Self::default().least_contact,
                "least_contact",
            ),
            (most_overhang.is_some(), "most_overhang"),
            (most_reach.is_some(), "most_reach"),
            (most_mid_air.is_some(), "most_mid_air"),
            (least_width.is_some(), "least_width"),
            (supports.is_some(), "supports"),
            (brim.is_some(), "brim"),
            (relief.is_some(), "relief"),
        ];
        chosen
            .into_iter()
            .find_map(|(is_chosen, name)| is_chosen.then_some(name))
    }
}

impl Part {
    /// A part that is bought or there already, such as a motor, a bearing, a screw or a rail
    ///
    /// Model it where it goes in the finished object, or move it there with
    /// [`with_place`](Self::with_place). Nobody asks whether it could print, and everything else counts it
    /// as a part: it may not overlap others, takes part in fits and motions, and is in the files and
    /// pictures of the finished object. It takes no option that is about printing
    ///
    /// ```
    /// use feruscad::{Color, Fit, Part, PartFit, Point3, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let rod = Solid::cylinder(mm(4.0), mm(80.0), Point3::ORIGIN)?;
    /// let shaft = Part::reference("shaft", &rod)?.with_color(Color::rgb(200, 205, 210))?;
    /// let ring = Solid::cylinder(mm(9.0), mm(20.0), Point3::ORIGIN)?
    ///     .cut(&Solid::cylinder(mm(4.2), mm(20.0), Point3::ORIGIN)?)?;
    /// let sleeve = Part::new("sleeve", &ring)?;
    /// PartFit::clearance(&sleeve, &shaft, Fit::Sliding)?;
    /// assert!(shaft.with_plate(1).is_err());
    /// # Ok(())
    /// # }
    /// ```
    pub fn reference(name: &str, solid: &Solid) -> Result<Self> {
        Self::new(name, solid)?.as_reference()
    }

    /// The same part as one that nobody prints, such as one from [`Part::of_bodies`]
    ///
    /// Refused when it is split, has a filament, or has any other option that is about printing. One that was
    /// set to what every part has anyway, such as a single piece, changed nothing and is lost with nothing
    pub fn as_reference(&self) -> Result<Self> {
        let own = match self.stock() {
            Stock::Printed(own) => own,
            Stock::Reference(_) => return Ok(self.clone()),
        };
        let Make::Bodies(bodies) = &own.make else {
            let reason =
                "a reference part is not printed, so it has no seams to print it in pieces";
            let fault = self.refused(FaultCode::BadOptions, reason);
            return Err(fault.hint("use the whole solid"));
        };
        if let Some(name) = own.options.for_printing() {
            return Err(self.not_for_reference(name));
        }
        if own.filament.is_some() || bodies.iter().any(|b| !b.filaments().is_empty()) {
            return Err(self.not_for_reference("filament"));
        }
        Ok(self.of(Stock::Reference(Hardware {
            bodies: bodies.clone(),
            place: own.options.place,
            color: None,
        })))
    }

    /// What a part that nobody prints looks like in pictures, the viewer and the files of the finished
    /// object. The last call counts
    ///
    /// A part that prints has the color of its [`Filament`](crate::Filament), so this is refused there
    pub fn with_color(&self, color: Color) -> Result<Self> {
        let Stock::Reference(own) = self.stock() else {
            let reason = "a part that prints has the color of its filament";
            let fault = self.refused(FaultCode::BadOptions, reason);
            return Err(fault.hint("give it a filament with that color"));
        };
        Ok(self.of(Stock::Reference(Hardware {
            color: Some(color),
            ..own.clone()
        })))
    }

    /// Whether it prints
    pub fn role(&self) -> PartRole {
        match self.stock() {
            Stock::Printed(_) => PartRole::Printed,
            Stock::Reference(_) => PartRole::Reference,
        }
    }

    /// Whether it is bought or there already, so that nobody prints it
    pub fn is_reference(&self) -> bool {
        self.role() == PartRole::Reference
    }

    /// The color of a part that nobody prints, or none for one that prints
    pub fn color(&self) -> Option<Color> {
        match self.stock() {
            Stock::Printed(_) => None,
            Stock::Reference(own) => Some(own.color()),
        }
    }

    /// How it prints, for an option that is about that. Refused on a part that nobody prints
    pub(crate) fn printed(&self, option: &str) -> Result<&Printing> {
        match self.stock() {
            Stock::Printed(own) => Ok(own),
            Stock::Reference(_) => Err(self.not_for_reference(option)),
        }
    }

    fn not_for_reference(&self, option: &str) -> Fault {
        let reason = format!("a reference part is not printed, so it takes no `{option}`");
        let fault = self.refused(FaultCode::BadOptions, reason);
        fault.hint(match option {
            "filament" => "leave it out, and give the part a color with `color`",
            _ => "leave it out. Only its place and its color can be chosen",
        })
    }
}
