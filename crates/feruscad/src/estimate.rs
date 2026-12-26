//! What shapes would weigh if they were full of plastic, to judge how large a design is

use std::collections::BTreeMap;
use std::fmt;

use feruscad_units::{Density, Mass, Volume};

use crate::design::Design;
use crate::filament::Filament;
use crate::part::{Body, Part};
use crate::text::{cut, trimmed};

/// A plastic with its usual density without anything mixed into it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plastic {
    /// Its short name, such as `PETG`
    pub name: &'static str,
    /// What spools of it usually name. Fibers, wood or metal in it change that
    pub density: Density,
}

/// A word in the name of a filament, the plastic it stands for, and its g/cm³
const PLASTICS: &[(&str, &str, f64)] = &[
    ("PLA", "PLA", 1.24),
    ("PETG", "PETG", 1.27),
    ("PCTG", "PCTG", 1.23),
    ("ABS", "ABS", 1.04),
    ("ASA", "ASA", 1.07),
    ("HIPS", "HIPS", 1.04),
    ("TPU", "TPU", 1.21),
    ("PC", "PC", 1.20),
    ("PA", "PA", 1.14),
    ("NYLON", "PA", 1.14),
    ("PP", "PP", 0.90),
    ("PVA", "PVA", 1.23),
];

impl Plastic {
    /// What stands in where no filament names a plastic
    pub fn pla() -> Self {
        Self::of(&PLASTICS[0])
    }

    /// The plastic that the name of a filament speaks of, such as PETG for `White PETG`, PA for
    /// `PA12-CF` or TPU for `TPU95A`. The first word counts that names one
    ///
    /// ```
    /// use feruscad::Plastic;
    ///
    /// assert_eq!(Plastic::named_in("White PETG").unwrap().name, "PETG");
    /// assert!(Plastic::named_in("Signal red").is_none());
    /// ```
    pub fn named_in(filament: &str) -> Option<Self> {
        let words = filament.split(|c: char| !c.is_ascii_alphanumeric());
        words.map(str::to_ascii_uppercase).find_map(|word| {
            let is_it = |own: &&(&str, &str, f64)| {
                // a number behind it is a kind or a hardness of the same plastic
                let rest = word.strip_prefix(own.0);
                rest.is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_digit()))
            };
            PLASTICS.iter().find(is_it).map(Self::of)
        })
    }

    fn of(own: &(&str, &'static str, f64)) -> Self {
        Self {
            name: own.1,
            density: Density::grams_per_cm3(own.2),
        }
    }
}

/// The name with the density, as in `PLA 1.24g/cm3`
impl fmt::Display for Plastic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:.2}", self.name, self.density)
    }
}

/// The volume of shapes, and roughly what they would weigh if all of it was plastic
///
/// This is no mass of a print. A slicer fills only a part of the inside and may add supports, a brim
/// and what a change of color wastes, so only a sliced file tells that. This number is there to see
/// at once how large a design is and how much it grew. A limit for the mass of a part is
/// [`Requirement::mass_at_most`](crate::Requirement::mass_at_most), with a density that somebody chose
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SolidEstimate {
    /// What all bodies have together
    pub volume: Volume,
    /// What that weighs at 100% plastic
    pub rough_solid_mass: Mass,
    /// The plastics that this counts with, each once and by name
    pub plastics: Vec<Plastic>,
    /// The filaments whose names speak of no plastic, each once and by name. PLA stands in for them,
    /// and for bodies without a filament
    pub unknown: Vec<String>,
    /// Whether a body has no filament or one of [`unknown`](Self::unknown), so that PLA stands in
    pub is_assumed: bool,
}

