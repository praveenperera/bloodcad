//! What a solid weighs in at, and the outlines of its faces

#[path = "topology/support.rs"]
#[allow(dead_code, reason = "shared with the tests of faces and edges")]
mod support;

#[path = "shown/files.rs"]
#[allow(dead_code, reason = "shared with the tests of surfaces from files")]
mod files;

mod measuring {
    mod mass;
    mod outlines;
}
