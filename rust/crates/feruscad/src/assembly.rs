//! Parts that go together, each placed against the others by mates

use feruscad_kernel::{
    self as kernel, AssemblyError, ClearanceError, MateError, MateFailure, MateGeometry, MatePair,
    MateRule, Placement, PlacementError,
};
use feruscad_units::{Angle, Length};

use crate::face::{Edge, Face};
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::group::RigidGroup;
use crate::name::Name;
use crate::part::Part;
use crate::place::{Axis, Move, Plane};
use crate::point::Point3;
use crate::solid::Solid;

/// Parts and groups of parts in their places in the finished object
///
/// Every name in it is unique. A part of a group moves along with the group. Mates give places that
/// nobody has to work out, [`Assembly::check_clearance`] proves that the parts fit together, and
/// [`Assembly::parts`] hands them to a [`Design`](crate::Design)
///
/// Mates can move the parts of a group against each other. Those of a [`RigidGroup`] stay together
#[derive(Clone, Debug)]
pub struct Assembly {
    tree: kernel::Assembly,
    parts: Vec<Part>,
    /// As they were put in, without those inside of others
    rigid: Vec<RigidGroup>,
}

/// A part or a group of an [`Assembly`], with what takes it along
pub(crate) struct Carried<'a> {
    pub(crate) name: &'a str,
    /// From the nearest one up: the topmost rigid group that it is in, or else itself, and then every
    /// group around that
    pub(crate) by: Vec<&'a str>,
}

impl<'a> Carried<'a> {
    /// What moves as one with it
    pub(crate) fn body(&self) -> &'a str {
        self.by[0]
    }
}

impl Assembly {
    /// A group without parts
    pub fn group(name: &str) -> Result<Self> {
        let name = Name::new(name)?;
        Ok(Self {
            tree: kernel::Assembly::new(name.as_str()).map_err(Fault::of_tree)?,
            parts: Vec::new(),
            rigid: Vec::new(),
        })
    }

    /// One part, at the place that it has already
    pub fn of(part: &Part) -> Result<Self> {
        let bodies = part.bodies();
        let solid = match &bodies[..] {
            [only] => only.solid().clone(),
            all => {
                let solids: Vec<Solid> = all.iter().map(|b| b.solid().clone()).collect();
                Solid::join_all(&solids)?
            }
        };
        let group = Self::group(part.name().as_str())?;
        let placed = group.with_place(part.options().place)?;
        Ok(Self {
            tree: placed.tree.with_shape(solid.0),
            parts: vec![part.clone()],
            rigid: Vec::new(),
        })
    }

    /// The same with a part, or a group with everything in it, that moves along with this one
    pub fn with(mut self, child: Self) -> Result<Self> {
        if self.tree.is_rigid() {
            let reason = "a rigid group is closed, so nothing gets bound to it by the way";
            let fault = Fault::new(
                FaultCode::BadOptions,
                format!("rigid group {}", self.tree.name()),
                reason,
            );
            return Err(fault.hint(
                "put both into an assembly of their own, or the part into the group before it becomes an assembly",
            ));
        }
        self.tree = self.tree.with_child(child.tree).map_err(Fault::of_tree)?;
        self.parts.extend(child.parts);
        self.rigid.extend(child.rigid);
        Ok(self)
    }

    /// The same with a rigid group where it is
    ///
    /// A mate of any part in it, or of the group by its name, moves all of it, and to hold one part
    /// holds the rest
    pub fn with_rigid_group(self, group: &RigidGroup) -> Result<Self> {
        self.with(group.to_assembly()?)
    }

    /// This tree as that of a rigid group
    pub(crate) fn bound_as(self, group: &RigidGroup, place: Placement) -> Self {
        Self {
            tree: self.tree.with_placement(place).with_rigid(),
            parts: self.parts,
            rigid: vec![group.clone()],
        }
    }

