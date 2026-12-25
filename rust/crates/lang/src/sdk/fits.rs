//! How two parts of a design go together

use bloodcad::{
    Direction, Fault, FaultCode, Fit, FitSide, Length, Part, PartFit, Point3, RestOptions, Result,
    Sides,
};

use super::{Describe, Gap, clearance, corner};
use crate::asks::{About, Sort};
use crate::host::Registry;

/// A part or one body of it, with the part, as a run follows each fit by the parts that it is about
#[derive(Clone)]
pub struct Side {
    part: Part,
    side: FitSide,
}

impl Side {
    fn body(part: Part, inside: Point3) -> Result<Self> {
        let side = part.body_at(inside)?;
        Ok(Self { part, side })
    }
}

impl From<Part> for Side {
    fn from(part: Part) -> Self {
        Self {
            side: FitSide::from(&part),
            part,
        }
    }
}

impl Describe for Side {
    fn describe(&self) -> String {
        let name = self.side.part();
        match self.side.inside() {
            Some(inside) => format!("FitSide({name}, body at {})", corner(inside)),
            None => format!("FitSide({name})"),
        }
    }
}

pub(super) fn register(all: &mut Registry) {
    all.widening(|part: Part| Side::from(part));
    all.function(
        "body_at",
        "one body of a part that prints in place, such as a leaf of a hinge, for a fit. The point is 0.001mm or deeper `inside` of it, where the part goes in the finished object",
        ["part", "inside"],
        |part: Part, inside: Point3| Side::body(part, inside),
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
        |first: Side,
         second: Side,
         gap: Gap,
         pulled: Option<Point3>,
         within: Option<Length>,
         round_hole: Option<bool>,
         along: Option<Direction>,
         around: Option<Direction>| {
            let fit = PartFit::clearance(&first.side, &second.side, gap.parse()?)?;
            let fit = pulled.map_or(Ok(fit.clone()), |by| fit.pulled(by))?;
            let fit = measured(fit, within, round_hole)?;
            let fit = fit.on_sides(sides(along, around)?)?;
            Ok(About::new(fit, Sort::Clearance, [&first.part, &second.part]))
        },
    )
    .in_order();
    all.function(
        "fit_of",
        "what a class of fit asks for, for a class that is an input: `press` for `.Press`, and a clearance with the second part `pulled` before the gap is measured for any other",
        ["first", "second", "class", "!pulled"],
        |first: Part, second: Part, class: Fit, pulled: Point3| {
            let sort = match class {
                Fit::Press => Sort::Press,
                _ => Sort::Clearance,
            };
            let fit = PartFit::of_class(&first, &second, class, pulled);
            fit.map(|fit| About::new(fit, sort, [&first, &second]))
        },
    )
    .in_order();
    all.function(
        "press",
        "parts that go together with force. They overlap by what the printer needs, or by an `overlap` above 0.02mm that no printer changes, as parts that only touch would pass below",
        ["first", "second", "overlap", "!within", "round_hole"],
        |first: Part,
         second: Part,
         overlap: Option<Length>,
         within: Option<Length>,
         round_hole: Option<bool>| {
            let fit = match overlap {
                Some(overlap) => PartFit::press_by(&first, &second, overlap)?,
                None => PartFit::press(&first, &second)?,
            };
            let fit = measured(fit, within, round_hole)?;
            Ok(About::new(fit, Sort::Press, [&first, &second]))
        },
    )
    .in_order();
    all.function(
        "rests_on",
        "the first part lies on the second one. Its weight pulls it `down`, which is -Z unless you say otherwise, and it may go that way by `within`, 0.05mm unless you say otherwise, before the two meet",
        ["upper", "lower", "!down", "!within"],
        |upper: Side, lower: Side, down: Option<Direction>, within: Option<Length>| {
            let usual = RestOptions::default();
            let options = RestOptions {
                down: down.unwrap_or(usual.down),
                within: within.unwrap_or(usual.within),
            };
            let fit = PartFit::rests_on_with(&upper.side, &lower.side, options)?;
            Ok(About::new(fit, Sort::RestsOn, [&upper.part, &lower.part]))
        },
    )
    .in_order();
}

/// The same with what a call says about how it is measured
fn measured(fit: PartFit, within: Option<Length>, round_hole: Option<bool>) -> Result<PartFit> {
    let fit = match within {
        Some(within) => fit.within(clearance(within)?)?,
        None => fit,
    };
    if round_hole == Some(true) {
        fit.in_round_hole()
    } else {
        Ok(fit)
    }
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
