//! Descriptions of faces, edges, corners and walks, and the search for what fits them

mod corners;
mod edges;
mod faces;
mod walks;
pub(crate) mod words;

use std::cmp::Ordering;
use std::fmt;

use super::near::{Miss, NearMiss, SizeGap};
use super::{Topology, angle_between};
use crate::bounds::Bounds;
use crate::ids::{Id, Table};
use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{BadNumber, Empty, NotFound, Several},
};
use crate::plane::{Direction, Plane};
use crate::vector::V3;

pub use corners::{VertexFinder, VertexRule};
pub use edges::{EdgeFinder, EdgeRule, EdgeShape};
pub use faces::{FaceFinder, FaceRule, FaceShape};
pub use walks::{LoopFinder, LoopRule};

/// How far a direction may be off and still count as equal, in radians
const TILT: f64 = 1e-6;

/// How far a place may be off and still count as equal, in mm. It covers the rounding of an STL
/// file
pub(crate) const PLACE: f64 = 1e-4;

/// How far a size may be off when nothing else is asked for, in mm or mm2
pub const SIZE_SLACK: f64 = 1e-3;

/// A test that a rule becomes for one solid, once its numbers were found to make sense
pub type Test<'a, P> = Box<dyn Fn(&P) -> bool + 'a>;

/// The conditions of a finder, each with its test for one solid
type Tests<'a, R> = Vec<(&'a Condition<R>, Test<'a, <R as Rule>::Part>)>;

/// What a finder can ask of a face, an edge, a corner or a walk
pub trait Rule: Sized {
    /// The kind of thing that it asks about
    type Part;

    /// The test for one solid
    ///
    /// Refuses numbers that no shape can fit, and parts of another solid, since they would look
    /// like an empty result
    fn test<'a>(&'a self, t: &'a Topology<'_>) -> Result<Test<'a, Self::Part>, InspectError>;

    /// The size that a part has and the one that the rule wants, when it is about one
    fn sizes(&self, _t: &Topology<'_>, _part: &Self::Part) -> Option<SizeGap> {
        None
    }
}

/// A description of faces, edges, corners or walks. Every call narrows it, so all conditions have
/// to hold
///
/// It holds no solid. [`Topology::find_faces`] and its relatives apply it, and refuse numbers that
/// make no sense, wherever they stand in it
#[derive(Clone, Debug)]
pub struct Finder<R> {
    conditions: Vec<Condition<R>>,
}

#[derive(Clone, Debug)]
enum Condition<R> {
    Is(R),
    Any(Vec<Finder<R>>),
    Not(Finder<R>),
}

impl<R> Default for Finder<R> {
    /// Everything fits
    fn default() -> Self {
        Self {
            conditions: Vec::new(),
        }
    }
}

impl<R> Finder<R> {
    /// Everything fits it
    pub fn new() -> Self {
        Self::default()
    }

    /// What fits the rule too
    #[must_use]
    pub fn with(self, rule: R) -> Self {
        self.narrowed(Condition::Is(rule))
    }

    fn narrowed(mut self, condition: Condition<R>) -> Self {
        self.conditions.push(condition);
        self
    }

    /// What fits at least one of the finders too
    #[must_use]
    pub fn any_of(self, others: Vec<Self>) -> Self {
        self.narrowed(Condition::Any(others))
    }

    /// What does not fit the other one
    #[must_use]
    pub fn not(self, other: Self) -> Self {
        self.narrowed(Condition::Not(other))
    }

    /// What fits both
    #[must_use]
    pub fn and(mut self, other: Self) -> Self {
        self.conditions.extend(other.conditions);
        self
    }

    /// What fits this one or the other one
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self::new().any_of(vec![self, other])
    }
}

