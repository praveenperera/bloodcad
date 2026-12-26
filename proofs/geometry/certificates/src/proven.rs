//! The part of this package that Verus proves. `cargo run -- proofs` starts it on this file
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#![allow(dead_code)]

mod checker;
