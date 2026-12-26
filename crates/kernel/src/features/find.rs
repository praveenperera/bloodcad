//! Descriptions of features, and the search for what fits them

use std::fmt;
use std::ops::Deref;

use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{NotFound, Several},
};
use crate::plane::Direction;
use crate::topology::finder::words::{Inside, UpTo};
use crate::topology::finder::{NearSize, PLACE, check_place, checked_angle, checked_box, is_in};
use crate::topology::short::{Short, ShortPlace};
use crate::topology::{
    Finder, Found, NearMiss, Rule, Size, SizeGap, Test, Topology, angle_between,
};
use crate::vector::V3;

use super::{Feature, FeatureKind, RoundRow};

/// How far a size may be off when nothing else is asked for, in mm. A coarse file moves a radius by
/// a few thousandths
const SLACK: f64 = 0.01;

/// The features of one solid, for more than one question about them
///
/// It is a list in the order of their numbers
#[derive(Clone, Debug)]
pub struct Features<'t, 's> {
    pub(super) t: &'t Topology<'s>,
    pub(super) all: Vec<Feature>,
    pub(super) rows: Vec<RoundRow>,
}

impl Deref for Features<'_, '_> {
    type Target = [Feature];
    fn deref(&self) -> &[Feature] {
        &self.all
    }
}

impl IntoIterator for Features<'_, '_> {
    type Item = Feature;
    type IntoIter = std::vec::IntoIter<Feature>;
    fn into_iter(self) -> Self::IntoIter {
        self.all.into_iter()
    }
}

impl<'f> IntoIterator for &'f Features<'_, '_> {
    type Item = &'f Feature;
    type IntoIter = std::slice::Iter<'f, Feature>;
    fn into_iter(self) -> Self::IntoIter {
        self.all.iter()
    }
}

impl Features<'_, '_> {
    /// All holes and shafts with all their widths, each once
    ///
    /// [`Feature::row`] has them by feature, and none for a chamfer, also where that is a cone
    pub fn rows(&self) -> &[RoundRow] {
        &self.rows
    }

    /// The features that fit, in their order
    pub fn find(&self, finder: &FeatureFinder) -> Result<Found<&Feature>, InspectError> {
        let test = finder.test(self.t)?;
        Ok(self.all.iter().filter(|x| test(x)).collect())
    }

    /// The only feature that fits. Fails with `NotFound` or `Several`
    pub fn one(&self, finder: &FeatureFinder) -> Result<&Feature, InspectError> {
        self.find(finder)?.one()
    }

    /// The feature that fits and whose place is closest to `place`. Fails with `Several` when two
    /// are equally close
    ///
    /// The place of a hole is the middle of its mouth, so a point that was read off a picture leads
    /// to it
    pub fn nearest(&self, finder: &FeatureFinder, place: V3) -> Result<&Feature, InspectError> {
        check_place(place)?;
        let (mut best, mut next): (Option<(&Feature, f64)>, f64) = (None, f64::INFINITY);
        for &x in self.find(finder)?.as_slice() {
            let gap = (x.at() - place).len();
            let Some((_, least)) = best else {
                best = Some((x, gap));
                continue;
            };
            next = next.min(gap.max(least));
            if gap < least {
                best = Some((x, gap));
            }
        }
        let (x, least) = best.ok_or(NotFound)?;
        if next - least <= PLACE {
            return Err(Several.at(place));
        }
        Ok(x)
    }

    /// The feature with a number of the list, from 1. Fails with `NotFound`
    pub fn numbered(&self, number: usize) -> Result<&Feature, InspectError> {
        let row = number.checked_sub(1).ok_or(NotFound)?;
        self.all.get(row).ok_or_else(|| NotFound.into())
    }

    /// The feature that comes nearest to a description. Nothing when a feature fits
    pub fn near_miss(
        &self,
        finder: &FeatureFinder,
    ) -> Result<Option<NearMiss<'_, Feature>>, InspectError> {
        finder.near_miss(self.t, &self.all)
    }
}

