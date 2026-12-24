//! Round bars between points, joined into frames and trusses

use bloodcad::{Bar, FrameBodies, FrameOptions, Length, Point3, Solid};

use super::{Describe, corner};
use crate::host::{List, Opaque, Registry};

impl Describe for Bar {
    fn describe(&self) -> String {
        format!(
            "Bar(from: {}, to: {}, radius: {})",
            corner(self.from),
            corner(self.to),
            self.radius
        )
    }
}

impl Opaque for Bar {}

pub(super) fn register(all: &mut Registry) {
    all.function(
        "bar",
        "a round bar whose middle line runs from one point to another, for a `frame`",
        ["from", "to", "!radius"],
        |from: Point3, to: Point3, radius: Length| Bar::new(from, to, radius),
    )
    .in_order();
    all.function(
        "solid",
        "the bar alone, with flat ends",
        ["bar"],
        |own: Bar| own.solid(),
    );
    all.function(
        "lean",
        "how far it leans from upright, from 0 to 90 degrees. It prints without supports up to the limit of the printer for overhangs, if its lower end stands on something",
        ["bar"],
        |own: Bar| own.lean(),
    );
    all.case::<FrameBodies, _, _>("One", "it has to hang together", [], || FrameBodies::One);
    all.case::<FrameBodies, _, _>(
        "Several",
        "any number, for example posts that a plate joins later",
        [],
        || FrameBodies::Several,
    );
    all.function(
        "frame",
        "joins round bars into one solid, with a ball around each point where they end. Bars that start or end at the same point meet there. `ball` is the radius of all balls, or a seventh more than the thickest bar. `trim` keeps only what lies inside of that solid, such as everything above the bed",
        ["bars", "!ball", "!trim", "!bodies"],
        |bars: List<Bar>, ball: Option<Length>, trim: Option<Solid>, bodies: Option<FrameBodies>| {
            let how = FrameOptions {
                ball,
                trim,
                bodies: bodies.unwrap_or_default(),
            };
            Solid::frame(&bars.0, &how)
        },
    );
}
