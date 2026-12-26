//! Parts that are bound together and move as one body

use std::collections::HashSet;

use feruscad_kernel::Placement;
use feruscad_units::Length;

use crate::assembly::{Assembly, placement_of};
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::motion::{Drive, Motion};
use crate::name::Name;
use crate::part::Part;
use crate::place::Move;

/// Parts that screws, glue or a press fit hold together, such as a carriage with its pin and its
/// bracket
///
/// The place of each part in the group is the one that it has when it goes in, and nothing changes that
/// later: [`moved`](Self::moved), mates and motions take the whole group along. Every name in it
/// is unique, also beside those in groups inside of it and beside its own
///
/// ```
/// use feruscad::{Direction, Move, Part, Point3, RigidGroup, Solid, degrees, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// let plate = Solid::block(mm(20.0), mm(20.0), mm(4.0), Point3::ORIGIN)?;
/// let pin = Solid::cylinder(mm(2.0), mm(10.0), Point3::new(mm(5.0), mm(0.0), mm(2.0)))?;
/// let carriage = RigidGroup::new("carriage")?
///     .with_part(&Part::new("plate", &plate)?)?
///     .with_part(&Part::new("pin", &pin)?)?;
/// let turned = carriage.moved(Move::turn(degrees(90.0), Direction::Z))?;
/// assert_eq!(turned.member_names(), ["plate", "pin"]);
/// assert_eq!(turned.parts()?.len(), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct RigidGroup {
    name: Name,
    members: Vec<Member>,
    place: Placement,
}

#[derive(Clone, Debug)]
enum Member {
    /// With its place in the group, which is proven to keep its shape
    Part(Part, Placement),
    Group(RigidGroup),
}

/// A part or a group with its place in the finished object
pub(crate) struct Placed<'a> {
    pub(crate) name: &'a Name,
    pub(crate) place: Placement,
    /// None for a group
    pub(crate) part: Option<&'a Part>,
}

impl Placed<'_> {
    /// What a fault about it says that it is
    pub(crate) fn subject(&self) -> String {
        let kind = if self.part.is_some() {
            "part"
        } else {
            "rigid group"
        };
        format!("{kind} {}", self.name)
    }
}

