//! Texts for sweeps, tubes and lofts

use feruscad_kernel::{LapError, OffsetError, Solid, SweepError, V3};

use super::digest_shape;
use crate::swept::cases::{
    Duct, LoftCase, Neck, TightBend, changing_case, guided_case, sweep_case,
};
use crate::swept::coils::{PipeCase, SpringCase};
use crate::swept::made::{Made, Refusal};
use crate::swept::{Drawn, Swept};

fn bits(x: f64) -> u64 {
    (x + 0.0).to_bits()
}

fn with(name: &str, numbers: &[f64]) -> String {
    let numbers: String = numbers.iter().map(|&x| format!(",{}", bits(x))).collect();
    format!("{name}{numbers}")
}

/// The word for a refusal with the numbers in it
pub(super) fn refusal(e: SweepError) -> String {
    match e {
        SweepError::Shape(e) => format!("{:?}", e.kind),
        SweepError::TightBend {
            along,
            radius,
            least,
        } => with("TightBend", &[along, radius, least]),
        SweepError::TurnsBack { along } => with("TurnsBack", &[along]),
        SweepError::ShortPiece {
            along,
            length,
            least,
        } => with("ShortPiece", &[along, length, least]),
        SweepError::MeetsItself { along, other } => with("MeetsItself", &[along, other]),
        SweepError::NoRoom { along, wall } => with("NoRoom", &[along, wall]),
        SweepError::UnevenWall { along, wall } => with("UnevenWall", &[along, wall]),
        SweepError::CoilsTouch { pitch, least } => with("CoilsTouch", &[pitch, least]),
        SweepError::Bulges {
            at: V3 { x, y, z },
            by,
        } => with("Bulges", &[x, y, z, by]),
        e => format!("{e:?}"),
    }
}

fn digest_sweep(made: Result<Solid, SweepError>) -> String {
    made.map_or_else(refusal, |s| digest_shape(&s))
}

fn swept(family: Swept, seed: u64) -> Drawn<String> {
    Ok(match family {
        Swept::Sweeps => digest_sweep(sweep_case(seed)?.solid()),
        Swept::Ducts => digest_sweep(Duct::new(seed)?.case.solid()),
        Swept::Necks => digest_sweep(Neck::new(seed).solid()?),
        Swept::TightBends => {
            let tries = TightBend::new(seed)?.tries()?;
            let texts: Vec<String> = tries.into_iter().map(digest_sweep).collect();
            texts.join(" ")
        }
        Swept::Changing => digest_sweep(changing_case(seed)?.solid()),
        Swept::Guided => digest_sweep(guided_case(seed)?.solid()),
        Swept::Lofts => digest_sweep(LoftCase::new(seed)?.solid()),
        Swept::Springs => digest_sweep(SpringCase::new(seed)?.wound().and_then(|s| s.solid())),
        Swept::Pipes => digest_sweep(PipeCase::new(seed, false)?.solid()),
        Swept::RoundedPipes => digest_sweep(PipeCase::new(seed, true)?.solid()),
    })
}

/// The sweep of a seed
pub fn digest_swept(family: Swept, seed: u64) -> String {
    swept(family, seed).unwrap_or_else(|_| "unbuilt".into())
}

fn why(e: Refusal) -> String {
    match e {
        Refusal::Shape(e) => format!("{:?}", e.kind),
        Refusal::Sweep(e) => refusal(e),
        Refusal::Offset(OffsetError::Shape(e)) => format!("{:?}", e.kind),
        Refusal::Offset(OffsetError::PartedCorner(_)) => "PartedCorner".into(),
        Refusal::Offset(e) => format!("{e:?}"),
        Refusal::Hull(e) => format!("{e:?}"),
        Refusal::Lap(LapError::Shape(e)) => format!("{:?}", e.kind),
        Refusal::Lap(LapError::Size(_)) => "Size".into(),
        Refusal::Lap(LapError::CannotFollow { .. }) => "CannotFollow".into(),
        Refusal::Lap(LapError::Thin {
            at: V3 { x, y, z },
            size,
            ..
        }) => with("Thin", &[x, y, z, size]),
        Refusal::Lap(LapError::Tight {
            at: V3 { x, y, z },
            gap,
            ..
        }) => with("Tight", &[x, y, z, gap]),
        Refusal::Lap(LapError::PlanesMeet { .. }) => "PlanesMeet".into(),
        Refusal::Lap(LapError::Loose { .. }) => "Loose".into(),
        Refusal::Lap(e) => format!("{e:?}"),
        Refusal::Faces => "Faces".into(),
    }
}

/// All shapes of a seed that no judge measures
pub fn digest_made(family: Made, seed: u64) -> String {
    let texts = match family.shapes(seed) {
        Ok(shapes) => shapes
            .into_iter()
            .map(|made| made.map_or_else(why, |s| digest_shape(&s)))
            .collect::<Vec<String>>(),
        Err(e) => return format!("unbuilt,{}", why(e)),
    };
    texts.join(" ")
}
