//! Tolerances of parts and printers, and what they add up to

use feruscad::{
    Angle, Axis, BoundMethod, Contributor, Direction, Fault, FaultCode, Fit, GeometricStack,
    Length, ManufacturingTolerance, Part, PartTolerance, PrintEffect, Printer, Requirement, Result,
    StackEvidence, StackLimits, StackReport, StackShare, StackTolerance, ToleranceChain,
    ToleranceOrigin, ToleranceStack,
};

use super::{Describe, counted};
use crate::asks::{About, Sort};
use crate::host::{List, Registry};

/// How far something may be off. A step that takes it tells what is wrong with it
#[derive(Clone, Debug)]
pub struct Tolerance(Result<StackTolerance>);

impl Tolerance {
    fn of_part(own: Result<PartTolerance>) -> Self {
        Self(own.map(StackTolerance::from))
    }
}

/// Between which lengths a stack has to stay. A step that takes them tells what is wrong with them
#[derive(Clone, Debug)]
pub struct Limits(Result<StackLimits>);

/// One length of a chain, with the part that it is about
#[derive(Clone, Debug)]
pub struct Link {
    own: Contributor,
    part: Option<Part>,
}

/// Lengths that add up, with the parts that they are about
#[derive(Clone, Debug)]
pub struct Chain {
    own: ToleranceChain,
    parts: Vec<Part>,
}

/// A tolerance of one part, under a name
#[derive(Clone, Debug)]
pub struct Loose {
    name: String,
    part: Part,
    tolerance: Tolerance,
}

/// A length between two parts, with both of them
#[derive(Clone, Debug)]
pub struct Stack {
    own: GeometricStack,
    parts: [Part; 2],
}

impl Stack {
    fn new(
        own: GeometricStack,
        parts: [Part; 2],
        tolerances: List<Loose>,
        samples: Option<i64>,
        seed: Option<i64>,
    ) -> Result<Self> {
        let mut own = own;
        for Loose {
            name,
            part,
            tolerance,
        } in tolerances.0
        {
            own = own.tolerance(&name, &part, tolerance.0?)?;
        }
        if samples.is_some() || seed.is_some() {
            let count =
                samples.map_or(Ok(GeometricStack::SAMPLES), |own| counted("samples", own))?;
            let seed = u32::try_from(seed.unwrap_or(0)).map_err(|_| {
                let reason = "it goes from 0 to 4294967295";
                Fault::new(FaultCode::OutOfRange, "seed", reason)
            })?;
            own = own.samples(count, seed)?;
        }
        // here the fault is about the call that lacks tolerances, and not about one that takes the stack
        own.check()?;
        Ok(Self { own, parts })
    }
}

impl Describe for Tolerance {
    fn describe(&self) -> String {
        match &self.0 {
            Ok(own) => format!("Tolerance({own})"),
            Err(fault) => format!("Tolerance({fault})"),
        }
    }
}

impl Describe for Limits {
    fn describe(&self) -> String {
        match &self.0 {
            Ok(own) => format!("StackLimits({own:?})"),
            Err(fault) => format!("StackLimits({fault})"),
        }
    }
}

impl Describe for Link {
    fn describe(&self) -> String {
        format!("ToleranceContributor({})", self.own.name())
    }
}

impl Describe for Chain {
    fn describe(&self) -> String {
        format!("ToleranceChain({})", self.own.name())
    }
}

impl Describe for Loose {
    fn describe(&self) -> String {
        format!("PartTolerance({} of {})", self.name, self.part.name())
    }
}

impl Describe for Stack {
    fn describe(&self) -> String {
        let [first, second] = self.parts.each_ref().map(Part::name);
        format!("GeometricStack({}, {first} and {second})", self.own.name())
    }
}

pub(super) fn register(all: &mut Registry) {
    all.open::<StackReport>();
    all.open::<StackEvidence>();
    all.open::<StackShare>();
    all.open::<ToleranceOrigin>();
    methods(all);
    tolerances(all);
    limits(all);
    chains(all);
    solids(all);
}

fn methods(all: &mut Registry) {
    all.case::<BoundMethod, _, _>(
        "IntervalSum",
        "the ends of every tolerance were added up",
        [],
        || BoundMethod::IntervalSum,
    );
    all.case::<BoundMethod, _, _>(
        "TriangleInequality",
        "no distance changes by more than the points of both parts move",
        [],
        || BoundMethod::TriangleInequality,
    );
    all.case::<BoundMethod, _, _>(
        "SeparatingPlane",
        "a plane keeps the parts apart, and only what moves toward it counts",
        [],
        || BoundMethod::SeparatingPlane,
    );
}

