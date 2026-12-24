//! Which filament a part prints in, and what is known about it

use std::fmt;

use bloodcad_units::Pressure;

use crate::evidence::{Known, Measurement, Property, Values, Water};
use crate::warning::Warning;

/// A filament that somebody sells
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Product {
    /// Who makes it
    pub maker: String,
    /// The product line, such as `PolyLite PLA Pro`
    pub line: String,
    /// A grade within the line
    pub grade: Known<String>,
    /// The color or variant
    pub variant: Known<String>,
    /// The number that it is ordered by
    pub sku: Known<String>,
    /// The revision of the recipe
    pub revision: Known<String>,
}

impl fmt::Display for Product {
    /// Maker, line and all that is known, with what is not known named as such
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            maker,
            line,
            grade,
            variant,
            sku,
            revision,
        } = self;
        write!(f, "{maker} {line}")?;
        for (what, known) in [
            ("grade", grade),
            ("variant", variant),
            ("SKU", sku),
            ("revision", revision),
        ] {
            write!(f, ", {what} {known}")?;
        }
        Ok(())
    }
}

/// Who stands behind a profile
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProfileKind {
    /// A product, with numbers from its maker or from published tests
    Published(Product),
    /// A product with numbers of the user, who answers for them
    Users(Product),
    /// A mixture of several makers, under a name that starts with `generic`. Nobody sells it, so
    /// an answer about it says nothing sure about any spool
    Generic(String),
}

/// A filament with its measurements
///
/// It holds what is known. Whether that is enough for a question is decided by
/// [`Profile::strength`](crate::Profile::strength) and its like
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    id: String,
    kind: ProfileKind,
    measurements: Vec<Measurement>,
    takes_water: Option<String>,
    warnings: Vec<Warning>,
}

/// Why something is no profile
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileError {
    /// The name has no letters, or others than small ones, digits and `-`
    BadId(String),
    /// Maker, line or name are empty, or a known field has no text
    EmptyName,
    /// A mixture that does not say so in its name, or a product that says so
    GenericName(String),
    /// A list of single bars without a bar in it
    NoBars,
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadId(id) => write!(
                f,
                "\"{id}\" is no name for a profile, which has small letters, digits and -"
            ),
            Self::EmptyName => f.write_str("a name in the profile is empty"),
            Self::GenericName(name) => write!(
                f,
                "\"{name}\": a mixture of several makers is called \"generic ...\", and no product is"
            ),
            Self::NoBars => f.write_str("a measurement of single bars has no bars"),
        }
    }
}

impl std::error::Error for ProfileError {}

impl Profile {
    /// A profile with an id that a design selects it by, such as `polymaker-polylite-pla-pro`
    pub fn new(
        id: &str,
        kind: ProfileKind,
        measurements: Vec<Measurement>,
    ) -> Result<Self, ProfileError> {
        let is_id = id.starts_with(|c: char| c.is_ascii_lowercase())
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !is_id {
            return Err(ProfileError::BadId(id.into()));
        }
        let says_generic = |name: &str| name.trim().to_lowercase().starts_with("generic");
        match &kind {
            ProfileKind::Published(product) | ProfileKind::Users(product) => {
                let known = [
                    &product.grade,
                    &product.variant,
                    &product.sku,
                    &product.revision,
                ];
                let names = known.into_iter().filter_map(Known::said);
                let mut names = names.chain([&product.maker, &product.line]);
                if names.any(|n| n.trim().is_empty()) {
                    return Err(ProfileError::EmptyName);
                }
                if says_generic(&product.maker) || says_generic(&product.line) {
                    return Err(ProfileError::GenericName(product.line.clone()));
                }
            }
            ProfileKind::Generic(name) if !says_generic(name) => {
                return Err(ProfileError::GenericName(name.clone()));
            }
            ProfileKind::Generic(_) => {}
        }
        let is_empty = |m: &Measurement| match &m.property {
            Property::Strength(_, v)
            | Property::Stiffness(_, v)
            | Property::BendingStrength(_, v)
            | Property::BendingStiffness(_, v) => matches!(v, Values::Each(all) if all.is_empty()),
            Property::Endured(..) => false,
        };
        if measurements.iter().any(is_empty) {
            return Err(ProfileError::NoBars);
        }
        let takes_water = is_named_polyamide(&kind).or_else(|| weaker_when_damp(&measurements));
        Ok(Self {
            id: id.into(),
            kind,
            measurements,
            takes_water,
            warnings: Vec::new(),
        })
    }