    /// A rigid group at its place in the finished object, such as for a [`Motion`](crate::Motion) after
    /// mates have moved it. One inside of another is found too
    pub fn rigid_group(&self, name: &str) -> Result<RigidGroup> {
        let found = self.rigid.iter().find_map(|own| own.find(name));
        let Some(group) = found else {
            self.place_of(name)?;
            let fault = Fault::new(
                FaultCode::UnknownPart,
                format!("rigid group {name}"),
                "it is in the assembly, and no rigid group",
            );
            return Err(fault.hint("add it with `with_rigid_group` to bind its parts together"));
        };
        group.clone().with_place(self.place_of(name)?)
    }

    /// The same at another place in the group that it goes into
    pub fn with_place(self, by: impl Into<Move>) -> Result<Self> {
        let place = placement_of(by.into(), self.tree.name())?;
        Ok(Self {
            tree: self.tree.with_placement(place),
            ..self
        })
    }

    /// The parts, each moved to its place in the finished object
    pub fn parts(&self) -> Result<Vec<Part>> {
        let named = |name: &str| self.parts.iter().find(|p| p.name().as_str() == name);
        self.tree
            .walk()
            .filter_map(|v| Some((named(v.node.name())?, v.world)))
            .map(|(part, world)| part.with_place(Move(world.map())))
            .collect()
    }

    /// Where a part or a group is in the finished object
    pub fn place_of(&self, name: &str) -> Result<Move> {
        self.tree
            .walk()
            .find(|v| v.node.name() == name)
            .map(|v| Move(v.world.map()))
            .ok_or_else(|| self.unknown(name))
    }

    /// Puts every part where the mates want it, whatever their order
    ///
    /// The parts in `held` stay where they are, and so does everything that no mate moves. Where
    /// more than one place is right, a part ends near where it was, so a rough place can choose
    /// between them. Mates that contradict each other are refused, and so are parts that hang
    /// together with nothing that stands still
    ///
    /// A [`RigidGroup`] goes as a whole. Mates that only hold with its parts in other places against
    /// each other are refused with [`FaultCode::Torn`]
    pub fn mated(&self, held: &[&str], mates: &[Mate]) -> Result<Mated> {
        let known = |e: MateError| match e {
            MateError::NoSuchNode { node } => self.unknown(&node),
            e => Fault::of_mate("mate", e),
        };
        let mut system = self.tree.mates();
        for name in held {
            system = system.fix(name).map_err(known)?;
        }
        for m in mates {
            system = system.mate(&m.stays, &m.moves, m.rule).map_err(known)?;
        }
        let solution = system.solve().map_err(Fault::of_mates)?;
        let tree = self.tree.clone().posed(&solution).map_err(Fault::of_tree)?;
        Ok(Mated {
            assembly: Self {
                tree,
                parts: self.parts.clone(),
                rigid: self.rigid.clone(),
            },
            solution,
        })
    }

    /// Proves that no two parts overlap and that all keep a distance from each other
    ///
    /// The pairs in `touching` may come closer or meet, such as a lid on its rim, but not overlap.
    /// Parts that slide on each other need 0.2 to 0.4 mm when they are printed. The parts are
    /// measured as they print, with the facets of their curves
    ///
    /// The parts of one [`RigidGroup`] may touch each other as if every pair of them were named, and
    /// must not overlap. [`RigidGroup::check_clearance`] asks for gaps between them
    pub fn check_clearance(&self, clearance: Length, touching: &[[&str; 2]]) -> Result<()> {
        let checked = self.tree.check_clearance(clearance.in_mm(), touching);
        checked.map_err(|e| self.clash(e, clearance))
    }

    /// The same, but it does not look at two parts of one [`RigidGroup`] at all
    ///
    /// It is for groups with a part that is pressed into another one and overlaps it on purpose. Every
    /// part is still compared with all that is not in its own group
    pub fn check_inter_group_clearance(
        &self,
        clearance: Length,
        touching: &[[&str; 2]],
    ) -> Result<()> {
        let checked = self
            .tree
            .check_clearance_between_groups(clearance.in_mm(), touching);
        checked.map_err(|e| self.clash(e, clearance))
    }

