//! Shapes with a color on each face, and bodies that print them

use bloodcad::{Body, Color as Shown, Filament, Move, Painted, Solid};

use super::{Color, Describe, FaceChoice};
use crate::host::{List, Opaque, Registry};

impl Describe for Painted {
    fn describe(&self) -> String {
        let color = self.color();
        let color = color.map_or("no color".into(), |c: Shown| c.to_string());
        format!("Painted({}, {color})", self.solid().describe())
    }
}

impl Opaque for Painted {}

pub(super) fn register(all: &mut Registry) {
    shapes(all);
    bodies(all);
}

fn shapes(all: &mut Registry) {
    all.function(
        "painted",
        "the solid with a color for the whole and for some faces, for a `body` with several `filaments`. It has none yet",
        ["solid"],
        |solid: Solid| solid.painted(),
    );
    all.function(
        "with_color",
        "colors the whole shape. Faces with a color of their own keep it",
        ["shape", "color"],
        |shape: Painted, color: Color| -> bloodcad::Result<Painted> {
            Ok(shape.with_color(color.parse()?))
        },
    );
    all.function(
        "with_face_color",
        "colors some faces, as in `shape.with_face_color(faces().facing(Z), red)?`",
        ["shape", "faces", "color"],
        |shape: Painted, faces: FaceChoice, color: Color| {
            let faces = faces.on(&shape.solid())?;
            shape.with_face_color(faces, color.parse()?)
        },
    );
    all.function(
        "moved",
        "a copy that is moved or turned with its colors",
        ["shape", "by"],
        |shape: Painted, by: Move| shape.moved(by),
    );
    all.function(
        "solid",
        "the solid without its colors",
        ["shape"],
        |shape: Painted| shape.solid(),
    );
}

fn bodies(all: &mut Registry) {
    all.function(
        "painted_body",
        "a piece of a part with faces in several filaments. Each color that the shape shows needs the filament with the same color, and the color of the whole shape is the one of the inside. The slicer decides how deep a color goes, so make letters a body of their own if their depth matters",
        ["name", "shape", "filaments"],
        |name: String, shape: Painted, filaments: List<Filament>| {
            Body::painted(&name, &shape, &filaments.0)
        },
    );
}
