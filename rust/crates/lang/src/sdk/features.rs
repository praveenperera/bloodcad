//! Holes, bosses, slots and the like of a solid

use bloodcad::{
    Angle, Bore, BoreEnd, BoreStep, Direction, Feature, FeatureKind, HoleEnd, Length, OutlineShape,
    Point3, ShaftFlat, Solid,
};

use super::{Describe, Description, combined_conditions, conditions};
use crate::host::{List, Opaque, Registry};

/// A description of features
pub type FeatureFinder = Description<bloodcad::FeatureFinder>;

impl Describe for FeatureFinder {
    fn describe(&self) -> String {
        self.finder.to_string()
    }
}

impl Describe for Feature {
    fn describe(&self) -> String {
        self.to_string()
    }
}

impl Describe for Bore {
    fn describe(&self) -> String {
        let what = if self.is_hollow() { "hole" } else { "shaft" };
        format!(
            "Bore({what}, {} steps, length: {:.3})",
            self.steps().len(),
            self.length()
        )
    }
}

impl Opaque for FeatureFinder {}
impl Opaque for Feature {}
impl Opaque for Bore {}

pub(super) fn register(all: &mut Registry) {
    descriptions(all);
    questions(all);
    all.open::<FeatureKind>();
    all.open::<HoleEnd>();
    all.open::<OutlineShape>();
    all.open::<BoreStep>();
    all.case::<BoreEnd, _, _>("Level", "at a right angle to the axis", [], || {
        BoreEnd::Level
    });
    all.case::<BoreEnd, _, _>("Sloped", "on a slope", [], || BoreEnd::Sloped);
    all.case::<BoreEnd, _, _>("Uneven", "somewhere else at each side", [], || {
        BoreEnd::Uneven
    });
    all.open::<ShaftFlat>();
}

fn descriptions(all: &mut Registry) {
    all.function("features", "a description of all holes, slots, pockets, bosses, posts, rounded edges and chamfers, to narrow down as in `features().holes().with_radius(2.1mm)`. All conditions have to hold", [], || FeatureFinder::all(bloodcad::features()));
    conditions! { all FeatureFinder:
        "round holes" holes();
        "slots with round ends" slots();
        "other holes with upright walls" pockets();
        "round pins" bosses();
        "other blocks on a flat face" posts();
        "rounded edges, inner ones too" rounds();
        "edges that were cut off, inner ones too" chamfers();
        "balls and parts of them" balls();
        "holes, slots and pockets that go through the part" through();
        "holes, slots and pockets with a floor" blind();
        "holes, bosses, rounds and balls of this radius, and slots of twice that width, up to 0.01 mm off" with_radius(radius: Length);
        "the one at a place, up to 0.01 mm off: the mouth of a hole, the foot of a boss, the center of a ball" at(place: Point3);
    }
    all.function(
        "along",
        "features whose axis runs along a direction or against it, exactly or up to an angle off",
        ["finder", "way", "up_to"],
        |own: FeatureFinder, way: Direction, up_to: Option<Angle>| {
            own.with((), move |own, ()| match up_to {
                Some(off) => own.along_up_to(way, off),
                None => own.along(way),
            })
        },
    );
    all.function(
        "within",
        "features whose place lies in a box between two opposite corners",
        ["finder", "a", "b"],
        |own: FeatureFinder, a: Point3, b: Point3| own.with((), move |own, ()| own.within(a, b)),
    )
    .in_order();
    combined_conditions! { all FeatureFinder "features" }
}