/// A description of features
///
/// `FeatureFinder::new().holes().with_radius(2.1)` describes the holes of 4.2 mm.
/// [`Features::find`] and its relatives apply it
pub type FeatureFinder = Finder<FeatureRule>;

/// The kinds of feature without their sizes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureShape {
    /// A round hole
    Hole,
    /// A slot with round ends
    Slot,
    /// Another hole with upright walls
    Pocket,
    /// A round pin
    Boss,
    /// Another block on a flat face
    Post,
    /// A rounded edge, also an inner one
    Round,
    /// An edge that was cut off, also an inner one
    Chamfer,
    /// The side of a cone
    Cone,
    /// A ball or a part of one
    Ball,
    /// A ring or a bent pipe
    Ring,
    /// Part of a cylinder that is neither a hole nor a rounded edge
    Arc,
}

/// What a finder asks of a feature
#[derive(Clone, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum FeatureRule {
    /// Its kind
    Is(FeatureShape),
    /// The radius of a hole, boss, round, ball or arc, or half the width of a slot. Other kinds
    /// have none
    Radius { size: f64, slack: f64 },
    /// Its axis runs along `way` or against it, up to `degrees` off
    Along { way: Direction, degrees: f64 },
    /// Its place, as [`Feature::at`] gives it, to within `slack` mm
    At { place: V3, slack: f64 },
    /// Its place lies in a box, given by any two opposite corners
    Within(V3, V3),
    /// It is a hole, slot or pocket that goes through the part, or one with a floor
    Through(bool),
}

impl FeatureFinder {
    /// Round holes
    #[must_use]
    pub fn holes(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Hole))
    }

    /// Slots with round ends
    #[must_use]
    pub fn slots(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Slot))
    }

    /// Other holes with upright walls
    #[must_use]
    pub fn pockets(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Pocket))
    }

    /// Round pins
    #[must_use]
    pub fn bosses(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Boss))
    }

    /// Other blocks on a flat face
    #[must_use]
    pub fn posts(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Post))
    }

    /// Rounded edges, inner ones too
    #[must_use]
    pub fn rounds(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Round))
    }

    /// Edges that were cut off, inner ones too
    #[must_use]
    pub fn chamfers(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Chamfer))
    }

    /// Balls and parts of them
    #[must_use]
    pub fn balls(self) -> Self {
        self.with(FeatureRule::Is(FeatureShape::Ball))
    }

    /// Holes, bosses, rounds, balls and arcs of this radius in mm, and slots of twice that width,
    /// to within 0.01 mm. Other kinds have none
    #[must_use]
    pub fn with_radius(self, size: f64) -> Self {
        self.with(FeatureRule::Radius { size, slack: SLACK })
    }

    /// Features whose axis runs along a direction or against it, up to `degrees` off
    #[must_use]
    pub fn along(self, way: Direction, degrees: f64) -> Self {
        self.with(FeatureRule::Along { way, degrees })
    }

    /// Features at a place, as [`Feature::at`] gives it, to within 0.01 mm
    #[must_use]
    pub fn at(self, place: V3) -> Self {
        self.with(FeatureRule::At {
            place,
            slack: SLACK,
        })
    }

    /// Features whose place lies in a box, given by any two opposite corners
    #[must_use]
    pub fn within(self, a: V3, b: V3) -> Self {
        self.with(FeatureRule::Within(a, b))
    }

    /// Holes, slots and pockets that go through the part
    #[must_use]
    pub fn through(self) -> Self {
        self.with(FeatureRule::Through(true))
    }

    /// Holes, slots and pockets with a floor
    #[must_use]
    pub fn blind(self) -> Self {
        self.with(FeatureRule::Through(false))
    }
}