    fn clash(&self, e: ClearanceError, wanted: Length) -> Fault {
        let reason = e.to_string();
        let (code, [first, second], found, hint) = match e {
            ClearanceError::Collision { first, second, .. } => (
                FaultCode::Overlap,
                [first, second],
                None,
                "move one of the parts, or make room for it in the other one",
            ),
            ClearanceError::TooClose { first, second, gap } => (
                FaultCode::TooClose,
                [first, second],
                Some(Length::mm(gap)),
                "make the gap wider, or name the pair as touching if it is meant to be so close",
            ),
            ClearanceError::Contact { first, second } => (
                FaultCode::TooClose,
                [first, second],
                Some(Length::ZERO),
                "move the parts away from each other, or name the pair as touching",
            ),
            ClearanceError::NoSuchPart { name } => return self.unknown(&name),
            ClearanceError::BadClearance { .. } => {
                let fault = Fault::new(FaultCode::OutOfRange, "clearance", reason);
                return fault.measured(wanted, Length::ZERO);
            }
            ClearanceError::Shape(e) => return Fault::of_shape("assembly", e),
        };
        let fault = Fault::new(code, format!("{first}, {second}"), reason).hint(hint);
        let fault = match self.nearest(&first, &second) {
            Some(place) => fault.at(FaultPlace::Space(place)),
            None => fault,
        };
        match found {
            Some(gap) => fault.measured(gap, wanted),
            None => fault,
        }
    }

    /// The shape of every part where it is in the finished object, with its name
    pub(crate) fn placed(&self) -> Result<Vec<(String, Solid)>> {
        let placed = self.tree.placed_parts();
        let placed = placed.map_err(|e| Fault::of_shape("assembly", e))?;
        Ok(placed
            .into_iter()
            .map(|p| (p.name, Solid::from_kernel(p.solid)))
            .collect())
    }

    /// All parts and groups with what takes them along, parents first
    pub(crate) fn carried(&self) -> Vec<Carried<'_>> {
        let mut above: Vec<&str> = Vec::new();
        let carried = self.tree.walk().map(|v| {
            let name = v.node.name();
            above.truncate(v.depth);
            above.push(name);
            let body = v.rigid.unwrap_or(name);
            let by = above.iter().rev().copied().skip_while(|own| *own != body);
            Carried {
                name,
                by: by.collect(),
            }
        });
        carried.collect()
    }

    /// The names of the parts of each rigid group
    pub(crate) fn bound(&self) -> impl Iterator<Item = Vec<&str>> {
        self.rigid.iter().map(RigidGroup::member_names)
    }

    /// Where two parts come closest, on the first one
    fn nearest(&self, first: &str, second: &str) -> Option<Point3> {
        let parts = self.tree.placed_parts().ok()?;
        let named = |name: &str| parts.iter().find(|p| p.name == name);
        let closest = named(first)?
            .solid
            .closest_points(&named(second)?.solid)
            .ok()?;
        Some(closest.first.into())
    }

    pub(crate) fn unknown(&self, name: &str) -> Fault {
        let reason = "the assembly has no part or group with this name";
        let names: Vec<&str> = self.tree.walk().map(|v| v.node.name()).collect();
        Fault::new(FaultCode::UnknownPart, format!("part {name}"), reason)
            .hint(format!("the names are {}", names.join(", ")))
    }
}

/// A move as the place of a part or a group, which has to keep its shape
pub(crate) fn placement_of(by: Move, name: &str) -> Result<Placement> {
    Placement::new(by.0).map_err(|e| {
        let code = match e {
            PlacementError::OutOfReach => FaultCode::OutOfReach,
            PlacementError::NotRigid => FaultCode::BadPlace,
        };
        Fault::new(code, name, e.to_string())
    })
}

/// An assembly with every part where the mates put it
#[derive(Clone, Debug)]
pub struct Mated {
    assembly: Assembly,
    solution: kernel::MateSolution,
}

impl Mated {
    /// The parts in their new places
    pub fn assembly(&self) -> &Assembly {
        &self.assembly
    }

    /// In how many independent ways the parts can still move, of six for each. A box on a table has
    /// three: along it, across it and around
    pub fn freedom(&self) -> usize {
        self.solution.freedom()
    }

