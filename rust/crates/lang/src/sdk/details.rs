//! Drawings on faces, unrolled faces, and where a solid balances

use feruscad::{
    Axis, Balance, Density, Dimension, Direction, Drawing, Length, Loop, MainBox, Path, Plane,
    Point2, Point3, Projected, Projection, Quantity, Skin, Solid, Unrolled,
};

use super::Describe;
use crate::host::{Given, List, Registry};
use crate::machine::{Flow, Machine, Real};
use crate::source::Span;
use crate::types::Type;

impl Describe for Skin {
    fn describe(&self) -> String {
        "Skin".into()
    }
}

impl Describe for Unrolled {
    fn describe(&self) -> String {
        format!("Unrolled({})", self.outline().describe())
    }
}

impl Describe for Balance {
    fn describe(&self) -> String {
        format!(
            "Balance(mass: {:.3}, center: {})",
            self.mass(),
            super::corner(self.center())
        )
    }
}

/// A mass times an area, which has no type of its own in the SDK
struct Inertia(Quantity);

impl Given for Inertia {
    type Held = Real;

    fn ty() -> Type {
        let ty = Dimension::MASS.times(Dimension::AREA);
        Type::Quantity(ty.expect("a mass times an area has small powers"))
    }

    fn to_held(self, _: &mut Machine, span: Span) -> Flow<Real> {
        Real::new(self.0.value, span)
    }
}

/// A drawing falls along the normal of a plane, and may get so many times as long
pub(super) fn projection(from: Plane, stretch: Option<f64>) -> feruscad::Result<Projection> {
    let usual = Projection::from(from);
    stretch.map_or(Ok(usual), |most| usual.with_stretch(most))
}

pub(super) fn register(all: &mut Registry) {
    drawings_on_faces(all);
    lines_on_faces(all);
    unrolled(all);
    weight(all);
}

fn drawings_on_faces(all: &mut Registry) {
    all.function("skin_at", "the place on a face where a drawing lies, for `raised`, `engraved` and `pierced`. The y of the drawing points toward `up`. It works on flat faces, cylinders, cones, balls, rings and the sides of a vase, from outside and in a hole", ["solid", "!at", "!up"], |solid: Solid, at: Point3, up: Direction| solid.skin_at(at, up));
    all.function(
        "raised",
        "a drawing that stands out from a face, everywhere by the same height. All areas go into one call",
        ["solid", "drawing", "on", "height"],
        |solid: Solid, drawing: Drawing, on: Skin, height: Length| {
            solid.raised(&drawing, &on, height)
        },
    );
    all.function(
        "engraved",
        "a drawing that goes into a face, everywhere by the same depth. The floor has to stay whole",
        ["solid", "drawing", "on", "depth"],
        |solid: Solid, drawing: Drawing, on: Skin, depth: Length| {
            solid.engraved(&drawing, &on, depth)
        },
    );
    all.function(
        "pierced",
        "a drawing cut through the wall below a face, into the first space behind it",
        ["solid", "drawing", "on"],
        |solid: Solid, drawing: Drawing, on: Skin| solid.pierced(&drawing, &on),
    );
    all.function(
        "raised_along",
        "a drawing that falls from a plane onto a part of any shape and stands out from it. The height is along the fall. `stretch` allows a surface that leans more than 1.25",
        ["solid", "drawing", "from", "height", "stretch"],
        |solid: Solid, drawing: Drawing, from: Plane, height: Length, stretch: Option<f64>| {
            solid.raised_along(&drawing, projection(from, stretch)?, height)
        },
    );
    all.function(
        "engraved_along",
        "a drawing that falls from a plane onto a part of any shape and goes into it. The depth is along the fall",
        ["solid", "drawing", "from", "depth", "stretch"],
        |solid: Solid, drawing: Drawing, from: Plane, depth: Length, stretch: Option<f64>| {
            solid.engraved_along(&drawing, projection(from, stretch)?, depth)
        },
    );
    all.open::<Projected>();
    all.function(
        "place",
        "the place on the part for a point of the drawing, at a height over the surface",
        ["skin", "at", "height"],
        |skin: Skin, at: Point2, height: Length| skin.place(at, height),
    );
    all.function(
        "point",
        "the point of the drawing for a place, straight under it on the surface",
        ["skin", "place"],
        |skin: Skin, place: Point3| skin.point(place),
    );
    all.function(
        "turn_length",
        "how long a drawing around the whole part may be. A flat face and a ball have none",
        ["skin"],
        |skin: Skin| skin.turn_length(),
    );
}

fn lines_on_faces(all: &mut Registry) {
    all.function(
        "on_skin",
        "lays it on a face, where it bends as a drawing does, as in `circle(radius: 1mm)?.sweep(path((0mm, 0mm))?.line((130mm, 8mm))?.on_skin(skin)?)?`. A slanted line on a cylinder becomes a screw line, and may go around several times",
        ["path", "skin"],
        |path: Path, skin: Skin| path.on_skin(&skin),
    );
    all.function(
        "on_skin",
        "lays it on a face as a closed wire, where it bends as a drawing does",
        ["outline", "skin"],
        |outline: Loop, skin: Skin| outline.on_skin(&skin),
    );
    all.function(
        "bend",
        "the `bend` for `font.draw` that keeps a line of text level around a cone, where a straight line climbs away from the edge of the part. Other faces have none, and neither has a cone on which the text does not stand upright",
        ["skin"],
        |skin: Skin| skin.bend(),
    );
}

fn unrolled(all: &mut Registry) {
    all.function("unrolled_at", "the outer edge of a flat, cylindrical or conical face as a drawing with true lengths. The place becomes the origin, and y points toward `up`", ["solid", "!at", "!up"], |solid: Solid, at: Point3, up: Direction| solid.unrolled_at(at, up));
    all.function(
        "outline",
        "the outer edge of the face",
        ["unrolled"],
        |own: Unrolled| own.outline().clone(),
    );
    all.function(
        "skin",
        "the place that was asked for, to lay a changed outline back onto the part",
        ["unrolled"],
        |own: Unrolled| own.skin(),
    );
    all.function(
        "fitted",
        "stretches a drawing so that the square from (0, 0) to 1 by 1 mm covers the box around the outline",
        ["unrolled", "drawing"],
        |own: Unrolled, drawing: Drawing| own.fitted(&drawing),
    );
}

fn weight(all: &mut Registry) {
    all.function(
        "balance",
        "what it weighs without hollows in the print, and where it balances",
        ["solid", "density"],
        |solid: Solid, density: Density| solid.balance(density),
    );
    all.function(
        "balance_of",
        "several things as one, such as parts of two materials",
        ["all"],
        |all: List<Balance>| Balance::together(&all.0),
    );
    all.function("mass", "what it weighs", ["balance"], |own: Balance| {
        own.mass()
    });
    all.function(
        "center",
        "the point where it balances",
        ["balance"],
        |own: Balance| own.center(),
    );
    all.function(
        "inertia_around",
        "how it resists a turn around an axis: its moment of inertia, a mass times an area",
        ["balance", "axis"],
        |own: Balance, axis: Axis| Inertia(own.inertia_around(axis)),
    );
    all.function(
        "main_box",
        "the box along the main axes of a solid, which fits a long part that lies at an angle",
        ["solid"],
        |solid: Solid| solid.main_box(),
    );
    all.open::<MainBox>();
    all.function(
        "nearest_to",
        "the place of its surface that is nearest to a point",
        ["solid", "point"],
        |solid: Solid, point: Point3| solid.nearest_to(point),
    );
}
