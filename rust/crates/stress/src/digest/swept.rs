//! Texts for sweeps, tubes and lofts

use bloodcad_kernel::{Solid, SweepError, V3};

use super::digest_shape;
use crate::swept::cases::{
    Duct, LoftCase, Neck, TightBend, changing_case, guided_case, sweep_case,
};
use crate::swept::coils::{PipeCase, SpringCase};
use crate::swept::{Drawn, Swept};

fn bits(x: f64) -> u64 {
    (x + 0.0).to_bits()
}

fn refusal(e: SweepError) -> String {
    let with = |name: &str, numbers: &[f64]| {
        let numbers: String = numbers.iter().map(|&x| format!(",{}", bits(x))).collect();
        format!("{name}{numbers}")
    };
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

fn digest_made(made: Result<Solid, SweepError>) -> String {
    made.map_or_else(refusal, |s| digest_shape(&s))
}

fn swept(family: Swept, seed: u64) -> Drawn<String> {
    Ok(match family {
        Swept::Sweeps => digest_made(sweep_case(seed)?.solid()),
        Swept::Ducts => digest_made(Duct::new(seed)?.case.solid()),
        Swept::Necks => digest_made(Neck::new(seed).solid()?),
        Swept::TightBends => {
            let tries = TightBend::new(seed)?.tries()?;
            let texts: Vec<String> = tries.into_iter().map(digest_made).collect();
            texts.join(" ")
        }
        Swept::Changing => digest_made(changing_case(seed)?.solid()),
        Swept::Guided => digest_made(guided_case(seed)?.solid()),
        Swept::Lofts => digest_made(LoftCase::new(seed)?.solid()),
        Swept::Springs => digest_made(SpringCase::new(seed)?.wound().and_then(|s| s.solid())),
        Swept::Pipes => digest_made(PipeCase::new(seed, false)?.solid()),
        Swept::RoundedPipes => digest_made(PipeCase::new(seed, true)?.solid()),
    })
}

/// The sweep of a seed
pub fn digest_swept(family: Swept, seed: u64) -> String {
    swept(family, seed).unwrap_or_else(|_| "unbuilt".into())
}