impl<R: Rule> Condition<R> {
    fn test<'a>(&'a self, t: &'a Topology<'_>) -> Result<Test<'a, R::Part>, InspectError> {
        match self {
            Self::Is(rule) => rule.test(t),
            Self::Any(others) if others.is_empty() => Err(Empty.into()),
            Self::Any(others) => {
                let tests = others
                    .iter()
                    .map(|o| o.test(t))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Box::new(move |x| tests.iter().any(|test| test(x))))
            }
            Self::Not(other) => {
                let test = other.test(t)?;
                Ok(Box::new(move |x| !test(x)))
            }
        }
    }
}

impl<R: Rule> Finder<R> {
    /// The test for one solid. This looks at every rule, also behind one that nothing fits
    pub(crate) fn test<'a>(
        &'a self,
        t: &'a Topology<'_>,
    ) -> Result<Test<'a, R::Part>, InspectError> {
        let tests = self.tests(t)?;
        Ok(Box::new(move |x| tests.iter().all(|(_, test)| test(x))))
    }

    /// Every condition with its test
    fn tests<'a>(&'a self, t: &'a Topology<'_>) -> Result<Tests<'a, R>, InspectError> {
        let bound = |c: &'a Condition<R>| Ok((c, c.test(t)?));
        self.conditions.iter().map(bound).collect()
    }
}

impl<R: Rule + fmt::Display> Finder<R> {
    /// The part that lacks the least, or nothing when there are no parts or one fits. Of those
    /// that lack equally many things, the one whose sizes are the least off
    pub(crate) fn near_miss<'p>(
        &self,
        t: &Topology<'_>,
        parts: impl IntoIterator<Item = &'p R::Part>,
    ) -> Result<Option<NearMiss<'p, R::Part>>, InspectError>
    where
        R::Part: 'p,
    {
        let tests = self.tests(t)?;
        let mut best: Option<(usize, f64, NearMiss<'p, R::Part>)> = None;
        for part in parts {
            let missing: Vec<Miss> = tests
                .iter()
                .filter(|(_, test)| !test(part))
                .map(|(condition, _)| Miss {
                    asked: condition.to_string(),
                    sizes: match condition {
                        Condition::Is(rule) => rule.sizes(t, part),
                        Condition::Any(_) | Condition::Not(_) => None,
                    },
                })
                .collect();
            if missing.is_empty() {
                return Ok(None);
            }
            let shares = missing.iter().map(|m| m.sizes.map_or(1.0, SizeGap::share));
            let (count, off) = (missing.len(), shares.sum::<f64>());
            let is_better = best
                .as_ref()
                .is_none_or(|(fewest, least, _)| (count, off) < (*fewest, *least));
            if is_better {
                best = Some((count, off, NearMiss { part, missing }));
            }
        }
        Ok(best.map(|(.., miss)| miss))
    }
}

/// What it asks for, in words
impl<R: fmt::Display> fmt::Display for Condition<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Is(rule) => rule.fmt(f),
            Self::Not(other) => write!(f, "other than ({other})"),
            Self::Any(others) => {
                for (i, other) in others.iter().enumerate() {
                    let before = if i == 0 { "" } else { " or " };
                    write!(f, "{before}({other})")?;
                }
                Ok(())
            }
        }
    }
}

/// What it asks for, in words
impl<R: fmt::Display> fmt::Display for Finder<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.conditions.is_empty() {
            return f.write_str("any");
        }
        for (i, condition) in self.conditions.iter().enumerate() {
            let before = if i == 0 { "" } else { ", " };
            write!(f, "{before}{condition}")?;
        }
        Ok(())
    }
}

/// The order of an ordered search
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FinderOrder {
    /// By area or length
    Largest,
    /// By area or length
    Smallest,
    /// By the center, farthest along the direction first. `Farthest(Direction::Z)` gives the
    /// highest
    Farthest(Direction),
    /// By the distance of the nearest point
    Nearest(V3),
}

/// What an order can compare
struct Sizes<'a> {
    size: f64,
    center: V3,
    distance_to: &'a dyn Fn(V3) -> f64,
}

impl FinderOrder {
    fn check(self) -> Result<(), InspectError> {
        match self {
            Self::Nearest(p) => check_place(p),
            Self::Largest | Self::Smallest | Self::Farthest(_) => Ok(()),
        }
    }