    /// The same for one part, while the others follow it
    pub fn freedom_of(&self, name: &str) -> Result<usize> {
        let found = self.solution.freedom_of(name);
        found.map_err(|_| self.assembly.unknown(name))
    }
}

/// A flat side, a line or a point of one part, for a mate
///
/// All are as the part is modeled, before it moves to its place
#[derive(Clone, Debug, PartialEq)]
pub struct Seat {
    part: String,
    geometry: MateGeometry,
}

impl Seat {
    /// A plane of a part or a group. It faces away from the material
    pub fn plane(of: &str, plane: Plane) -> Self {
        Self::new(of, MateGeometry::Flat(plane.0))
    }

    /// An axis of a part or a group
    pub fn axis(of: &str, axis: impl Into<Axis>) -> Self {
        Self::new(of, MateGeometry::Line(axis.into().into()))
    }

    /// A point of a part or a group
    pub fn point(of: &str, at: impl Into<Point3>) -> Self {
        Self::new(of, MateGeometry::Point(at.into().into()))
    }

    /// The plane of a flat face, or the axis of a round one, which runs to the positive side of the
    /// world axis that it follows most
    pub fn face(of: &Part, face: &Face) -> Result<Self> {
        let chosen = face.kernel().chosen();
        Self::found(of, |s| s.mate_faces(&chosen))
    }

    /// The line of a straight edge, or the axis of a round one, which runs to the positive side of
    /// the world axis that it follows most
    pub fn edge(of: &Part, edge: &Edge) -> Result<Self> {
        let chosen = edge.kernel().chosen();
        Self::found(of, |s| s.mate_edges(&chosen))
    }

    fn new(of: &str, geometry: MateGeometry) -> Self {
        Self {
            part: of.into(),
            geometry,
        }
    }

    /// Looks at each body, since a face only fits the solid that it was found on
    fn found(
        of: &Part,
        read: impl Fn(&kernel::Solid) -> std::result::Result<MateGeometry, MateError>,
    ) -> Result<Self> {
        let is_foreign = |r: &std::result::Result<_, MateError>| matches!(r, Err(MateError::Shape(e)) if e.kind == kernel::ShapeErrorKind::WrongSolid);
        let bodies = of.bodies();
        let mut answers = bodies.iter().map(|b| read(b.solid().kernel()));
        let first = answers.next().expect("a part has a body");
        let answer = if is_foreign(&first) {
            answers.find(|r| !is_foreign(r)).unwrap_or(first)
        } else {
            first
        };
        let name = of.name().as_str();
        let geometry = answer.map_err(|e| Fault::of_mate(&format!("part {name}"), e))?;
        Ok(Self::new(name, geometry))
    }
}

/// What holds between two parts of an assembly. The first one stays, and the second one goes to it
#[derive(Clone, Debug, PartialEq)]
pub struct Mate {
    stays: String,
    moves: String,
    rule: MateRule,
}

impl Mate {
    /// Two planes lie in each other and face the same or opposite ways, whichever is nearer. Two
    /// axes run along each other, and a point lies on its partner
    pub fn coincident(stays: &Seat, moves: &Seat) -> Result<Self> {
        let rule = MateRule::Coincident(pair_of(stays, moves)?);
        Ok(Self::new(stays, moves, rule))
    }

    /// The axis of the second part runs along that of the first one
    pub fn concentric(stays: &Seat, moves: &Seat) -> Result<Self> {
        let MatePair::AxisAxis { stays: s, moves: m } = pair_of(stays, moves)? else {
            return Err(not_a_pair(stays, moves, "is between two axes"));
        };
        let rule = MateRule::Concentric { stays: s, moves: m };
        Ok(Self::new(stays, moves, rule))
    }

    /// A gap between two seats, along the way that a plane faces. Behind a plane it is negative
    pub fn distance(stays: &Seat, moves: &Seat, gap: Length) -> Result<Self> {
        let pair = pair_of(stays, moves)?;
        let gap = gap.in_mm();
        Ok(Self::new(stays, moves, MateRule::Distance { pair, gap }))
    }

