//! Texts for solids from free surfaces

use feruscad_kernel::{FreeformError, FreeformErrorKind, Solid, SurfaceSweepError};

use super::swept::refusal;
use super::{Hash, digest_of};
use crate::dice::Dice;
use crate::free::{Free, Wall};

/// The word for a refusal, with a number for its place and size where both engines tell them
fn reason(e: FreeformError) -> String {
    use FreeformErrorKind::{
        Askew, Astray, BelowFloor, Bulges, Creased, Crosses, Crowded, Outside, Overhang, Pinched,
        Shape, TooThick,
    };
    let (word, size) = match e.kind {
        Shape(kind) => return format!("Shape.{kind:?}"),
        TooThick { radius } => ("TooThick".to_owned(), Some(radius)),
        Bulges { by } => ("Bulges".to_owned(), Some(by)),
        kind @ (Pinched | Creased | Crosses | Overhang | BelowFloor | Outside | Crowded | Askew
        | Astray) => (format!("{kind:?}"), None),
        kind => return format!("{kind:?}"),
    };
    let mut h = Hash::new();
    let place = e.place.into_iter().flat_map(|p| [p.x, p.y, p.z]);
    for x in place.chain(size) {
        h.add((x + 0.0).to_bits());
    }
    format!("{word}.{}", h.0)
}

fn answer(made: Result<Solid, FreeformError>) -> String {
    match made {
        Ok(s) => digest_of(&s),
        Err(e) => reason(e),
    }
}

/// The wall, the block and the filled solid of a seed
pub fn digest_free(family: Free, seed: u64) -> String {
    let mut d = Dice::new(seed);
    let Ok(plan) = family.plan(&mut d) else {
        return "unbuilt".into();
    };
    let wall = Wall::new(family, &mut d);
    match plan.skin() {
        Ok(skin) => [skin.wall(wall), skin.block(), skin.filled()]
            .map(answer)
            .join(" "),
        Err(SurfaceSweepError::Surface(e)) => reason(e),
        Err(SurfaceSweepError::Sweep(e)) => refusal(e),
    }
}
