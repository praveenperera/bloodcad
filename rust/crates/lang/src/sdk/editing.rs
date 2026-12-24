//! Holes, pockets and bosses on a finished part, and changes of what a part has already

use bloodcad::{
    Angle, Drawing, Drill, EdgeFinish, Fault, FaultCode, Feature, Halves, Length, Plane, Point3,
    Quantity, Resize, Result, Solid,
};

use super::{Describe, FaceChoice};
use crate::host::{List, Lists, Opaque, Registry};

/// What a drill leaves for the head of a screw where it enters
#[derive(Clone, Copy, Debug)]
pub enum DrillHead {
    /// A flat step
    Counterbore { radius: Length, depth: Length },
    /// A cone
    Countersink { radius: Length, angle: Angle },
}

impl DrillHead {
    fn on(self, drill: Drill) -> Drill {
        match self {
            Self::Counterbore { radius, depth } => drill.counterbored(radius, depth),
            Self::Countersink { radius, angle } => drill.countersunk(radius, angle),
        }
    }
}

impl Describe for DrillHead {
    fn describe(&self) -> String {
        let of = |name: &str, radius: Length, other: Quantity| {
            format!("{name}({}, {other})", Quantity::from(radius))
        };
        match *self {
            Self::Counterbore { radius, depth } => of("Counterbore", radius, depth.into()),
            Self::Countersink { radius, angle } => of("Countersink", radius, angle.into()),
        }
    }
}

impl Describe for EdgeFinish {
    fn describe(&self) -> String {
        match *self {
            Self::Sharp => "Sharp".into(),
            Self::Round(radius) => format!("Round({})", Quantity::from(radius)),
            Self::Chamfer(size) => format!("Chamfer({})", Quantity::from(size)),
        }
    }
}

impl Opaque for DrillHead {}
impl Opaque for EdgeFinish {}

pub(super) fn register(all: &mut Registry) {
    additions(all);
    edits(all);
    pieces(all);
}

/// New sizes along the axes. The first of them says how much the others follow
fn new_sizes(x: Option<Length>, y: Option<Length>, z: Option<Length>) -> Option<Resize> {
    let along_y = match (x.map(Resize::x), y) {
        (Some(sizes), Some(y)) => Some(sizes.and_y(y)),
        (sizes, y) => sizes.or(y.map(Resize::y)),
    };
    match (along_y, z) {
        (Some(sizes), Some(z)) => Some(sizes.and_z(z)),
        (sizes, z) => sizes.or(z.map(Resize::z)),
    }
}

fn pieces(all: &mut Registry) {
    all.open::<Halves>();
    all.function(
        "halved",
        "cuts it along a plane. `.front` is what lies on the side that the plane faces, and `.back` the rest",
        ["solid", "plane"],
        |solid: Solid, plane: Plane| solid.halved(plane),
    );
    all.function(
        "split_by",
        "cuts it into the pieces inside and outside of every tool, each a solid of its own. Where tools overlap, their shared part is a piece too. For a part that is longer than the bed, `split` with seams adds pins or dovetails",
        ["solid", "tools"],
        |solid: Solid, tools: List<Solid>| solid.split_by(&tools.0).map(List),
    );
    all.function(
        "resized",
        "stretches it to a size along x, y or z, or along several of them. The others stay, or follow the first one with `in_proportion: true`. Holes and rounds stretch too, so this is for a part from a file in a wrong size. `stretched` makes a part longer and keeps its holes",
        ["solid", "!x", "!y", "!z", "!in_proportion"],
        |solid: Solid, x: Option<Length>, y: Option<Length>, z: Option<Length>, in_proportion: Option<bool>| {
            let Some(sizes) = new_sizes(x, y, z) else {
                let fault = Fault::new(FaultCode::BadCount, "resized", "it has no new size");
                return Err(fault.hint("name one of them at least, as in `resized(x: 80mm)?`"));
            };
            solid.resized(match in_proportion {
                Some(true) => sizes.in_proportion(),
                _ => sizes,
            })
        },
    );
    all.function(
        "roof",
        "raises a slope over every edge of a drawing until they meet, as on a hip roof. The drawing is the eaves on the ground, and `slope` the angle from level, from 1 to 89 degrees",
        ["drawing", "slope"],
        |drawing: Drawing, slope: Angle| drawing.roof(slope),
    );
}