fn tolerances(all: &mut Registry) {
    all.widening(|by: Length| Tolerance::of_part(PartTolerance::bilateral(by)));
    all.case::<Tolerance, _, _>(
        "Bilateral",
        "the size is off by up to this much either way, for each surface of a solid. A plain length says the same",
        ["by"],
        |by: Length| Tolerance::of_part(PartTolerance::bilateral(by)),
    );
    all.case::<Tolerance, _, _>(
        "Unilateral",
        "the size is up to `plus` larger or `minus` smaller, for each surface of a solid. Both are zero or above",
        ["!plus", "!minus"],
        |plus: Length, minus: Length| {
            Tolerance::of_part(PartTolerance::unilateral(plus, minus))
        },
    );
    all.case::<Tolerance, _, _>(
        "Hole",
        "the diameter of a hole is up to `plus` wider or `minus` narrower, so its wall moves by half of that",
        ["!plus", "!minus"],
        |plus: Length, minus: Length| Tolerance::of_part(PartTolerance::hole(plus, minus)),
    );
    all.case::<Tolerance, _, _>(
        "Shaft",
        "the diameter of a shaft is up to `plus` thicker or `minus` thinner, so its wall moves by half of that",
        ["!plus", "!minus"],
        |plus: Length, minus: Length| Tolerance::of_part(PartTolerance::shaft(plus, minus)),
    );
    all.case::<Tolerance, _, _>(
        "Shifted",
        "the part sits up to `plus` farther `along` a direction, or `minus` back",
        ["!along", "!plus", "!minus"],
        |along: Direction, plus: Length, minus: Length| {
            Tolerance::of_part(PartTolerance::shift(along, plus, minus))
        },
    );
    all.case::<Tolerance, _, _>(
        "Position",
        "the part sits anywhere in a circle of this radius `around` a direction, as a true position allows. That is half of the diameter that a drawing names",
        ["radius", "!around"],
        |radius: Length, around: Direction| {
            Tolerance::of_part(PartTolerance::position(radius, around))
        },
    );
    all.case::<Tolerance, _, _>(
        "Angular",
        "the part leans by up to this angle either way `around` an axis",
        ["angle", "!around"],
        |angle: Angle, around: Axis| Tolerance::of_part(PartTolerance::angular(around, angle)),
    );
    all.case::<PrintEffect, _, _>(
        "Outline",
        "a wall lies beside its place, across the bed",
        [],
        || PrintEffect::Outline,
    );
    all.case::<PrintEffect, _, _>(
        "Layers",
        "a height is off, along the way it prints",
        [],
        || PrintEffect::Layers,
    );
    all.case::<PrintEffect, _, _>("Hole", "a round hole comes out narrower", [], || {
        PrintEffect::Hole
    });
    all.case::<PrintEffect, _, _>(
        "FirstLayer",
        "the first layer spreads over its outline",
        [],
        || PrintEffect::FirstLayer,
    );
    all.function(
        "printer_tolerance",
        "how far the printer puts a size off, from its profile. The report says which numbers nobody measured",
        ["printer", "effect"],
        |printer: Printer, effect: PrintEffect| {
            Tolerance(Ok(ManufacturingTolerance::of(effect, &printer).into()))
        },
    )
    .with_printer();
    all.function(
        "manufacturing_tolerance",
        "the same with numbers of your own, up to `plus` more material or `minus` less, whatever the printer is. For `.Hole` it is a wider or narrower diameter",
        ["effect", "!plus", "!minus"],
        |effect: PrintEffect, plus: Length, minus: Length| {
            ManufacturingTolerance::given(effect, plus, minus).map(|own| Tolerance(Ok(own.into())))
        },
    );
}

fn limits(all: &mut Registry) {
    all.case::<Limits, _, _>(
        "AtLeast",
        "never less than this",
        ["least"],
        |least: Length| Limits(StackLimits::at_least(least)),
    );
    all.case::<Limits, _, _>(
        "AtMost",
        "never more than this",
        ["most"],
        |most: Length| Limits(StackLimits::at_most(most)),
    );
    all.case::<Limits, _, _>(
        "Between",
        "never less than the first and never more than the second",
        ["least", "most"],
        |least: Length, most: Length| Limits(StackLimits::between(least, most)),
    );
    all.case::<Limits, _, _>(
        "Fit",
        "the gap stays in a class of fit, as the printer has it: closer to its gap than to that of the next class. A `clearance_stack` takes no `.Press`, as parts that overlap have no gap",
        ["class"],
        |class: Fit| Limits(Ok(class.into())),
    );
}

