//! What becomes of triangles with holes, cracks, flaps and walls inside

#[path = "topology/support.rs"]
#[allow(dead_code, reason = "shared with the tests of faces and edges")]
mod support;

mod repair {
    mod cut;
    mod doubt;
    mod flaps;
    mod mending;
    mod soups;
}