fn additions(all: &mut Registry) {
    all.case::<DrillHead, _, _>(
        "Counterbore",
        "a flat step for the head of a cap screw",
        ["radius", "depth"],
        |radius: Length, depth: Length| DrillHead::Counterbore { radius, depth },
    );
    all.case::<DrillHead, _, _>(
        "Countersink",
        "a cone for a flat head screw, with its radius at the surface and its full angle, which is usually 90deg",
        ["radius", "angle"],
        |radius: Length, angle: Angle| DrillHead::Countersink { radius, angle },
    );
    all.function(
        "drill",
        "a round hole where a drill enters at `at` and moves along `way`, as in `plate.drill(at: (0mm, 0mm, 5mm), way: -Z, radius: 2.1mm)?`. It goes all the way through, or as deep as `depth` says. It also takes away what stands over its mouth on a slope or beside a wall",
        ["solid", "!at", "!way", "!radius", "!depth", "!head"],
        |solid: Solid,
         at: Point3,
         way: bloodcad::Direction,
         radius: Length,
         depth: Option<Length>,
         head: Option<DrillHead>| {
            let hole = match depth {
                Some(depth) => Drill::blind(at, way, radius, depth),
                None => Drill::through(at, way, radius),
            };
            solid.drill(match head {
                Some(head) => head.on(hole),
                None => hole,
            })
        },
    );
    all.function(
        "sketch_plane",
        "where the drawing of a `pocket` or a `boss` lies on a flat face: its origin is the middle of the face. On a level face x and y run like those of the part, and on a wall y points up",
        ["solid", "face"],
        |solid: Solid, face: FaceChoice| -> Result<Plane> {
            solid.sketch_plane(face.on(&solid)?)
        },
    );
    all.function(
        "pocket",
        "cuts a drawing into a flat face, so deep. The origin of the drawing goes to the middle of the face",
        ["solid", "face", "drawing", "!depth"],
        |solid: Solid, face: FaceChoice, drawing: Drawing, depth: Length| {
            solid.pocket(face.on(&solid)?, &drawing, depth)
        },
    );
    all.function(
        "boss",
        "raises a drawing from a flat face, so high. The origin of the drawing goes to the middle of the face",
        ["solid", "face", "drawing", "!height"],
        |solid: Solid, face: FaceChoice, drawing: Drawing, height: Length| {
            solid.boss(face.on(&solid)?, &drawing, height)
        },
    );
    all.function(
        "relief",
        "a block whose top runs through heights on a grid, such as a landscape. The rows go along y and what is in them along x. The bottom lies `base` below the lowest point",
        ["heights", "!width", "!depth", "!base"],
        |heights: Lists<Length>, width: Length, depth: Length, base: Length| {
            let rows: Vec<Vec<Length>> = heights.0.into_iter().map(|row| row.0).collect();
            Solid::relief(&rows, width, depth, base)
        },
    );
}

fn edits(all: &mut Registry) {
    all.function(
        "push_faces",
        "moves faces outward, or into the material for a distance below zero, and what is beside them follows: rounds, chamfers and countersinks keep their size. The wall of a hole or a pin gets another radius. `move_faces` keeps edges sharp instead and can move all other faces too",
        ["solid", "faces", "!distance"],
        |solid: Solid, faces: FaceChoice, distance: Length| {
            solid.push_faces(faces.on(&solid)?, distance)
        },
    );
    all.function(
        "move_feature",
        "moves a hole, slot, pocket, boss or post with its rounds and chamfers. `by` is the way from the old place to the new one. Along its own axis a boss gets longer, and a blind hole deeper",
        ["solid", "feature", "!by"],
        |solid: Solid, feature: Feature, by: Point3| solid.move_feature(&feature, by),
    );
    all.function(
        "resize_feature",
        "gives a round hole or boss another radius. Its place, depth, floor and head stay",
        ["solid", "feature", "!radius"],
        |solid: Solid, feature: Feature, radius: Length| solid.resize_feature(&feature, radius),
    );
    all.case::<EdgeFinish, _, _>("Sharp", "the faces meet in a line", [], || {
        EdgeFinish::Sharp
    });
    all.case::<EdgeFinish, _, _>(
        "Round",
        "a round of this radius",
        ["radius"],
        |radius: Length| EdgeFinish::Round(radius),
    );
    all.case::<EdgeFinish, _, _>(
        "Chamfer",
        "a chamfer that takes this much off both faces",
        ["size"],
        |size: Length| EdgeFinish::Chamfer(size),
    );
    all.function(
        "change_edge",
        "gives a round or a chamfer another shape, as in `part.change_edge(round, finish: .Chamfer(2mm))?`. For a hole with a countersink, that is the edge at its mouth",
        ["solid", "feature", "finish"],
        |solid: Solid, feature: Feature, finish: EdgeFinish| solid.change_edge(&feature, finish),
    );
}
