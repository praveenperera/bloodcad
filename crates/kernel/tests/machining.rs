//! Holes, pockets, raised shapes and other work on finished solids

#[path = "topology/support.rs"]
#[allow(dead_code, reason = "shared with the tests of faces and edges")]
mod support;

#[path = "shown/files.rs"]
#[allow(dead_code, reason = "shared with the tests of surfaces from files")]
mod files;

mod machining {
    mod drilling;
    mod pockets;
    mod reliefs;
    mod sketches;
}
