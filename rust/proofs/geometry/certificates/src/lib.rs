//! A trial: the engine says that two parts are apart, a certificate shows it, and a small checker says yes or no
//!
//! Only [`checker`] has to be trusted, and Verus proves that its yes is right. [`maker`] looks at finished parts and can use
//! any way it likes, since a mistake there can only cost a yes

pub mod attack;
pub mod checker;
pub mod dice;
pub mod engine;
mod hull;
pub mod maker;
pub mod pairs;
pub mod parts;
pub mod proofs;
mod space;
mod ways;
mod write;

pub use write::bytes;
