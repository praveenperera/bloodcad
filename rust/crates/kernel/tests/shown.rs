//! The surfaces that the triangles of a file show, against how the part was made

#[path = "topology/support.rs"]
#[allow(dead_code, reason = "shared with the tests of faces and edges")]
mod support;

mod shown {
    mod exact;
    mod files;
    mod kinds;
    mod searching;
}
