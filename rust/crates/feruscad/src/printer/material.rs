//! The kinds of plastic that a printer may need other gaps for

use std::fmt;

/// A family of filaments that come out alike
///
/// [`Filament::material`](crate::Filament::material) finds it in the name of a filament
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Material {
    /// Prints closest to its size
    Pla,
    /// Leaves strings and bulges a little
    Petg,
    /// Shrinks while it cools
    Abs,
    /// Shrinks like ABS
    Asa,
}

impl Material {
    /// All families
    pub const ALL: [Self; 4] = [Self::Pla, Self::Petg, Self::Abs, Self::Asa];

    /// The name in profiles
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pla => "pla",
            Self::Petg => "petg",
            Self::Abs => "abs",
            Self::Asa => "asa",
        }
    }

    /// The only family that a name has as a word of its own, such as in `White PETG` or `PLA-CF`
    pub(crate) fn in_name(name: &str) -> Option<Self> {
        let words = name.split(|c: char| !c.is_ascii_alphanumeric());
        let mut found = words.filter_map(|word| {
            let is_it = |m: &Self| word.eq_ignore_ascii_case(m.as_str());
            Self::ALL.into_iter().find(is_it)
        });
        let first = found.next()?;
        // a blend is neither of them
        found.all(|other| other == first).then_some(first)
    }
}

impl fmt::Display for Material {
    /// As on a spool, such as `PETG`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Pla => "PLA",
            Self::Petg => "PETG",
            Self::Abs => "ABS",
            Self::Asa => "ASA",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Material;

    #[test]
    fn a_family_is_a_word_of_the_name_and_only_one_of_them() {
        for (name, wanted) in [
            ("White PETG", Some(Material::Petg)),
            ("pla", Some(Material::Pla)),
            ("PLA+ matte", Some(Material::Pla)),
            ("ABS-GF black", Some(Material::Abs)),
            ("Asa, grey", Some(Material::Asa)),
            ("PETG over PETG", Some(Material::Petg)),
            ("PLA/PETG blend", None),
            ("Plaster", None),
            ("PCTG", None),
            ("Red", None),
        ] {
            assert_eq!(Material::in_name(name), wanted, "{name}");
        }
    }
}