impl FeatureKind {
    /// The kind without its sizes
    pub fn shape(self) -> FeatureShape {
        match self {
            Self::Hole { .. } => FeatureShape::Hole,
            Self::Slot { .. } => FeatureShape::Slot,
            Self::Pocket { .. } => FeatureShape::Pocket,
            Self::Boss { .. } => FeatureShape::Boss,
            Self::Post { .. } => FeatureShape::Post,
            Self::Round { .. } => FeatureShape::Round,
            Self::Chamfer { .. } => FeatureShape::Chamfer,
            Self::Cone { .. } => FeatureShape::Cone,
            Self::Ball { .. } => FeatureShape::Ball,
            Self::Ring { .. } => FeatureShape::Ring,
            Self::Arc { .. } => FeatureShape::Arc,
        }
    }

    /// The radius of a hole, boss, round, ball or arc, and half the width of a slot. Other kinds
    /// have none
    pub fn radius(self) -> Option<f64> {
        match self {
            Self::Hole { radius, .. }
            | Self::Boss { radius, .. }
            | Self::Round { radius, .. }
            | Self::Ball { radius, .. }
            | Self::Arc { radius, .. } => Some(radius),
            Self::Slot { width, .. } => Some(width / 2.0),
            Self::Pocket { .. }
            | Self::Post { .. }
            | Self::Chamfer { .. }
            | Self::Cone { .. }
            | Self::Ring { .. } => None,
        }
    }
}

impl Rule for FeatureRule {
    type Part = Feature;

    fn sizes(&self, _t: &Topology<'_>, x: &Feature) -> Option<SizeGap> {
        let (found, wanted) = match *self {
            Self::Radius { size, .. } => (x.kind().radius()?, size),
            Self::At { place, .. } => ((x.at() - place).len(), 0.0),
            Self::Is(_) | Self::Along { .. } | Self::Within(..) | Self::Through(_) => return None,
        };
        Some(SizeGap {
            found: Size::Length(found),
            wanted: Size::Length(wanted),
        })
    }

    fn test<'a>(&'a self, _t: &'a Topology<'_>) -> Result<Test<'a, Feature>, InspectError> {
        Ok(match *self {
            Self::Is(shape) => Box::new(move |x| x.kind().shape() == shape),
            Self::Radius { size, slack } => {
                let near = NearSize::new(size, slack)?;
                Box::new(move |x| x.kind().radius().is_some_and(|r| near.fits(r)))
            }
            Self::Along { way, degrees } => {
                checked_angle(degrees)?;
                Box::new(move |x| {
                    x.axis().is_some_and(|d| {
                        let turn = angle_between(d.vector(), way.vector());
                        let off = turn * 180.0 / std::f64::consts::PI;
                        off.min(180.0 - off) <= degrees
                    })
                })
            }
            Self::At { place, slack } => {
                check_place(place)?;
                let near = NearSize::new(0.0, slack)?;
                Box::new(move |x| near.fits((x.at() - place).len()))
            }
            Self::Within(a, b) => {
                let room = checked_box(a, b)?;
                Box::new(move |x| is_in(room, x.at()))
            }
            Self::Through(yes) => Box::new(move |x| x.kind().goes_through() == Some(yes)),
        })
    }
}

/// The word for one of them
impl fmt::Display for FeatureShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Hole => "a hole",
            Self::Slot => "a slot",
            Self::Pocket => "a pocket",
            Self::Boss => "a boss",
            Self::Post => "a post",
            Self::Round => "a rounded edge",
            Self::Chamfer => "a chamfer",
            Self::Cone => "a cone",
            Self::Ball => "a ball",
            Self::Ring => "a ring",
            Self::Arc => "an arc",
        })
    }
}

/// What it asks for, to go behind "a feature that is"
impl fmt::Display for FeatureRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Is(shape) => shape.fmt(f),
            Self::Radius { size, .. } => write!(f, "of radius {} mm", Short(size)),
            Self::Along { way, degrees } => {
                write!(f, "along {}{}", ShortPlace(way.vector()), UpTo(degrees))
            }
            Self::At { place, .. } => write!(f, "at {}", ShortPlace(place)),
            Self::Within(a, b) => write!(f, "{}", Inside(a, b)),
            Self::Through(true) => f.write_str("open at both ends"),
            Self::Through(false) => f.write_str("closed by a floor"),
        }
    }
}
