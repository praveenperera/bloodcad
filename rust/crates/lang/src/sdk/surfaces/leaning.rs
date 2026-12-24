//! Lofts from drawing to drawing, prisms that twist or lean, and leaning walls of holes and molds

use bloodcad::{
    Angle, Drawing, ExtrudeOptions, Length, LoftCourse, LoftOptions, Loop, Plane, Point3,
    PunchOptions, Result, Solid,
};

use crate::host::{List, Registry, Value};
use crate::kinds::Record;
use crate::machine::{Flow, Machine};
use crate::sdk::FaceChoice;
use crate::source::Span;

/// Two values that a model writes in brackets
impl<A: Value, B: Value> Value for (A, B) {
    fn from_held(held: Record, machine: &mut Machine, span: Span) -> Flow<Self> {
        read!(&held, machine, span, a: A, b: B);
        Ok((a, b))
    }
}

choices! {
    LoftCourse {
        "straight from drawing to drawing" Ruled() [Self::Ruled];
        "on smooth curves through all of them. Between two drawings of one size such a wall swells, and one that leaves the range of the drawings by more than `bulge` is refused"
            Smooth(bulge: Length) [Self::Smooth { bulge }];
    }
}

pub(super) fn register(all: &mut Registry) {
    lofts(all);
    prisms(all);
    walls(all);
}

fn lofts(all: &mut Registry) {
    all.open::<LoftCourse>();
    all.widening(|(outline, plane): (Loop, Plane)| (Drawing::from(outline), plane));
    all.function(
        "solid_loft",
        "the solid through drawings on planes, as in `solid_loft([(foot, GROUND), (neck, top)])?`. The walls are straight, unless `course` is `.Smooth(0.5mm)`. All drawings need as many areas and holes. A tip before the first or after the last drawing closes it in a point. `loft` goes through outlines without holes, and can tell how the walls begin and end",
        ["sections", "!course", "!start_point", "!end_point"],
        |sections: List<(Drawing, Plane)>, course: Option<LoftCourse>, start_point: Option<Point3>, end_point: Option<Point3>| {
            let how = LoftOptions { course: course.unwrap_or_default(), start_point, end_point };
            Solid::loft(&sections.0, &how)
        },
    );
}

fn prisms(all: &mut Registry) {
    all.function(
        "extrude_shaped",
        "a solid up to a height that changes on the way. `twist` turns it over the whole height, `end_scale` is the size of the end compared with the start, reached slowly at both ends if it `is_eased`, and `taper` leans every wall into the material. `back` is a length on the other side of the plane, where all of that starts. The plane is the ground, unless `on` names another",
        ["drawing", "height", "on", "!twist", "!end_scale", "!is_eased", "!taper", "!back"],
        |drawing: Drawing, height: Length, on: Option<Plane>, twist: Option<Angle>, end_scale: Option<f64>, is_eased: Option<bool>, taper: Option<Angle>, back: Option<Length>| {
            let usual = ExtrudeOptions::default();
            let how = ExtrudeOptions {
                twist: twist.unwrap_or(usual.twist),
                end_scale: end_scale.unwrap_or(usual.end_scale),
                is_eased: is_eased.unwrap_or(usual.is_eased),
                taper: taper.unwrap_or(usual.taper),
                back: back.unwrap_or(usual.back),
            };
            drawing.extrude_shaped(on.unwrap_or_else(Plane::ground), height, &how)
        },
    );
}

fn walls(all: &mut Registry) {
    all.function(
        "punch",
        "cuts a drawing into the solid, from a plane against the side that the plane faces, as deep as `depth` or all the way through without it. The material in front of the plane stays. The hole gets narrower on the way down by the angle `draft`, or wider for a negative one, as a dovetail needs",
        ["solid", "drawing", "!on", "!depth", "!draft"],
        |solid: Solid, drawing: Drawing, on: Plane, depth: Option<Length>, draft: Option<Angle>| {
            let usual = PunchOptions::default();
            let how = PunchOptions { depth, draft: draft.unwrap_or(usual.draft) };
            solid.punch(&drawing, on, &how)
        },
    );
    all.function(
        "draft",
        "tilts faces for a mold, around the line where each of them meets the plane `neutral`. That plane faces the way in which the mold opens, and a positive angle makes the part narrower in that direction. The faces keep their names",
        ["solid", "faces", "!neutral", "angle"],
        |solid: Solid, faces: FaceChoice, neutral: Plane, angle: Angle| -> Result<Solid> {
            solid.draft(faces.on(&solid)?, neutral, angle)
        },
    );
}
