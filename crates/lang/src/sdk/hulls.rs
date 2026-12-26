//! Solids around others, solids from flat faces, and cuts that keep both sides

use feruscad::{Angle, Lap, LapGaps, Lapped, Length, Plane, Point3, Result, Solid};

use super::{FaceChoice, counted};
use crate::host::{List, Lists, Registry};

pub(super) fn register(all: &mut Registry) {
    all.open::<Lapped>();
    all.function(
        "hull",
        "the smallest solid without dents around several solids",
        ["solids"],
        |solids: List<Solid>| Solid::hull(&solids.0),
    );
    all.function(
        "hull_of_points",
        "the smallest solid without dents around points",
        ["points"],
        |points: List<Point3>| Solid::hull_of_points(&points.0),
    );
    all.function(
        "is_convex",
        "whether it has no dents",
        ["solid"],
        |solid: Solid| solid.is_convex(),
    );
    all.function(
        "grown_by",
        "everything that a tool covers while its origin moves through the solid. A ball rounds every outer edge, and a box grows it along the axes. The tool has no dents",
        ["solid", "tool"],
        |solid: Solid, tool: Solid| solid.grown_by(&tool),
    );
    all.function(
        "polyhedron",
        "a solid from points and flat faces. Each face lists its corners by their number in `points`, counted from 0 and counterclockwise seen from outside",
        ["points", "faces"],
        |points: List<Point3>, faces: Lists<i64>| -> Result<Solid> {
            let corners = |face: List<i64>| -> Result<Vec<usize>> {
                face.0
                    .into_iter()
                    .map(|own| counted("polyhedron", own))
                    .collect()
            };
            let faces: Vec<Vec<usize>> = faces.0.into_iter().map(corners).collect::<Result<_>>()?;
            Solid::polyhedron(&points.0, &faces)
        },
    );
    all.function(
        "draft",
        "tilts faces for a mold, around the line where each of them meets the `neutral` plane. That plane faces the way in which the mold opens, and a positive angle makes the part narrower in that direction. The faces keep their names",
        ["solid", "faces", "!angle", "!neutral"],
        |solid: Solid, faces: FaceChoice, angle: Angle, neutral: Plane| {
            solid.draft(faces.on(&solid)?, neutral, angle)
        },
    );
    all.function(
        "split_lap",
        "cuts a flat or bent wall in two, with a tongue on the piece behind the cut that lies on `faces` and goes on up to `end`. Glue holds both together. `thickness` is how much of the wall the tongue has. The room around it is `clearance` over it, `cut` at the cut and `tip` at its end, which are 0.2mm, 0.3mm and 0.3mm if they are not named",
        [
            "solid",
            "faces",
            "!at",
            "!end",
            "!thickness",
            "!clearance",
            "!cut",
            "!tip",
        ],
        |solid: Solid,
         faces: FaceChoice,
         at: Plane,
         end: Plane,
         thickness: Length,
         clearance: Option<Length>,
         cut: Option<Length>,
         tip: Option<Length>| {
            let usual = LapGaps::default();
            solid.split_lap(&Lap {
                at,
                end,
                faces: faces.on(&solid)?,
                thickness,
                gaps: LapGaps {
                    clearance: clearance.unwrap_or(usual.clearance),
                    cut: cut.unwrap_or(usual.cut),
                    tip: tip.unwrap_or(usual.tip),
                },
            })
        },
    );
}
