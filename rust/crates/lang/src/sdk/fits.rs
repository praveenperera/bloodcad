//! How two parts of a design go together

use bloodcad::{
    Direction, Fault, FaultCode, Fit, FitSide, Length, Part, PartFit, Point3, Result, Sides,
};

use super::{Describe, Gap, clearance, corner};
use crate::host::{Opaque, Registry};

impl Describe for FitSide {
    fn describe(&self) -> String {
        match self.inside() {
            Some(inside) => format!("FitSide({}, body at {})", self.part(), corner(inside)),
            None => format!("FitSide({})", self.part()),
        }
    }
}

impl Opaque for FitSide {}

pub(super) fn register(all: &mut Registry) {
    all.widening(|part: Part| FitSide::from(&part));
    all.function(
        "body_at",
        "one body of a part that prints in place, such as a leaf of a hinge, for a fit. The point is 0.001mm or deeper `inside` of it, where the part goes in the finished object",
        ["part", "inside"],
        |part: Part, inside: Point3| part.body_at(inside),
    );
    all.function(
        "clearance",
        "a gap between two parts: a class, or a length above 0.02mm, as parts that touch would pass below. `pulled` moves the second part before the gap is measured. It is measured where the two are closest, and with `along: X` also on the way that the second part has to the left and right, or with `around: Z` on the four ways to the sides",
        [
            "first",
            "second",
            "gap",
            "!pulled",
            "!within",
            "round_hole",
            "!along",
            "!around",
        ],
        |first: FitSide,
         second: FitSide,
         gap: Gap,
         pulled: Option<Point3>,
         within: Option<Length>,
         round_hole: Option<bool>,
         along: Option<Direction>,
         around: Option<Direction>| {
            let fit = PartFit::clearance(first, second, gap.parse()?)?;
            let fit = pulled.map_or(Ok(fit.clone()), |by| fit.pulled(by))?;
            let fit = match within {
                Some(within) => fit.within(clearance(within)?)?,
                None => fit,
            };
            let fit = if round_hole == Some(true) {
                fit.in_round_hole()?
            } else {
                fit
            };
            fit.on_sides(sides(along, around)?)
        },
    );
    all.function(
        "fit_of",
        "what a class of fit asks for, for a class that is an input: `press` for `.Press`, and a clearance with the second part `pulled` before the gap is measured for any other",
        ["first", "second", "class", "!pulled"],
        |first: Part, second: Part, class: Fit, pulled: Point3| {
            PartFit::of_class(&first, &second, class, pulled)
        },
    );
    all.function(
        "press",
        "parts that go together with force",
        ["first", "second"],
        |first: Part, second: Part| PartFit::press(&first, &second),
    );
    all.function(
        "rests_on",
        "the first part lies on the second one",
        ["upper", "lower"],
        |upper: FitSide, lower: FitSide| PartFit::rests_on(upper, lower),
    );
}

/// The sides where a call asks for the gap
fn sides(along: Option<Direction>, around: Option<Direction>) -> Result<Sides> {
    match (along, around) {
        (None, None) => Ok(Sides::Closest),
        (Some(way), None) => Ok(Sides::Along(way)),
        (None, Some(axis)) => Ok(Sides::Around(axis)),
        (Some(_), Some(_)) => Err(Fault::new(
            FaultCode::BadOptions,
            "clearance",
            "it is measured `along` one direction or `around` one, and not both",
        )
        .hint("take a second clearance for the other one")),
    }
}
