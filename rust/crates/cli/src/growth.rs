//! How large a design is and how much it grew since its last export, for a reader who judges whether that is worth it

use std::fmt::Write as _;

use feruscad::{Change, Design, DesignDelta, Name, PartDelta, SolidEstimate};
use feruscad_lang::json::Json;

use crate::show::point;

/// What nobody may read out of a rough mass
const MEANING: &str = "no sliced print mass, which depends on walls, infill and supports";

/// All parts together
pub fn total_text(out: &mut String, design: &Design) {
    let own = design.solid_estimate();
    let _ = writeln!(out, "all parts: {own} ({}). It is {MEANING}", own.basis());
}

/// Grams of a full part, behind a name that nobody takes for the mass of a print
pub fn mass_field(own: &SolidEstimate) -> (&'static str, Json) {
    let grams = own.rough_solid_mass.in_grams();
    ("rough_solid_mass_g", Json::Number(tidy(grams)))
}

/// All parts together, or nothing without a design
pub fn total_json(design: Option<&Design>) -> Json {
    let Some(own) = design.map(Design::solid_estimate) else {
        return Json::Null;
    };
    let plastics = own.plastics.iter().map(|plastic| {
        let density = tidy(plastic.density.in_grams_per_cm3());
        Json::Object(vec![
            ("name", plastic.name.into()),
            ("density_g_per_cm3", Json::Number(density)),
        ])
    });
    Json::Object(vec![
        ("volume_mm3", Json::Number(tidy(own.volume.in_mm3()))),
        mass_field(&own),
        ("plastics", Json::List(plastics.collect())),
        ("is_assumed", Json::Bool(own.is_assumed)),
        (
            "meaning",
            format!("{}. It is {MEANING}", own.basis()).into(),
        ),
    ])
}

/// What an export changed, beside the files that it wrote
pub fn delta_json(delta: &DesignDelta) -> Json {
    let names = |all: &[Name]| Json::List(all.iter().map(|own| own.as_str().into()).collect());
    let volume = change(delta.volume, |own| Json::Number(tidy(own.in_mm3())));
    let mass = change(delta.rough_solid_mass, |own| {
        Json::Number(tidy(own.in_grams()))
    });
    let resized = delta.resized.iter().map(part_json);
    let Change { before, after } = &delta.design;
    Json::Object(vec![
        ("is_same_design", Json::Bool(delta.is_same_design)),
        (
            "design",
            Json::Object(vec![
                ("before", before.as_str().into()),
                ("after", after.as_str().into()),
            ]),
        ),
        ("parts", change(delta.part_count, Json::from)),
        ("volume_mm3", volume),
        ("rough_solid_mass_g", mass),
        ("added", names(&delta.added)),
        ("removed", names(&delta.removed)),
        ("resized", Json::List(resized.collect())),
        ("text", delta.to_string().into()),
    ])
}

fn part_json(part: &PartDelta) -> Json {
    let volume = change(part.volume, |own| Json::Number(tidy(own.in_mm3())));
    let footprint = part.footprint_percent();
    Json::Object(vec![
        ("name", part.name.as_str().into()),
        ("size_mm", change(part.size, point)),
        ("volume_mm3", volume),
        (
            "footprint_percent",
            footprint.map_or(Json::Null, |by| Json::Number(tidy(by))),
        ),
    ])
}

fn change<T: Copy>(of: Change<T>, json: impl Fn(T) -> Json) -> Json {
    Json::Object(vec![("before", json(of.before)), ("after", json(of.after))])
}

/// Without the last digits of a sum, which say nothing
fn tidy(x: f64) -> f64 {
    (x * 1e6).round() / 1e6 + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_negative_values_are_shown_as_zero_in_json() {
        assert_eq!(Json::Number(tidy(-1e-7)).to_string(), "0");
        assert_eq!(Json::Number(tidy(-1e-6)).to_string(), "-0.000001");
    }
}
