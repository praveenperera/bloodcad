//! Texts for walls, offsets and plates

use bloodcad_kernel::{
    FieldErrorKind, GridMade, GridWall, NoExactWall, OffsetError, Solid, V3, WallError,
    WallTrouble, WallWay, Walled,
};

use super::digest_shape;
use crate::walls::WallCaseError;
use crate::walls::family::Walls;
use crate::walls::mixed::{MixedPart, random_walls};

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

/// A shape that people print and its wall by either way
pub fn digest_any_walls(family: Walls, seed: u64) -> String {
    let Ok(Some(c)) = family.case(seed) else {
        return "unbuilt".into();
    };
    format!("{} {}", digest_shape(&c.part), digest_any(c.any()))
}

/// The walls of random turned parts by either way
pub fn digest_random_walls(seed: u64) -> String {
    let Ok(cases) = random_walls(seed) else {
        return "unbuilt".into();
    };
    let made: Vec<String> = cases.iter().map(|c| digest_any(c.any())).collect();
    made.join(" ")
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

/// A shape that people print and its exact wall
pub fn digest_walls(family: Walls, seed: u64) -> String {
    let Ok(Some(c)) = family.case(seed) else {
        return "unbuilt".into();
    };
    let made = match c.exact() {
        Ok(s) => digest_shape(&s),
        Err(WallCaseError::Wall(e)) => refusal(e),
        Err(e) => format!("{e:?}"),
    };
    format!("{} {made}", digest_shape(&c.part))
}
