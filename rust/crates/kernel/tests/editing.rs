//! Edits of finished parts against the same parts built with the other sizes

#[path = "topology/support.rs"]
#[allow(dead_code, reason = "shared with the tests of faces and edges")]
mod support;

#[path = "shown/files.rs"]
#[allow(dead_code, reason = "shared with the tests of surfaces from files")]
mod files;

mod editing {
    mod dials;
    mod drilled;
    mod finishes;
    mod halves;
    mod parts;
    mod pieces;
    mod removals;
}
