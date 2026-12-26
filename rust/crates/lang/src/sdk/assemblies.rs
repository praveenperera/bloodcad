//! Parts that go together, placed against each other by mates

use feruscad::{
    Angle, Assembly, Axis, Design, Edge, Face, Length, Mate, Mated, Move, Part, Plane, Point3,
    RigidGroup, Seat,
};

use super::Describe;
use crate::host::{List, Registry};

/// A part or a group of an assembly, by its name
#[derive(Clone, Debug)]
pub struct Member(String);

/// Two of them that may come closer to each other than the others
#[derive(Clone, Debug)]
pub struct MemberPair([Member; 2]);

/// What goes into an assembly as one: another assembly, or a rigid group that mates cannot take apart
#[derive(Clone, Debug)]
pub enum Subassembly {
    Loose(Assembly),
    Rigid(RigidGroup),
}

impl MemberPair {
    fn names(&self) -> [&str; 2] {
        let [first, second] = &self.0;
        [&first.0, &second.0]
    }
}

/// The names of the pairs that may touch
fn names_of(touching: &Option<List<MemberPair>>) -> Vec<[&str; 2]> {
    let pairs = touching.iter().flat_map(|pairs| &pairs.0);
    pairs.map(MemberPair::names).collect()
}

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

impl Describe for RigidGroup {
    fn describe(&self) -> String {
        format!(
            "RigidGroup({}: {})",
            self.name(),
            self.member_names().join(", ")
        )
    }
}

impl Describe for Subassembly {
    fn describe(&self) -> String {
        match self {
            Self::Loose(assembly) => assembly.describe(),
            Self::Rigid(group) => group.describe(),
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

pub(super) fn register(all: &mut Registry) {
    groups(all);
    rigid_groups(all);
    seats(all);
    mates(all);
}

fn groups(all: &mut Registry) {
    all.function(
        "assembly",
        "parts in their places in the finished object, and `groups` with others: assemblies, and what `rigid_group` binds together. `place` moves all of it. Mates find places with `mated`, and `parts` gives the parts for a design",
        ["name", "parts", "groups", "place"],
        |name: String, parts: List<Part>, groups: Option<List<Subassembly>>, place: Option<Move>| {
            let mut whole = Assembly::group(&name)?;
            for part in &parts.0 {
                whole = whole.with(Assembly::of(part)?)?;
            }
            for group in groups.into_iter().flat_map(|groups| groups.0) {
                whole = match group {
                    Subassembly::Loose(assembly) => whole.with(assembly)?,
                    Subassembly::Rigid(group) => whole.with_rigid_group(&group)?,
                };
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
        "puts every part where the mates want it, and a rigid group as a whole. What is in `held` stays, and so does all that no mate moves. Where several places are right, a part ends near the `place` that it has",
        ["assembly", "mates", "held"],
        |assembly: Assembly, mates: List<Mate>, held: Option<List<Member>>| {
            let held = held.map_or(Vec::new(), |held| held.0);
            let held: Vec<&str> = held.iter().map(|own| own.0.as_str()).collect();
            assembly.mated(&held, &mates.0)
        },
    );
    all.function(
        "check_clearance",
        "refuses parts that overlap or come closer to each other than `least`. The pairs in `touching` may meet, as in `touching: [pair(lid, box)]`, and so may the parts of one rigid group. `clearance` asks for one gap and shows it in the report",
        ["assembly", "!least", "touching"],
        |assembly: Assembly, least: Length, touching: Option<List<MemberPair>>| {
            assembly.check_clearance(least, &names_of(&touching))
        },
    );
    all.function(
        "check_inter_group_clearance",
        "the same without a look at two parts of one rigid group, such as a pin that is pressed into its plate and overlaps it on purpose",
        ["assembly", "!least", "touching"],
        |assembly: Assembly, least: Length, touching: Option<List<MemberPair>>| {
            assembly.check_inter_group_clearance(least, &names_of(&touching))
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
    all.widening(|group: RigidGroup| Member(group.name().to_string()));
    all.widening(Subassembly::Loose);
    all.widening(Subassembly::Rigid);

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

fn rigid_groups(all: &mut Registry) {
    all.function(
        "rigid_group",
        "parts that screws, glue or a press fit hold together, each bound where its `place` has it, with other rigid `groups` in it. Whatever moves one of them moves all. `place` is that of the whole group. It goes into the `groups` of an `assembly`",
        ["name", "parts", "groups", "place"],
        |name: String,
         parts: List<Part>,
         groups: Option<List<RigidGroup>>,
         place: Option<Move>| {
            let whole = RigidGroup::new(&name)?.with_parts(&parts.0)?;
            let groups = groups.into_iter().flat_map(|groups| groups.0);
            let whole = groups
                .into_iter()
                .try_fold(whole, |whole, group| whole.with_group(&group))?;
            // one without a part is refused here, where it is made
            whole.parts()?;
            match place {
                Some(place) => whole.with_place(place),
                None => Ok(whole),
            }
        },
    );
    all.function(
        "rigid_group",
        "a rigid group of the assembly where it is now",
        ["assembly", "of"],
        |assembly: Assembly, of: Member| assembly.rigid_group(&of.0),
    );
    all.function(
        "rigid_group",
        "a rigid group where the mates have put it",
        ["mated", "of"],
        |mated: Mated, of: Member| mated.assembly().rigid_group(&of.0),
    );
    all.function(
        "move_group",
        "the rigid group with all of its parts, moved and turned from where it is",
        ["group", "by"],
        |group: RigidGroup, by: Move| group.moved(by),
    );
    all.function(
        "parts",
        "all parts of the rigid group, also of the groups in it, each in its place in the finished object",
        ["group"],
        |group: RigidGroup| group.parts().map(List),
    );
    all.function(
        "place_of",
        "where a part of the rigid group, a group in it or the group itself is in the finished object",
        ["group", "of"],
        |group: RigidGroup, of: Member| group.place_of(&of.0),
    );
    all.function(
        "assembly",
        "an assembly of nothing but the rigid group",
        ["group"],
        |group: RigidGroup| group.to_assembly(),
    );
    all.function(
        "check_clearance",
        "refuses parts of one rigid group that overlap or come closer to each other than `least`, but for the pairs in `touching`. This is how they go together, which an assembly does not ask",
        ["group", "!least", "touching"],
        |group: RigidGroup, least: Length, touching: Option<List<MemberPair>>| {
            group.check_clearance(least, &names_of(&touching))
        },
    );
    all.function(
        "with_rigid_group",
        "the design with a note that something binds these parts of it together. They have to be its own parts, in the same places",
        ["design", "group"],
        |design: Design, group: RigidGroup| design.with_rigid_group(&group),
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