    /// The angle between the ways that two planes face
    pub fn angle(stays: &Seat, moves: &Seat, angle: Angle) -> Result<Self> {
        let MatePair::PlanePlane { stays: s, moves: m } = pair_of(stays, moves)? else {
            return Err(not_a_pair(stays, moves, "is between two planes"));
        };
        let rule = MateRule::Angle {
            stays: s,
            moves: m,
            degrees: angle.in_degrees(),
        };
        Ok(Self::new(stays, moves, rule))
    }

    fn new(stays: &Seat, moves: &Seat, rule: MateRule) -> Self {
        Self {
            stays: stays.part.clone(),
            moves: moves.part.clone(),
            rule,
        }
    }
}

fn between(stays: &Seat, moves: &Seat) -> String {
    format!("mate of {} and {}", stays.part, moves.part)
}

fn pair_of(stays: &Seat, moves: &Seat) -> Result<MatePair> {
    let pair = MatePair::new(stays.geometry, moves.geometry);
    pair.map_err(|e| Fault::of_mate(&between(stays, moves), e))
}

fn not_a_pair(stays: &Seat, moves: &Seat, why: &str) -> Fault {
    Fault::new(
        FaultCode::BadMate,
        between(stays, moves),
        format!("this mate {why}"),
    )
}

impl Fault {
    fn of_tree(e: AssemblyError) -> Self {
        let (code, name) = match &e {
            AssemblyError::BadName { name } => (FaultCode::BadName, name),
            AssemblyError::DuplicateName { name } => (FaultCode::NameTaken, name),
            AssemblyError::NoSuchNode { name } => (FaultCode::UnknownPart, name),
        };
        Self::new(code, format!("part {name}"), e.to_string())
    }

    fn of_mate(step: &str, e: MateError) -> Self {
        let reason = e.to_string();
        match e {
            MateError::NoSuchNode { .. } => Self::new(FaultCode::UnknownPart, step, reason),
            MateError::SameNode { .. } => Self::new(FaultCode::BadMate, step, reason),
            MateError::OutOfReach => Self::new(FaultCode::OutOfReach, step, reason),
            MateError::NegativeDistance { distance } => {
                Self::new(FaultCode::OutOfRange, step, reason)
                    .measured(Length::mm(distance), Length::mm(-distance))
            }
            MateError::PlaneWithAxis => Self::new(FaultCode::BadMate, step, reason)
                .hint("mate the axis with the axis of a round face or edge of the other part"),
            MateError::NoPlaneOrAxis => Self::new(FaultCode::BadMate, step, reason)
                .hint("give a plane, an axis or a point of your own, such as with `Seat::axis`"),
            MateError::Shape(e) => Self::of_shape(step, e),
        }
    }

    fn of_mates(e: MateFailure) -> Self {
        let reason = e.to_string();
        match e {
            MateFailure::NoMates => Self::new(FaultCode::EmptyList, "mates", reason),
            MateFailure::Unanchored { nodes } => {
                Self::new(FaultCode::Loose, nodes.join(", "), reason)
                    .hint("hold one of them, or mate one with a part that is held")
            }
            MateFailure::OwnChild { stays, moves } => {
                Self::new(FaultCode::BadMate, format!("{stays}, {moves}"), reason)
                    .hint("take the part out of its group, or turn the mate around")
            }
            MateFailure::Conflict { stays, moves, .. } => {
                Self::new(FaultCode::Conflict, format!("{stays}, {moves}"), reason)
                    .hint("take one of the mates of these parts out, or change its distance")
                    .hint("if all of them can hold, place the parts nearer to where they belong")
            }
            MateFailure::Torn { nodes, .. } => {
                Self::new(FaultCode::Torn, nodes.join(", "), reason)
                    .hint("take out the mates of all but one of them, or let the mates agree with their places in the group")
            }
            MateFailure::TooFar { node } => Self::new(FaultCode::OutOfReach, node, reason)
                .hint("turn faces that are nearly parallel so that they cross closer by"),
            MateFailure::Shape(e) => Self::of_shape("mates", e),
        }
    }
}