fn questions(all: &mut Registry) {
    all.function(
        "features",
        "a list of its holes, bosses and the like, or of those that fit a description, for a loop. It can be empty",
        ["solid", "finder"],
        |solid: Solid, finder: Option<FeatureFinder>| {
            let all = solid.topology()?;
            Ok(List(match finder {
                Some(finder) => all.find_features(&finder.finder)?,
                None => all.features(),
            }))
        },
    );
    all.function(
        "find_feature",
        "the only feature that fits a description. The fault names the nearest one if none fits",
        ["solid", "finder"],
        |solid: Solid, finder: FeatureFinder| solid.find_feature(&finder.finder),
    );
    all.function(
        "find_features",
        "all features that fit a description, at least one",
        ["solid", "finder"],
        |solid: Solid, finder: FeatureFinder| solid.find_features(&finder.finder).map(List),
    );
    all.function(
        "nearest_feature",
        "of the features that fit a description the one whose place is nearest to a point",
        ["solid", "finder", "to"],
        |solid: Solid, finder: FeatureFinder, to: Point3| {
            solid.topology()?.nearest_feature(&finder.finder, to)
        },
    );
    all.function(
        "flats_on",
        "the flat faces along a round shaft, which a hub has to follow",
        ["solid", "shaft"],
        |solid: Solid, shaft: Feature| solid.topology()?.flats_on(&shaft).map(List),
    );

    all.function(
        "kind",
        "what it is with its sizes, for a `match` with cases such as `.Hole(radius, depth, ..)`",
        ["feature"],
        |own: Feature| own.kind(),
    );
    all.function(
        "at",
        "the middle of the mouth of a hole or the foot of a boss, or the center of a ball",
        ["feature"],
        |own: Feature| own.at(),
    );
    all.function(
        "axis",
        "the way that a drill goes into a hole, or up a boss. A ball has none",
        ["feature"],
        |own: Feature| own.axis(),
    );
    all.function(
        "radius",
        "the radius of a hole, boss, round or ball, and half the width of a slot. Others have none",
        ["feature"],
        |own: Feature| own.radius(),
    );
    all.function(
        "goes_through",
        "whether a hole, slot or pocket leads through the part. Others have no answer",
        ["feature"],
        |own: Feature| own.goes_through(),
    );
    all.function("faces", "its walls with a flat floor or top, for a step that works on faces. The rounds beside them are features of their own", ["feature"], |own: Feature| own.faces());
    all.function(
        "bore",
        "the whole hole or shaft that it is a step of, with all its widths",
        ["feature"],
        |own: Feature| own.bore(),
    );
    all.function(
        "is_same",
        "whether both are the same feature of equal solids",
        ["feature", "other"],
        |own: Feature, other: Feature| own.is_same(&other),
    )
    .in_order();

    all.function(
        "axis",
        "from its first end, such as the mouth of a hole, to the other one",
        ["bore"],
        |own: Bore| own.axis(),
    );
    all.function(
        "is_hollow",
        "whether it is a hole and not a shaft",
        ["bore"],
        |own: Bore| own.is_hollow(),
    );
    all.function(
        "steps",
        "its widths in the order of the way along the axis",
        ["bore"],
        |own: Bore| List(own.steps()),
    );
    all.function(
        "ends",
        "how it ends at the start and at the end",
        ["bore"],
        |own: Bore| <(BoreEnd, BoreEnd)>::from(own.ends()),
    );
    all.function(
        "length",
        "the length of all its steps",
        ["bore"],
        |own: Bore| own.length(),
    );
    all.function(
        "around",
        "how much of the circle has a wall, for the step with the least",
        ["bore"],
        |own: Bore| own.around(),
    );
    all.function(
        "open_toward",
        "the way out of a hole that is open along its whole side",
        ["bore"],
        |own: Bore| own.open_toward(),
    );
    all.function(
        "core",
        "the radius of a round core that stands in a hole from one end to the other",
        ["bore"],
        |own: Bore| own.core(),
    );
    all.function(
        "slot",
        "the whole length of a slot and the way along it",
        ["bore"],
        |own: Bore| own.slot(),
    );
    all.function(
        "turned",
        "the same one told from its other end",
        ["bore"],
        |own: Bore| own.turned(),
    );
}
