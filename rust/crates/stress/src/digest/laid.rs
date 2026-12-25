//! Texts for the way up that a part prints best

use bloodcad_kernel::{BedFit, PrintDirection};

use super::{Things, box_numbers, digest_places, place_of};
use crate::laid::LaidPart;

/// All ways to lay down the part of a seed, from the best one to the worst, with every number, and
/// then what the short way to a better one says
pub fn digest_laid(family: LaidPart, seed: u64) -> String {
    let (Ok(s), Ok(rules)) = (family.part(seed), family.rules(seed)) else {
        return "unbuilt".into();
    };
    let mut out = match s.print_directions(&rules) {
        Err(e) => vec![format!("{:?}", e.kind)],
        Ok(all) => {
            let ways = all.all().iter().map(digest_way);
            ways.chain([format!("{:?}", all.clear_gain())]).collect()
        }
    };
    out.push(
        match s.better_print_direction(&rules, |_, area, _| Ok(Some(area))) {
            Err(e) => format!("{:?}", e.kind),
            Ok(None) => "None".into(),
            Ok(Some(b)) => format!(
                "{:?} {} {}",
                b.gain,
                digest_way(&b.present),
                digest_way(&b.best)
            ),
        },
    );
    out.join(" ")
}

fn digest_way(way: &PrintDirection) -> String {
    let fit = match way.fit {
        BedFit::Fits => [0.0, 0.0],
        BedFit::FitsTurned { degrees } => [1.0, degrees],
        BedFit::TooWide => [2.0, 0.0],
        BedFit::TooTall { by } => [3.0, by],
    };
    let lay = [way.lay.x, way.lay.y, way.lay.z, way.lay.origin];
    let numbers = [
        f64::from(u8::from(way.is_present)),
        way.contact,
        way.overhang,
        way.support,
        way.height,
        way.margin,
        way.lean,
        // no angle is below zero
        way.load_angle.unwrap_or(-1.0),
    ];
    let starts = way.starts.iter();
    Things::new(way.starts.len())
        .with(place_of(way.up.vector()))
        .with(lay.into_iter().flat_map(place_of))
        .with(numbers)
        .with(fit)
        .with(starts.flat_map(|a| box_numbers(a.bounds).chain([a.length, a.area, a.gap])))
        .done()
        + "/"
        + &digest_places(&way.places)
}
