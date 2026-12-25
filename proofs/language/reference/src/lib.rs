//! A second evaluator for a part of the FerusCAD language
//!
//! It is written from the documentation, and shares no code with the interpreter of the product. Slow and plain is right
//! here: it walks over the tree, and looks everything up where it needs it

pub mod answer;
pub mod calls;
pub mod check;
pub mod code;
pub mod compare;
pub mod decimals;
pub mod designs;
pub mod edges;
pub mod eval;
pub mod faults;
pub mod generate;
pub mod host;
pub mod lexer;
pub mod mistakes;
pub mod parser;
pub mod reduce;
pub mod run;
pub mod shapes;
pub mod show;
pub mod sources;
pub mod tree;
pub mod types;
pub mod units;
pub mod value;
