//! Random hard cases for the geometry engine, judged without its own logic
//!
//! Every case comes from a seed, so whoever has the seed has the case. [`digest`] turns results
//! into short texts, which shows whether two engines give the same bits

pub mod answer;
pub mod arrays;
pub mod broken;
pub mod cases;
pub mod chains;
pub mod cuts;
pub mod dice;
pub mod digest;
pub mod drawings;
pub mod edges;
pub mod edited;
pub mod exact;
pub mod frames;
pub mod free;
pub mod grown;
pub mod hostile;
pub mod judge;
pub mod known;
pub mod laid;
pub mod machined;
pub mod mechanisms;
pub mod pictures;
pub mod repeated;
pub mod shells;
pub mod shown;
pub mod skins;
mod steps;
pub mod stops;
pub mod stored;
pub mod stretched;
pub mod swept;
pub mod thinned;
pub mod trimmed;
pub mod truth;
pub mod written;