impl RigidGroup {
    /// A group of these parts and groups, each bound where it is now. It is refused without any part
    pub fn of<'a>(
        name: &str,
        parts: impl IntoIterator<Item = &'a Part>,
        groups: impl IntoIterator<Item = &'a Self>,
    ) -> Result<Self> {
        let whole = Self::new(name)?.with_parts(parts)?;
        let whole = groups.into_iter().try_fold(whole, Self::with_group)?;
        whole.placed()?;
        Ok(whole)
    }

    /// A group that waits for its parts. Until it has one it only takes parts and a place, and whatever
    /// else is asked of it is refused. [`RigidGroup::of`] takes all parts at once
    pub fn new(name: &str) -> Result<Self> {
        Ok(Self {
            name: Name::new(name)?,
            members: Vec::new(),
            place: Placement::STILL,
        })
    }

    /// The same with a part, bound where [`Part::with_place`] has it
    pub fn with_part(mut self, part: &Part) -> Result<Self> {
        let place = placement_of(part.options().place, part.name().as_str())?;
        self.check_free(&[Placed {
            name: part.name(),
            place,
            part: Some(part),
        }])?;
        self.members.push(Member::Part(part.clone(), place));
        Ok(self)
    }

    /// The same with several parts
    pub fn with_parts<'a>(self, parts: impl IntoIterator<Item = &'a Part>) -> Result<Self> {
        parts.into_iter().try_fold(self, Self::with_part)
    }

    /// The same with another group in it, bound where that is now
    pub fn with_group(mut self, group: &Self) -> Result<Self> {
        self.check_free(&group.placed()?)?;
        self.members.push(Member::Group(group.clone()));
        Ok(self)
    }

    /// The same at another place, whatever its place was before. It has to be a turn and a move only
    pub fn with_place(self, by: impl Into<Move>) -> Result<Self> {
        let place = placement_of(by.into(), self.name.as_str())?;
        Ok(Self { place, ..self })
    }

    /// The same turned and moved from where it is, with every part in it
    pub fn moved(&self, by: impl Into<Move>) -> Result<Self> {
        self.placed()?;
        let by = placement_of(by.into(), self.name.as_str())?;
        self.clone().with_place(Move(self.place.then(by).map()))
    }

    /// Its name
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// Where it is
    pub fn place(&self) -> Move {
        Move(self.place.map())
    }

    /// The names of all parts in it, also of those in groups inside of it. None before it has a part
    pub fn member_names(&self) -> Vec<&str> {
        self.part_names().map(Name::as_str).collect()
    }

    pub(crate) fn part_names(&self) -> impl Iterator<Item = &Name> {
        self.walk()
            .into_iter()
            .filter_map(|own| own.part.map(Part::name))
    }

    /// All parts in it, each at its place in the finished object
    pub fn parts(&self) -> Result<Vec<Part>> {
        self.placed()?
            .into_iter()
            .filter_map(|own| own.part.map(|part| part.with_place(Move(own.place.map()))))
            .collect()
    }

    /// Where a part of it, a group inside of it or the group itself is in the finished object
    pub fn place_of(&self, name: &str) -> Result<Move> {
        let inside = self.placed()?;
        if let Some(own) = inside.iter().find(|own| own.name.as_str() == name) {
            return Ok(Move(own.place.map()));
        }
        let reason = "the rigid group has no part or group with this name";
        let names: Vec<&str> = inside.iter().map(|own| own.name.as_str()).collect();
        Err(
            Fault::new(FaultCode::UnknownPart, format!("part {name}"), reason)
                .hint(format!("the names are {}", names.join(", "))),
        )
    }

    /// An assembly of nothing but the group, to look at or to put into another one with
    /// [`Assembly::with`]. It stays bound together there, and takes no further parts
    pub fn to_assembly(&self) -> Result<Assembly> {
        self.placed()?;
        let empty = Assembly::group(self.name.as_str())?;
        let whole = self.members.iter().try_fold(empty, |all, own| {
            all.with(match own {
                Member::Part(part, _) => Assembly::of(part)?,
                Member::Group(group) => group.to_assembly()?,
            })
        })?;
        Ok(whole.bound_as(self, self.place))
    }

    /// Proves that no two parts of the group overlap and that all keep a distance from each other but the
    /// pairs in `touching`, as [`Assembly::check_clearance`] does for parts that nothing binds together
    ///
    /// An assembly lets the parts of one group touch, and a motion does not compare them at all. This is
    /// the check for how they go together
    pub fn check_clearance(&self, clearance: Length, touching: &[[&str; 2]]) -> Result<()> {
        let loose = Assembly::group(self.name.as_str())?;
        let loose = self.parts()?.iter().try_fold(loose, |all, part| {
            let part = Assembly::of(part)?;
            all.with(part)
        })?;
        loose.check_clearance(clearance, touching)
    }

    /// Itself or a group inside of it, with its place in the finished object
    pub(crate) fn find(&self, name: &str) -> Option<&Self> {
        if self.name.as_str() == name {
            return Some(self);
        }
        self.members.iter().find_map(|own| match own {
            Member::Part(..) => None,
            Member::Group(group) => group.find(name),
        })
    }

    /// The group, everything in it and their places, with groups before what is in them. Fails for a
    /// group without a part
    pub(crate) fn placed(&self) -> Result<Vec<Placed<'_>>> {
        if self.members.is_empty() {
            let reason = "a rigid group without a part has nothing to bind together";
            let fault = Fault::new(
                FaultCode::BadCount,
                format!("rigid group {}", self.name),
                reason,
            );
            return Err(fault.hint("give it its parts first"));
        }
        Ok(self.walk())
    }

    pub(crate) fn walk(&self) -> Vec<Placed<'_>> {
        let mut out = Vec::new();
        self.walk_below(None, &mut out);
        out
    }

    /// With nothing above, its own place counts as it is, as in an assembly. Even to add a move by nothing
    /// would take the sign off a zero
    fn walk_below<'a>(&'a self, above: Option<Placement>, out: &mut Vec<Placed<'a>>) {
        let here = above.map_or(self.place, |above| self.place.then(above));
        out.push(Placed {
            name: &self.name,
            place: here,
            part: None,
        });
        for own in &self.members {
            match own {
                Member::Part(part, place) => out.push(Placed {
                    name: part.name(),
                    place: place.then(here),
                    part: Some(part),
                }),
                Member::Group(group) => group.walk_below(Some(here), out),
            }
        }
    }

    /// Refuses what goes in under a name that something in it has
    fn check_free(&self, new: &[Placed<'_>]) -> Result<()> {
        let inside = self.walk();
        let taken: HashSet<&Name> = inside.iter().map(|own| own.name).collect();
        match new.iter().find(|own| taken.contains(own.name)) {
            None => Ok(()),
            Some(own) => Err(Fault::new(
                FaultCode::NameTaken,
                own.subject(),
                format!("the rigid group {} has this name already", self.name),
            )),
        }
    }
}

impl Digested for RigidGroup {
    /// The names and the places. The shapes are those of the parts of the design
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            name,
            members,
            place,
        } = self;
        d.all(&[name, &Move(place.map()), members]);
    }
}

impl Digested for Member {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Part(part, place) => {
                d.text("part");
                d.all(&[part.name(), &Move(place.map())]);
            }
            Self::Group(group) => {
                d.text("group");
                group.digest_into(d);
            }
        }
    }
}

impl<D: Drive> Motion<D> {
    /// Adds every part of a rigid group where it is, and all of them make all of these moves
    ///
    /// The parts of the group are joined, as with [`Motion::with_joined`], so they may touch or press on
    /// each other. Each of them is checked against everything else in the motion over the whole range
    pub fn with_group(self, group: &RigidGroup, moves: &[D::Follow]) -> Result<Self> {
        let parts = group.parts()?;
        let all = parts
            .iter()
            .try_fold(self, |all, part| all.with_part(part, moves))?;
        all.with_all_joined(&group.member_names())
    }

    /// Adds every part of a rigid group, where it stays
    pub fn with_fixed_group(self, group: &RigidGroup) -> Result<Self> {
        self.with_group(group, &[])
    }

    /// Joins each of the parts with each other one
    pub(crate) fn with_all_joined(self, names: &[&str]) -> Result<Self> {
        pairs_of(names).try_fold(self, |all, [first, second]| all.with_joined(first, second))
    }
}

/// Each one with each later one
pub(crate) fn pairs_of<T>(all: &[T]) -> impl Iterator<Item = [&T; 2]> {
    let of = |(i, first)| all[i + 1..].iter().map(move |second| [first, second]);
    all.iter().enumerate().flat_map(of)
}
