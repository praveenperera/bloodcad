//! What an edit makes of a part

use super::digest_of;
use crate::edited::{Edited, edit};

/// The part before the edit of a seed and the one after it
///
/// The engines have different words for some refusals, so a refusal is only that
pub fn digest_edited(family: Edited, seed: u64) -> String {
    let name = family.name();
    match edit(family, seed) {
        None => format!("{name} {seed} unbuilt"),
        Some(t) => {
            let after = t.after.map_or_else(|_| "refused".into(), |s| digest_of(&s));
            format!("{name} {seed} {} {after}", digest_of(&t.before))
        }
    }
}
