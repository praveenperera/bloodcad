//! Which way up a part prints best
//!
//! A model looks into the answers as into records of its own, so nothing here needs a kind of value

use std::rc::Rc;

use bloodcad::{
    Angle, Area, Bounds3, Direction, DirectionOptions, Length, Move, PrintDirection,
    PrintDirections, PrintGoal, Printer, Solid, Volume,
};

use crate::host::{Given, List, Open, Registry, Value};
use crate::kinds::{self, Code, Kind, Variant};
use crate::machine::{Flow, Machine};
use crate::place::record;
use crate::source::Span;
use crate::types::{Choice, Record, Type};

/// The goals in the order of their cases
const GOALS: [PrintGoal; 5] = [
    PrintGoal::LeastSupport,
    PrintGoal::FewestStarts,
    PrintGoal::AlongLayers,
    PrintGoal::MostContact,
    PrintGoal::Lowest,
];

/// The place of a goal in the list. It does not compile while a goal is missing here
fn place_of(goal: PrintGoal) -> usize {
    match goal {
        PrintGoal::LeastSupport => 0,
        PrintGoal::FewestStarts => 1,
        PrintGoal::AlongLayers => 2,
        PrintGoal::MostContact => 3,
        PrintGoal::Lowest => 4,
    }
}

impl Given for PrintGoal {
    type Held = Variant;

    fn ty() -> Type {
        // one declaration for each run, as equal types are the same declaration
        thread_local! {
            static CHOICE: Rc<Choice> = Rc::new(Choice {
                name: "PrintGoal".into(),
                cases: PrintGoal::PARTS
                    .iter()
                    .map(|(name, _)| Rc::new(Record::new((*name).into(), Vec::new())))
                    .collect(),
            });
        }
        Type::Enum(CHOICE.with(Rc::clone))
    }

    fn to_held(self, _: &mut Machine, _: Span) -> Flow<Variant> {
        Ok(Variant {
            tag: place_of(self),
            fields: kinds::Record::default(),
        })
    }
}

impl Value for PrintGoal {
    fn from_held(held: Variant, _: &mut Machine, _: Span) -> Flow<Self> {
        Ok(GOALS[held.tag])
    }
}

impl Open for PrintGoal {
    const PARTS: &'static [(&'static str, &'static str)] = &[
        ("LeastSupport", "the least room to fill with support"),
        (
            "FewestStarts",
            "the fewest places that start in the air between sides too steep to hang over",
        ),
        (
            "AlongLayers",
            "layers that lie along the `loads`. Without loads it decides nothing",
        ),
        ("MostContact", "the largest area on the bed"),
        ("Lowest", "the lowest part, which prints soonest"),
    ];
}

/// Records with their fields, the text of each, and how its value is read
macro_rules! records {
    ($($ty:ident { $($doc:literal $field:ident: $held:ty = $value:expr;)* })*) => {$(
        impl Given for $ty {
            type Held = kinds::Record;

            fn ty() -> Type {
                thread_local! {
                    static RECORD: Rc<Record> = Rc::new(Record::new(
                        stringify!($ty).into(),
                        vec![$((stringify!($field).into(), <$held as Given>::ty())),*],
                    ));
                }
                Type::Struct(RECORD.with(Rc::clone))
            }

            fn to_held(self, machine: &mut Machine, span: Span) -> Flow<kinds::Record> {
                let read = |own: &Self| ($(($value as fn(&Self) -> $held)(own),)*);
                let ($($field,)*) = read(&self);
                let fields = vec![$((
                    <$held as Given>::ty(),
                    Kind::any(Code::constant($field.to_held(machine, span)?)),
                )),*];
                record(fields).expect("each value has the kind of its type").run(machine)
            }
        }

        impl Open for $ty {
            const PARTS: &'static [(&'static str, &'static str)] =
                &[$((stringify!($field), $doc)),*];
        }
    )*};
}