    /// The same for a plastic that gets weaker by water, with a text that says how that is known. Names
    /// of polyamides and tests of damp bars tell it without this
    #[must_use]
    pub fn that_takes_water(self, why: &str) -> Self {
        Self {
            takes_water: Some(why.into()),
            ..self
        }
    }

    /// The same with what somebody has to know about it, which every answer about it shows
    #[must_use]
    pub fn with_warnings(self, warnings: Vec<Warning>) -> Self {
        Self { warnings, ..self }
    }

    /// What somebody has to know about it before printing with it. No verdict follows from it
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// Why a part of it counts as damp unless somebody says that it stays dry. Nothing means that nobody
    /// has shown it, and not that water does it no harm
    pub fn takes_water(&self) -> Option<&str> {
        self.takes_water.as_deref()
    }

    /// The name that a design selects it by
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Which filament it is, and who stands behind the numbers
    pub fn kind(&self) -> &ProfileKind {
        &self.kind
    }

    /// Everything that is known about it, in the order in which it was given
    pub fn measurements(&self) -> &[Measurement] {
        &self.measurements
    }
}

/// Whether a name says that the plastic is a polyamide (nylon) or has one in it
fn is_named_polyamide(kind: &ProfileKind) -> Option<String> {
    let name = match kind {
        ProfileKind::Published(product) | ProfileKind::Users(product) => &product.line,
        ProfileKind::Generic(name) => name,
    };
    let small = name.to_lowercase();
    // a support for PA12 goes with a polyamide, and is none
    let small = small.split(" for ").next().unwrap_or_default();
    let mut words = small.split(|c: char| !c.is_ascii_alphanumeric());
    let is_one = words.any(|word| {
        let is_numbered = |rest: &str| rest.bytes().all(|b| b.is_ascii_digit());
        // PEBA is made of blocks, and some of them are polyamide
        matches!(word, "ppa" | "paht" | "copa" | "peba" | "polyamide")
            || word.contains("nylon")
            || word.strip_prefix("pa").is_some_and(is_numbered)
    });
    is_one.then(|| format!("{name} is a polyamide or has one in it"))
}

/// Whether damp bars were weaker than dry ones that were tested in the same way
fn weaker_when_damp(all: &[Measurement]) -> Option<String> {
    let average = |values: &Values<Pressure>| match values {
        Values::Average { of, .. } | Values::Unnamed(of) => of.get().in_mpa(),
        Values::Each(bars) => {
            bars.iter().map(|b| b.get().in_mpa()).sum::<f64>() / bars.len() as f64
        }
    };
    let of = |m: &Measurement| match &m.property {
        Property::Strength(_, v) => Some((0, average(v))),
        Property::Stiffness(_, v) => Some((1, average(v))),
        Property::BendingStrength(_, v) => Some((2, average(v))),
        Property::BendingStiffness(_, v) => Some((3, average(v))),
        Property::Endured(..) => None,
    };
    let with = |water: Water| {
        let own = all.iter().filter(move |m| m.water == Known::Is(water));
        own.filter_map(|m| Some((m, of(m)?)))
    };
    with(Water::Damp).find_map(|(damp, (kind, weak))| {
        let is_pair = |dry: &Measurement| {
            dry.property.pulled() == damp.property.pulled()
                && dry.of == damp.of
                && dry.treated == damp.treated
                && std::mem::discriminant(&dry.specimen) == std::mem::discriminant(&damp.specimen)
        };
        let mut stronger = with(Water::Dry).filter(|(dry, _)| is_pair(dry));
        let is_weaker = stronger.any(|(_, (other, strong))| other == kind && weak < strong);
        is_weaker.then(|| format!("damp bars were weaker than dry ones: {}", damp.source))
    })
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ProfileKind::Published(product) => write!(f, "{product}"),
            ProfileKind::Users(product) => write!(f, "{product}, with numbers of the user"),
            ProfileKind::Generic(name) => write!(f, "{name}, a mixture of several makers"),
        }
    }
}