    /// The key of a part. The smallest comes first
    fn key(self, of: &Sizes<'_>) -> f64 {
        match self {
            Self::Largest => -of.size,
            Self::Smallest => of.size,
            Self::Farthest(way) => -of.center.dot(way.vector()),
            Self::Nearest(p) => (of.distance_to)(p),
        }
    }
}

/// Parts with a key, the smallest first. Equal ones keep their order
struct Ordered<T>(Vec<(f64, T)>);

impl<T> Ordered<T> {
    fn new(mut keyed: Vec<(f64, T)>) -> Self {
        keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
        Self(keyed)
    }

    /// All in order. Fails with `NotFound` when there are none
    fn all(self) -> Result<Vec<T>, InspectError> {
        if self.0.is_empty() {
            return Err(NotFound.into());
        }
        Ok(self.0.into_iter().map(|(_, x)| x).collect())
    }

    /// The first. Fails when the second is as good, since the choice would be chance
    fn first(self) -> Result<T, InspectError> {
        let mut all = self.0.into_iter();
        let (best, first) = all.next().ok_or(NotFound)?;
        match all.next() {
            Some((next, _)) if next - best <= 1e-9 * best.abs().max(1.0) => Err(Several.into()),
            _ => Ok(first),
        }
    }
}

/// A size and how far it may be off, both checked
#[derive(Clone, Copy)]
pub(crate) struct NearSize {
    pub(crate) size: f64,
    slack: f64,
}

impl NearSize {
    pub(crate) fn new(size: f64, slack: f64) -> Result<Self, InspectError> {
        check_size(size)?;
        check_size(slack)?;
        Ok(Self { size, slack })
    }

    pub(crate) fn fits(self, found: f64) -> bool {
        (found - self.size).abs() <= self.slack
    }
}

fn check_size(x: f64) -> Result<(), InspectError> {
    if (0.0..=f64::MAX).contains(&x) {
        Ok(())
    } else {
        Err(BadNumber.into())
    }
}

/// An angle from 0 to 180 degrees, in radians
pub(crate) fn checked_angle(degrees: f64) -> Result<f64, InspectError> {
    if (0.0..=180.0).contains(&degrees) {
        Ok(degrees * std::f64::consts::PI / 180.0)
    } else {
        Err(BadNumber.into())
    }
}

pub(crate) fn check_place(p: V3) -> Result<(), InspectError> {
    if p.is_in_reach() {
        Ok(())
    } else {
        Err(BadNumber.into())
    }
}

/// The box with two opposite corners, a little larger
pub(crate) fn checked_box(a: V3, b: V3) -> Result<Bounds, InspectError> {
    check_place(a)?;
    check_place(b)?;
    Ok(Bounds::of(&[a, b]).grown(PLACE))
}

pub(crate) fn is_in(room: Bounds, p: V3) -> bool {
    room.touches(Bounds::point(p))
}

fn is_on(plane: Plane, p: V3) -> bool {
    (p - plane.origin()).dot(plane.normal().vector()).abs() <= PLACE
}

fn in_degrees(radians: f64) -> f64 {
    radians * 180.0 / std::f64::consts::PI
}

/// The angle between the lines along two unit vectors, in radians
fn angle_of_lines(a: V3, b: V3) -> f64 {
    let turn = angle_between(a, b);
    turn.min(std::f64::consts::PI - turn)
}

/// Parts of a list, which all have to be of this solid
fn own_ids<P, I>(
    list: &[P],
    own: impl Fn(&P) -> Result<I, InspectError>,
) -> Result<Vec<I>, InspectError> {
    if list.is_empty() {
        return Err(Empty.into());
    }
    list.iter().map(own).collect()
}

/// The parts of a table that fit
fn fitting<'t, I: Id, P>(all: &'t Table<I, P>, test: &Test<'_, P>) -> impl Iterator<Item = &'t P> {
    all.iter().filter(move |x| test(x))
}
