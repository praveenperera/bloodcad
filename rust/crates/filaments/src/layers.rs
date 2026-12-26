//! Whether prints are always the weakest across their layers
//!
//! An answer about bars whose lines ran in an unknown way leans on it, so it is compared wherever somebody tested both

use std::fmt;

use feruscad_strength::{Known, Pulled};

use crate::catalog::Catalog;
use crate::filament::{Bars, Fact, Filament, FilamentError, What, average, of_record};
use crate::report::Way;
use crate::supplement::{Settings, Supplement, Tested};

/// Strength in a pull or in a bend of printed bars of one plastic in one state, along its layers and across them
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    /// The product, or the words of a source that names none
    pub product: String,
    /// A strength in a pull or in a bend
    pub what: What,
    /// How the lines ran in the bars that were pulled along the layers
    pub way: Way,
    /// The value along the layers, by its id and in MPa
    pub along: (String, f64),
    /// The one across them
    pub across: (String, f64),
}

impl Layers {
    /// Whether the layers were no stronger than what lies in them
    pub fn is_weakest_across(&self) -> bool {
        self.across.1 <= self.along.1
    }
}

impl fmt::Display for Layers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            product,
            what,
            way,
            along: (one, along),
            across: (other, across),
        } = self;
        let percent = 100.0 * across / along;
        write!(
            f,
            "{product}, {what}: across {across:.1} MPa ({other}), {way} {along:.1} MPa ({one}), so {percent:.0} %"
        )
    }
}

/// Every pair in both datasets. A pair has the same plastic, color, settings, treatment and heat in the test
pub fn layers() -> Result<Vec<Layers>, FilamentError> {
    let mut pairs = Vec::new();
    for product in Catalog::bundled()?.products() {
        let filament = Filament::choose(&product.path, None, &[])?;
        pairs.extend(pairs_of(&product.path, filament.facts()));
    }
    let supplement = Supplement::bundled()?;
    for file in supplement.sources() {
        let mut others: Vec<(String, Vec<Fact>)> = Vec::new();
        for record in &file.records {
            if matches!(record.tested, Tested::Catalog { .. }) {
                continue;
            }
            let name = record.tested.to_string();
            let together = supplement.together(&record.id);
            let fact = of_record(None, &file.document, record, together);
            match others.iter_mut().find(|(other, _)| *other == name) {
                Some((_, facts)) => facts.push(fact),
                None => others.push((name, vec![fact])),
            }
        }
        for (name, facts) in &others {
            pairs.extend(pairs_of(name, facts));
        }
    }
    Ok(pairs)
}

fn pairs_of(product: &str, facts: &[Fact]) -> Vec<Layers> {
    let strengths = facts.iter().filter(|f| {
        matches!(f.what, What::Strength | What::BendingStrength) && f.bars == Bars::Printed
    });
    let value = |f: &Fact| Some((f.id.clone(), average(f.stress.as_ref()?)));
    let mut pairs = Vec::new();
    for across in strengths
        .clone()
        .filter(|f| f.pulled == Pulled::AcrossLayers)
    {
        for along in strengths.clone().filter(|f| is_pair(f, across)) {
            if let (Some(a), Some(b)) = (value(along), value(across)) {
                pairs.push(Layers {
                    product: product.into(),
                    what: along.what,
                    way: Way::of(&along.pulled),
                    along: a,
                    across: b,
                });
            }
        }
    }
    pairs
}

/// Whether everything but the angle of the lines was the same, which makes the direction
fn is_same_print(a: &Known<Box<Settings>>, b: &Known<Box<Settings>>) -> bool {
    match (a, b) {
        (Known::Is(a), Known::Is(b)) => {
            let raster = b.raster.clone();
            Settings {
                raster,
                ..(**a).clone()
            } == **b
        }
        (Known::NotSaid, Known::NotSaid) => true,
        _ => false,
    }
}

/// Whether only the direction differs between two tests
fn is_pair(along: &Fact, across: &Fact) -> bool {
    let (Some(a), Some(b)) = (&along.measurement, &across.measurement) else {
        return false;
    };
    along.what == across.what
        && matches!(along.pulled, Pulled::InLayers(_))
        && along.of == across.of
        && along.conditioning == across.conditioning
        && along.treated == across.treated
        && along.water == across.water
        && is_same_print(&along.settings, &across.settings)
        && along.source.document == across.source.document
        && along.edition == across.edition
        && a.temperature == b.temperature
}