fn chains(all: &mut Registry) {
    all.function(
        "tolerance_contributor",
        "one length of a `tolerance_chain` with how far it may be off. It runs `along` a direction, x unless you say otherwise, and counts `times` that often. For a size that takes away, give it as it is with `times: -1`, which turns its tolerance around too. A length below zero runs backward and leaves its tolerance as it is. `of` names the part that it is about",
        ["name", "nominal", "tolerance", "!of", "!along", "!times"],
        |name: String,
         nominal: Length,
         tolerance: Tolerance,
         of: Option<Part>,
         along: Option<Direction>,
         times: Option<f64>| {
            let mut own = Contributor::new(&name, nominal, tolerance.0?)?;
            if let Some(part) = &of {
                own = own.of(part);
            }
            if let Some(along) = along {
                own = own.along(along);
            }
            if let Some(times) = times {
                own = own.times(times)?;
            }
            Ok::<_, Fault>(Link { own, part: of })
        },
    )
    .in_order();
    all.function(
        "tolerance_chain",
        "lengths that add up to one, such as a gap, measured `along` a direction, x unless you say otherwise",
        ["name", "contributors", "!along"],
        |name: String, contributors: List<Link>, along: Option<Direction>| {
            let (links, parts): (Vec<_>, Vec<_>) = contributors
                .0
                .into_iter()
                .map(|link| (link.own, link.part))
                .unzip();
            let own = ToleranceChain::new(&name, links)?;
            let own = match along {
                Some(along) => own.measured_along(along),
                None => own,
            };
            // each part once, however many lengths are about it
            let mut named: Vec<Part> = Vec::new();
            for part in parts.into_iter().flatten() {
                if !named.iter().any(|own| own.name() == part.name()) {
                    named.push(part);
                }
            }
            Ok::<_, Fault>(Chain { own, parts: named })
        },
    );
    all.function(
        "tolerance_stack",
        "a chain stays within its limits, whatever its tolerances do. A design proves it from the ends of all of them, or fails with the combination that breaks it",
        ["chain", "limits"],
        |chain: Chain, limits: Limits| {
            let stack = ToleranceStack::of_chain(chain.own, limits.0?);
            Ok::<_, Fault>(about(stack, &chain.parts))
        },
    );
    all.function(
        "check_tolerance_stack",
        "what a chain adds up to, for a model that chooses by it. Only `tolerance_stack` in a design makes sure that it holds",
        ["printer", "chain", "limits"],
        |printer: Printer, chain: Chain, limits: Limits| {
            ToleranceStack::of_chain(chain.own, limits.0?).judged(&chain.parts, &printer)
        },
    )
    .with_printer();
}

fn solids(all: &mut Registry) {
    all.function(
        "part_tolerance",
        "how far one of the two parts of a stack may be off, under a name for the report",
        ["name", "part", "tolerance"],
        |name: String, part: Part, tolerance: Tolerance| Loose {
            name,
            part,
            tolerance,
        },
    );
    all.function(
        "clearance_stack",
        "the gap between two parts over all of their `tolerances`, where they are closest. `.Fit(.Sliding)` as its limits asks that the gap stays in that class. `samples` and `seed` pick the combinations to try where a proof is not possible",
        [
            "name",
            "first",
            "second",
            "limits",
            "!tolerances",
            "!samples",
            "!seed",
        ],
        |name: String,
         first: Part,
         second: Part,
         limits: Limits,
         tolerances: List<Loose>,
         samples: Option<i64>,
         seed: Option<i64>| {
            let own = GeometricStack::clearance(&name, &first, &second, limits.0?)?;
            Stack::new(own, [first, second], tolerances, samples, seed)
        },
    )
    .in_order();
    all.function(
        "coaxial_stack",
        "how far the round face of the second part around its axis can get from the `axis` of the first part, at most `most`. Its axis is the same one, or `second_axis`",
        [
            "name",
            "first",
            "second",
            "!axis",
            "!second_axis",
            "!most",
            "!tolerances",
            "!samples",
            "!seed",
        ],
        |name: String,
         first: Part,
         second: Part,
         axis: Axis,
         second_axis: Option<Axis>,
         most: Length,
         tolerances: List<Loose>,
         samples: Option<i64>,
         seed: Option<i64>| {
            let other = second_axis.unwrap_or(axis);
            let own = GeometricStack::coaxial(&name, (&first, axis), (&second, other), most)?;
            Stack::new(own, [first, second], tolerances, samples, seed)
        },
    )
    .in_order();
    all.function(
        "step_stack",
        "how much farther the second part reaches `along` a direction than the first one, such as the step between two tops. It is below zero where the second one ends first",
        [
            "name",
            "first",
            "second",
            "limits",
            "!along",
            "!tolerances",
            "!samples",
            "!seed",
        ],
        |name: String,
         first: Part,
         second: Part,
         limits: Limits,
         along: Direction,
         tolerances: List<Loose>,
         samples: Option<i64>,
         seed: Option<i64>| {
            let own = GeometricStack::step(&name, &first, &second, along, limits.0?)?;
            Stack::new(own, [first, second], tolerances, samples, seed)
        },
    )
    .in_order();
    all.function(
        "tolerance_stack",
        "a length between two parts stays within its limits, whatever their tolerances do. It holds only with a proof, and combinations that were tried never pass for one",
        ["stack"],
        |stack: Stack| about(stack.own.into(), &stack.parts),
    );
    all.function(
        "check_tolerance_stack",
        "what is known about a length between two parts, for a model that chooses by it",
        ["printer", "stack"],
        |printer: Printer, stack: Stack| {
            ToleranceStack::from(stack.own).judged(&stack.parts, &printer)
        },
    )
    .with_printer();
}

fn about(stack: ToleranceStack, parts: &[Part]) -> About<Requirement> {
    About::of_all(stack.into(), Sort::ToleranceStack, parts)
}
