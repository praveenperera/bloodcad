//! The holes, bosses, slots and the like that a part has, against how it was made

#[path = "topology/support.rs"]
#[allow(dead_code, reason = "shared with the tests of faces and edges")]
mod support;

#[path = "shown/files.rs"]
#[allow(dead_code, reason = "shared with the tests of surfaces from files")]
mod files;

mod features {
    mod files;
    mod finding;
    mod kinds;
    mod parts;
    mod rows;
    mod slots;
}
