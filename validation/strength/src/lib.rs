//! Judges answers about the strength of parts
//!
//! It takes no code of the solver that it judges, and knows of it only what anybody sees: a part, a question, an answer

pub mod answer;
pub mod around;
pub mod ask;
pub mod balance;
pub mod bench;
pub mod broke;
pub mod case;
pub mod deck;
pub mod expected;
pub mod field;
pub mod filament;
pub mod formulas;
pub mod jobs;
pub mod judge;
pub mod make;
pub mod mesh;
pub mod patch;
pub mod point;
pub mod reference;
pub mod report;
pub mod rough;
pub mod rounded;
pub mod skin;
pub mod surface;
pub mod tensor;
mod trouble;
pub mod words;

pub use trouble::Trouble;
