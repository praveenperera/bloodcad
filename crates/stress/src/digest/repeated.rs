//! Texts for parts that were repeated

use super::digest_of;
use crate::repeated::{Repeated, repeat_answer};

/// The copies of the part of a seed
pub fn digest_repeated(family: Repeated, seed: u64) -> String {
    match repeat_answer(family, seed) {
        Ok(Ok(s)) => digest_of(&s),
        Ok(Err(e)) => format!("{:?}", e.kind),
        Err(_) => "unbuilt".into(),
    }
}
