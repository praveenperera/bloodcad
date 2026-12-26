//! Drawings raised from faces of any shape, engraved into them and cut through walls

#[path = "topology/support.rs"]
#[allow(dead_code, reason = "shared with the tests of faces and edges")]
mod support;

mod detail {
    mod balls;
    mod grips;
    mod inlays;
    mod landing;
    mod letters;
    mod made;
    mod nozzle;
    mod projected;
    mod refused;
    mod room;
    mod textures;
    mod textures_around;
    mod textures_free;
    mod textures_open;
    mod through;
    mod turned;
    mod unrolled;
    mod wires;
}