impl SolidEstimate {
    /// Estimate the volume and mass of bodies with their resolved filaments
    ///
    /// Use [`Part::bodies`] to include the filament inherited from the part
    pub fn from_bodies<'a>(bodies: impl IntoIterator<Item = &'a Body>) -> Self {
        Self::of(
            bodies
                .into_iter()
                .map(|b| (b.filament().map(Filament::name), b.solid().volume())),
        )
    }

    /// Adds up bodies, each with the name of its filament and its volume
    pub(crate) fn of<'a>(bodies: impl IntoIterator<Item = (Option<&'a str>, Volume)>) -> Self {
        let mut plastics = BTreeMap::new();
        let mut unknown = Vec::new();
        let mut is_assumed = false;
        let (mut volume, mut mass) = (Volume::ZERO, Mass::ZERO);
        for (filament, own) in bodies {
            let plastic = filament.and_then(Plastic::named_in).unwrap_or_else(|| {
                is_assumed = true;
                unknown.extend(filament.map(str::to_owned));
                Plastic::pla()
            });
            plastics.insert(plastic.name, plastic);
            volume += own;
            mass += own * plastic.density;
        }
        unknown.sort_unstable();
        unknown.dedup();
        Self {
            volume,
            rough_solid_mass: mass,
            plastics: plastics.into_values().collect(),
            unknown,
            is_assumed,
        }
    }

    /// The grams with few digits, as in `19.7g`. Whoever shows them says `rough solid mass` beside it
    pub fn mass_text(&self) -> String {
        format!("{}g", rough(self.rough_solid_mass.in_grams()))
    }

    /// What it counts with, as in `100% solid, PETG 1.27g/cm3`, for a reader who wonders
    pub fn basis(&self) -> String {
        let plastics: Vec<String> = self.plastics.iter().map(ToString::to_string).collect();
        let assumed = match (&self.unknown[..], self.is_assumed) {
            ([], false) => String::new(),
            // nothing else is in the list then
            ([], true) if plastics.len() == 1 => " assumed".into(),
            ([], true) => ", PLA assumed where nobody chose a filament".into(),
            ([one], _) => format!(", PLA assumed for \"{}\"", cut(one)),
            (more, _) => format!(
                ", PLA assumed for {} filaments that name no plastic",
                more.len()
            ),
        };
        format!("100% solid, {}{assumed}", plastics.join(" and "))
    }
}

/// Both numbers, as in `solid volume 15.9cm3, rough solid mass 19.7g`
impl fmt::Display for SolidEstimate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let volume = rough(self.volume.in_cm3());
        let mass = self.mass_text();
        write!(f, "solid volume {volume}cm3, rough solid mass {mass}")
    }
}

/// A number with no more digits than an estimate deserves, and still not zero for a small pin
pub(crate) fn rough(x: f64) -> String {
    let decimals = match x.abs() {
        size if size >= 100.0 => 0,
        size if size >= 1.0 => 1,
        size if size >= 0.01 => 2,
        _ => 4,
    };
    trimmed(x, decimals)
}

impl Body {
    /// Its volume, and roughly what it would weigh full of plastic. Paint on its faces does not count
    pub fn solid_estimate(&self) -> SolidEstimate {
        SolidEstimate::from_bodies([self])
    }
}

impl Part {
    /// The volume of its bodies, and roughly what they would weigh full of plastic
    pub fn solid_estimate(&self) -> SolidEstimate {
        SolidEstimate::from_bodies(&self.bodies())
    }
}

impl Design {
    /// The volume of all of its parts as they are modeled, and roughly what they would weigh full of
    /// plastic
    pub fn solid_estimate(&self) -> SolidEstimate {
        let bodies: Vec<Body> = self.parts().iter().flat_map(Part::bodies).collect();
        SolidEstimate::from_bodies(&bodies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_filament_tells_its_plastic_only_by_whole_words() {
        for (filament, wanted) in [
            ("White PETG", Some("PETG")),
            ("pla+ silk", Some("PLA")),
            ("PLA-CF", Some("PLA")),
            ("TPU95A", Some("TPU")),
            ("PA12", Some("PA")),
            ("Nylon", Some("PA")),
            ("PC-ABS", Some("PC")),
            // these have the letters of a plastic, and are none
            ("Plain gray", None),
            ("Pacific blue", None),
            ("Absolute black", None),
            ("ink", None),
            ("", None),
        ] {
            let found = Plastic::named_in(filament).map(|own| own.name);
            assert_eq!(found, wanted, "{filament}");
        }
    }

    #[test]
    fn each_body_counts_with_its_own_plastic() {
        let cube = Volume::cm3(1.0);
        let all = SolidEstimate::of([
            (Some("White PETG"), cube),
            (Some("Black PETG"), cube),
            (Some("ABS"), cube * 2.0),
        ]);
        assert!((all.rough_solid_mass.in_grams() - 4.62).abs() < 1e-9);
        assert!(!all.is_assumed);
        assert_eq!(all.basis(), "100% solid, ABS 1.04g/cm3 and PETG 1.27g/cm3");

        let assumed = SolidEstimate::of([(None, cube), (Some("Signal red"), cube)]);
        assert!((assumed.rough_solid_mass.in_grams() - 2.48).abs() < 1e-9);
        assert!(assumed.is_assumed);
        assert_eq!(assumed.unknown, ["Signal red"]);
        assert_eq!(
            assumed.to_string(),
            "solid volume 2cm3, rough solid mass 2.5g"
        );
        assert!(assumed.basis().contains("\"Signal red\""));
    }

    #[test]
    fn a_rough_number_has_few_digits_and_is_not_zero_for_a_small_part() {
        for (x, text) in [
            (0.0, "0"),
            (0.0042, "0.0042"),
            (0.567, "0.57"),
            (19.725, "19.7"),
            (412.7, "413"),
            (1200.0, "1200"),
        ] {
            assert_eq!(rough(x), text);
        }
    }
}