records! {
    PrintDirection {
        "the direction of the part that points away from the bed" up: Direction = |own| own.up;
        "the move that lays the part on the bed, for `print:` of its part" lay: Move = |own| own.lay;
        "whether the part lies this way now" is_present: bool = |own| own.is_present;
        "whether the part fits the printer this way" fits: bool = |own| own.fits;
        "how far `lay` turns the part on the bed because it does not fit otherwise. `None` when it fits without that, or not at all"
            bed_turn: Option<Angle> = |own| own.bed_turn;
        "the area on the bed" contact: Area = |own| own.contact;
        "the area that hangs over, also of short bridges, which print without support" overhang: Area = |own| own.overhang;
        "the boxes around the places that hang over once the part lies on the bed, the largest first"
            places: List<Bounds3> = |own| List(own.places.clone());
        "the room below all that hangs over. A slicer fills only a part of it" support: Volume = |own| own.support;
        "the boxes around the places that start in the air between steep sides, the longest first. `support` leaves them out"
            starts: List<Bounds3> = |own| List(own.starts.clone());
        "the height of the part" height: Length = |own| own.height;
        "how far the center of gravity lies inside of the outline on the bed. Below zero it lies outside, and `None` means that nothing holds the part"
            margin: Option<Length> = |own| own.margin.in_mm().is_finite().then_some(own.margin);
        "how far the part can lean before it falls over. Below zero it falls at once" lean: Angle = |own| own.lean;
        "the angle between the layers and the worst of the `loads`. At 90deg it pulls them apart. `None` without loads"
            load_angle: Option<Angle> = |own| own.load_angle;
    }
    // `best` and `all` are the only whole ways in here, as a model can have no record with more than 100 values, and may
    // want two of these in one
    PrintDirections {
        "the way that won" best: PrintDirection = PrintDirections::best;
        "every way, the best one first" all: List<PrintDirection> = |own| List(every_way(own));
        "where in `all` the way stands in which the part lies now, as `ways.all[ways.present_at]`"
            present_at: usize = |own| every_way(own).iter().take_while(|way| !way.is_present).count();
        "whether it is clearly worth it to turn the part and print it as `best`. It is not when the part lies about as well now, or when no way is good"
            is_worth_a_turn: bool = |own| own.clearly_better().is_some();
        "why the first way won, in words, with the numbers that decided it" why: String = PrintDirections::why;
    }
}

/// Every way, with the present one among them
fn every_way(ways: &PrintDirections) -> Vec<PrintDirection> {
    let mut all = ways.all();
    if !all.iter().any(|way| way.is_present) {
        all.push(ways.present());
    }
    all
}

pub(super) fn register(all: &mut Registry) {
    all.open::<PrintGoal>();
    all.open::<PrintDirections>();
    all.open::<PrintDirection>();
    all.function(
        "print_directions",
        "compares ways to lay the part on the bed: as it lies now, on its large flat faces and on those of its convex hull. It has to fit the printer, to stand and to hold on, and then the `goals` count in their order. `loads` are the directions in which the part is pulled or bent apart, as it lies now. Faces that lie less than `overhang` from level need support, which is 40deg if it is not named, `least_contact` is 10mm2, `least_lean` is 5deg, and `margin` around the part is 0mm",
        ["solid", "printer", "!loads", "!goals", "!overhang", "!least_contact", "!least_lean", "!margin"],
        |solid: Solid,
         printer: Printer,
         loads: Option<List<Direction>>,
         goals: Option<List<PrintGoal>>,
         overhang: Option<Angle>,
         least_contact: Option<Area>,
         least_lean: Option<Angle>,
         margin: Option<Length>| {
            let usual = DirectionOptions::default();
            let options = DirectionOptions {
                loads: loads.map_or(usual.loads, |own| own.0),
                goals: goals.map_or(usual.goals, |own| own.0),
                overhang: overhang.unwrap_or(usual.overhang),
                least_contact: least_contact.unwrap_or(usual.least_contact),
                least_lean: least_lean.unwrap_or(usual.least_lean),
                margin: margin.unwrap_or(usual.margin),
            };
            solid.print_directions(&printer, &options)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_goal_has_the_place_of_its_case() {
        for (at, goal) in GOALS.into_iter().enumerate() {
            assert_eq!(place_of(goal), at);
            assert_eq!(PrintGoal::PARTS[at].0, format!("{goal:?}"));
        }
        assert_eq!(GOALS.len(), PrintGoal::PARTS.len());
    }
}
