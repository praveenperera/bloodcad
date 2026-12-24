//! Texts for walls, offsets and plates

use bloodcad_kernel::{
    FieldErrorKind, GridMade, GridWall, NoExactWall, OffsetError, Solid, V3, WallError,
    WallTrouble, WallWay, Walled,
};

use super::digest_shape;
use crate::shells::family::Shells;
use crate::shells::mixed::MixedPart;
use crate::shells::{WallCase, WallCaseError};

fn bits(x: f64) -> u64 {
    (x + 0.0).to_bits()
}

fn spot(p: V3) -> String {
    format!("{},{},{}", bits(p.x), bits(p.y), bits(p.z))
}

fn refusal(e: OffsetError) -> String {
    match e {
        OffsetError::Shape(e) => format!("{:?}", e.kind),
        OffsetError::PartedCorner(_) => "BadEdge".into(),
        OffsetError::NoExactWall(NoExactWall { why, instead }) => {
            let why = match why {
                WallTrouble::Uneven { place, by } => format!("Uneven,{},{}", spot(place), bits(by)),
                WallTrouble::Beyond { place } => format!("Beyond,{}", spot(place)),
                WallTrouble::Apart => "Apart".into(),
            };
            let instead = match instead {
                GridWall::Shell(d) => format!("Shell,{}", bits(d)),
                GridWall::Hollow(d) => format!("Hollow,{}", bits(d)),
                GridWall::ShellAround(d) => format!("ShellAround,{}", bits(d)),
                GridWall::Offset(d) => format!("Offset,{}", bits(d)),
                GridWall::Thicker => "Thicker".into(),
            };
            format!("NoExactWall,{why},{instead}")
        }
        e => format!("{e:?}"),
    }
}

fn digest_wall(made: Result<Solid, OffsetError>) -> String {
    made.map_or_else(refusal, |s| digest_shape(&s))
}

fn digest_any(made: Result<Walled, WallCaseError>) -> String {
    match made {
        Ok(Walled { solid, way }) => {
            let shape = digest_shape(&solid);
            match way {
                WallWay::Exact => shape,
                WallWay::Grid(GridMade {
                    cell,
                    error,
                    left_out,
                }) => format!("{shape},{},{},{}", bits(cell), bits(error), bits(left_out)),
            }
        }
        Err(WallCaseError::AnyWall(WallError::Offset(e))) => refusal(e),
        Err(WallCaseError::AnyWall(WallError::Field(e))) => match e.kind {
            FieldErrorKind::Shape(e) => format!("{e:?}"),
            FieldErrorKind::TooManySamples(_) => "TooManySamples".into(),
            FieldErrorKind::TooThin(_) => "TooThin".into(),
            e => format!("{e:?}"),
        },
        Err(e) => format!("{e:?}"),
    }
}

/// The parts of a seed and their walls by either way
pub fn digest_any_shells(family: Shells, seed: u64) -> String {
    digest_cases(family, seed, |c| digest_any(c.any()))
}

/// Every operation on the random part of a seed
pub fn digest_mixed(seed: u64) -> String {
    let Ok(part) = MixedPart::new(seed) else {
        return "unbuilt".into();
    };
    let mut out = vec![digest_shape(&part.solid)];
    out.extend(part.made().map(digest_wall));
    out.join(" ")
}

/// The parts of a seed and their exact walls
pub fn digest_shells(family: Shells, seed: u64) -> String {
    digest_cases(family, seed, |c| match c.exact() {
        Ok(s) => digest_shape(&s),
        Err(WallCaseError::Wall(e)) => refusal(e),
        Err(e) => format!("{e:?}"),
    })
}

fn digest_cases(family: Shells, seed: u64, wall: impl Fn(&WallCase) -> String) -> String {
    let made: Vec<String> = family
        .cases(seed)
        .unwrap_or_default()
        .iter()
        .flat_map(|c| [digest_shape(&c.part), wall(c)])
        .collect();
    if made.is_empty() {
        return "unbuilt".into();
    }
    made.join(" ")
}
