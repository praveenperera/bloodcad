//! Parts that go together, placed against each other by mates

use bloodcad::{
    Angle, Assembly, Axis, Edge, Face, Length, Mate, Mated, Move, Part, Plane, Point3, Seat,
};

use super::Describe;
use crate::host::{List, Opaque, Registry};

/// A part or a group of an assembly, by its name
#[derive(Clone, Debug)]
pub struct Member(String);

/// Two of them that may come closer to each other than the others
#[derive(Clone, Debug)]
pub struct MemberPair([Member; 2]);

impl Describe for Member {
    fn describe(&self) -> String {
        format!("Member({:?})", self.0)
    }
}

impl Describe for MemberPair {
    fn describe(&self) -> String {
        let [first, second] = &self.0;
        format!("MemberPair({:?}, {:?})", first.0, second.0)
    }
}

impl Describe for Assembly {
    fn describe(&self) -> String {
        match self.parts() {
            Ok(parts) => {
                let names: Vec<&str> = parts.iter().map(|part| part.name().as_str()).collect();
                format!("Assembly({})", names.join(", "))
            }
            Err(_) => "Assembly".into(),
        }
    }
}

impl Describe for Mated {
    fn describe(&self) -> String {
        format!(
            "Mated({}, freedom: {})",
            self.assembly().describe(),
            self.freedom()
        )
    }
}

impl Describe for Seat {
    fn describe(&self) -> String {
        format!("{self:?}")
    }
}

impl Describe for Mate {
    fn describe(&self) -> String {
        format!("{self:?}")
    }
}

impl Opaque for Member {}
impl Opaque for MemberPair {}
impl Opaque for Assembly {}
impl Opaque for Mated {}
impl Opaque for Seat {}
impl Opaque for Mate {}

pub(super) fn register(all: &mut Registry) {
    groups(all);
    seats(all);
    mates(all);
}

fn groups(all: &mut Registry) {
    all.function(
        "assembly",
        "parts in their places in the finished object, and `groups` of others that move as one. `place` moves all of it. Mates find places with `mated`, and `parts` gives the parts for a design",
        ["name", "parts", "groups", "place"],
        |name: String, parts: List<Part>, groups: Option<List<Assembly>>, place: Option<Move>| {
            let mut whole = Assembly::group(&name)?;
            for part in &parts.0 {
                whole = whole.with(Assembly::of(part)?)?;
            }
            for group in groups.into_iter().flat_map(|groups| groups.0) {
                whole = whole.with(group)?;
            }
            match place {
                Some(place) => whole.with_place(place),
                None => Ok(whole),
            }
        },
    );
    all.function(
        "parts",
        "its parts, each in its place in the finished object",
        ["assembly"],
        |assembly: Assembly| assembly.parts().map(List),
    );
    all.function(
        "place_of",
        "where a part or a group is in the finished object",
        ["assembly", "of"],
        |assembly: Assembly, of: Member| assembly.place_of(&of.0),
    );
    all.function(
        "mated",
        "puts every part where the mates want it. What is in `held` stays, and so does all that no mate moves. Where several places are right, a part ends near the `place` that it has",
        ["assembly", "mates", "held"],
        |assembly: Assembly, mates: List<Mate>, held: Option<List<Member>>| {
            let held = held.map_or(Vec::new(), |held| held.0);
            let held: Vec<&str> = held.iter().map(|own| own.0.as_str()).collect();
            assembly.mated(&held, &mates.0)
        },
    );
    all.function(
        "check_clearance",
        "refuses parts that overlap or come closer to each other than `least`. The pairs in `touching` may meet, as in `touching: [pair(lid, box)]`. `clearance` asks for one gap and shows it in the report",
        ["assembly", "!least", "touching"],
        |assembly: Assembly, least: Length, touching: Option<List<MemberPair>>| {
            let touching = touching.map_or(Vec::new(), |pairs| pairs.0);
            let pairs: Vec<[&str; 2]> = touching
                .iter()
                .map(|MemberPair([first, second])| [first.0.as_str(), second.0.as_str()])
                .collect();
            assembly.check_clearance(least, &pairs)
        },
    );
    all.function(
        "pair",
        "two parts, by themselves or by their names",
        ["first", "second"],
        |first: Member, second: Member| MemberPair([first, second]),
    )
    .in_order();
    all.widening(|part: Part| Member(part.name().to_string()));
    all.widening(|name: String| Member(name));

    all.function(
        "assembly",
        "the parts in their new places",
        ["mated"],
        |mated: Mated| mated.assembly().clone(),
    );
    all.function(
        "parts",
        "the parts in their new places, for a design",
        ["mated"],
        |mated: Mated| mated.assembly().parts().map(List),
    );
    all.function(
        "freedom",
        "in how many ways the parts can still move, of six for each. A box on a table has three: along it, across it and around",
        ["mated"],
        |mated: Mated| mated.freedom() as i64,
    );
    all.function(
        "freedom_of",
        "the same for one part, while the others follow it",
        ["mated", "of"],
        |mated: Mated, of: Member| mated.freedom_of(&of.0).map(|ways| ways as i64),
    );
}

fn seats(all: &mut Registry) {
    all.function(
        "seat",
        "the plane of a flat face of a part or the axis of a round one, for a mate. The face is found on the solid that the part is made of",
        ["face", "!of"],
        |face: Face, of: Part| Seat::face(&of, &face),
    );
    all.function(
        "seat",
        "the line of a straight edge of a part, or the axis of a round one",
        ["edge", "!of"],
        |edge: Edge, of: Part| Seat::edge(&of, &edge),
    );
    all.function(
        "seat",
        "a plane of a part or a group, as it is modeled. It faces away from the material",
        ["plane", "!of"],
        |plane: Plane, of: Member| Seat::plane(&of.0, plane),
    );
    all.function(
        "seat",
        "an axis of a part or a group, as it is modeled",
        ["axis", "!of"],
        |axis: Axis, of: Member| Seat::axis(&of.0, axis),
    );
    all.function(
        "seat",
        "a point of a part or a group, as it is modeled",
        ["at", "!of"],
        |at: Point3, of: Member| Seat::point(&of.0, at),
    );
}

fn mates(all: &mut Registry) {
    all.function(
        "coincident",
        "a mate: the part of the second seat goes to the first one. Planes lie in each other, axes run along each other, and a point lies on its partner",
        ["stays", "moves"],
        |stays: Seat, moves: Seat| Mate::coincident(&stays, &moves),
    );
    all.function(
        "concentric",
        "a mate: the axis of the second seat runs along that of the first one",
        ["stays", "moves"],
        |stays: Seat, moves: Seat| Mate::concentric(&stays, &moves),
    );
    all.function(
        "distance",
        "a mate with a gap between two seats, along the way that a plane faces. Behind a plane it is negative",
        ["stays", "moves", "!gap"],
        |stays: Seat, moves: Seat, gap: Length| Mate::distance(&stays, &moves, gap),
    );
    all.function(
        "angle",
        "a mate with an angle between the ways that two planes face",
        ["stays", "moves", "!angle"],
        |stays: Seat, moves: Seat, angle: Angle| Mate::angle(&stays, &moves, angle),
    );
}
