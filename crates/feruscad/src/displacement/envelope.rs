//! All places where parts with play can be

use std::fmt;

use feruscad_kernel::{Affine, PartTrack, V3, v3};
use feruscad_units::Length;

use super::offset::Offset;
use super::reach::{farthest, swept_lever};
use super::source::{BearingPlay, LoadDisplacement, PlayFrame, PlaySource, ShaftClearance};
use crate::bounds::Bounds3;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::part::Part;
use crate::place::Move;

/// The names of the parts that a [`PlayEnvelope`] is about: one name, several, or a [`Part`]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayParts(Vec<String>);

/// The reasons why the parts of a [`PlayEnvelope`] are off: one, or several that add up
#[derive(Clone, Debug, PartialEq)]
pub struct PlaySources(Vec<PlaySource>);

/// Where parts can be that one bearing, shaft or load lets go somewhere else, or several of them
///
/// The parts of one envelope hold together and go to the same place, such as a rotor with its shaft.
/// The sources add up in their order, which goes from the part to the ground. Those that go along with
/// the part come first, whatever the order says
///
/// ```
/// use feruscad::{BearingPlay, Direction, LoadDisplacement, PlayEnvelope, Point3, Solid, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// let bearing = BearingPlay::new(Direction::Z, mm(0.1))?;
/// let sags = LoadDisplacement::toward((mm(0.0), mm(0.0), mm(-0.05)))?;
/// let loose = PlayEnvelope::new(["rotor", "shaft"], bearing)?.and(sags);
///
/// let rotor = Solid::cylinder(mm(5.0), mm(10.0), Point3::ORIGIN)?;
/// let most = loose.max_point_shift(rotor.bounds());
/// assert!((most - mm(0.15)).abs() < mm(1e-9));
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct PlayEnvelope {
    parts: Vec<String>,
    sources: Vec<PlaySource>,
}

impl From<&str> for PlayParts {
    fn from(name: &str) -> Self {
        Self(vec![name.to_owned()])
    }
}

impl From<&Part> for PlayParts {
    fn from(part: &Part) -> Self {
        part.name().as_str().into()
    }
}

impl From<&[&str]> for PlayParts {
    fn from(names: &[&str]) -> Self {
        Self(names.iter().map(|&n| n.to_owned()).collect())
    }
}

impl<const N: usize> From<[&str; N]> for PlayParts {
    fn from(names: [&str; N]) -> Self {
        names[..].into()
    }
}

impl<const N: usize> From<&[&str; N]> for PlayParts {
    fn from(names: &[&str; N]) -> Self {
        names[..].into()
    }
}

impl From<Vec<String>> for PlayParts {
    fn from(names: Vec<String>) -> Self {
        Self(names)
    }
}

macro_rules! one_source {
    ($($name:ty),+) => {$(
        impl From<$name> for PlaySources {
            fn from(own: $name) -> Self {
                Self(vec![own.into()])
            }
        }
    )+};
}

one_source!(PlaySource, BearingPlay, ShaftClearance, LoadDisplacement);

impl<const N: usize> From<[PlaySource; N]> for PlaySources {
    fn from(all: [PlaySource; N]) -> Self {
        Self(all.to_vec())
    }
}

impl From<Vec<PlaySource>> for PlaySources {
    fn from(all: Vec<PlaySource>) -> Self {
        Self(all)
    }
}

impl PlayEnvelope {
    /// The parts with these names, and what lets them go. A name that comes twice is refused, and so is
    /// an envelope without parts or without a source
    pub fn new(parts: impl Into<PlayParts>, sources: impl Into<PlaySources>) -> Result<Self> {
        let (PlayParts(parts), PlaySources(sources)) = (parts.into(), sources.into());
        let empty = |reason: &str| Err(Fault::new(FaultCode::BadCount, "play", reason));
        if parts.is_empty() {
            return empty("play is that of a part, and this one names none");
        }
        if sources.is_empty() {
            return empty("nothing says how far the parts are off");
        }
        for (i, name) in parts.iter().enumerate() {
            if parts[..i].contains(name) {
                let reason = "the same play names this part twice";
                let subject = format!("part {name}");
                return Err(Fault::new(FaultCode::NameTaken, subject, reason));
            }
        }
        Ok(Self { parts, sources })
    }

    /// The same with another reason to be off, on top of those that it has
    #[must_use]
    pub fn and(mut self, source: impl Into<PlaySource>) -> Self {
        self.sources.push(source.into());
        self
    }

    /// The names of the parts
    pub fn parts(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().map(String::as_str)
    }

    /// What lets them go, in the order in which it was added
    pub fn sources(&self) -> &[PlaySource] {
        &self.sources
    }

    /// The most that this moves any point inside of a box, with all sources at their worst together
    ///
    /// This is a proven bound for everything that the envelope allows, and not only for its extreme
    /// places. The part turns by its tilt around the pivot, which moves its farthest corner by twice its
    /// distance from there times the sine of half of the tilt
    ///
    /// The box is where the part is modeled. A check over a [`Motion`](crate::Motion) follows the part
    /// along its way, where it can get farther from an axis that stays in the world
    pub fn max_point_shift(&self, solid: Bounds3) -> Length {
        let corners = corners(solid);
        let most = self.in_order().fold(0.0, |total, s| {
            total + s.most_shift(farthest(&corners, |p| s.lever(p)) + total)
        });
        Length::mm(most)
    }

    /// Places at the edge of what the envelope allows, for a part that stands still and fills a box:
    /// each kind of play alone and to all sides, and the corners at which all of them push one way
    ///
    /// These are the places that a check looks at where [`PlayEnvelope::max_point_shift`] is too much to
    /// prove a gap. There are others between them, so no list of them proves anything
    pub fn extreme_poses(&self, solid: Bounds3) -> Vec<Move> {
        let corners = corners(solid);
        let mut all: Vec<Offset> = Vec::new();
        for pose in self.singles().into_iter().chain(probes().map(|way| {
            self.aimed(
                support(&corners, way),
                Affine::IDENTITY,
                Affine::IDENTITY,
                way,
            )
        })) {
            let is_known = pose.is_near(Offset::NONE) || all.iter().any(|p| p.is_near(pose));
            if !is_known {
                all.push(pose);
            }
        }
        all.into_iter()
            .map(|pose| Move(pose.around(Affine::IDENTITY)))
            .collect()
    }

    pub(super) fn holds(&self, name: &str) -> bool {
        self.parts.iter().any(|p| p == name)
    }

    /// Whether anything of it goes along with the parts
    pub(super) fn goes_along(&self) -> bool {
        self.sources.iter().any(|s| s.frame() == PlayFrame::Part)
    }

    fn of_frame(&self, frame: PlayFrame) -> impl Iterator<Item = &PlaySource> {
        self.sources.iter().filter(move |s| s.frame() == frame)
    }

    /// The order in which the sources move a part
    fn in_order(&self) -> impl Iterator<Item = &PlaySource> {
        self.of_frame(PlayFrame::Part)
            .chain(self.of_frame(PlayFrame::World))
    }

    /// The most that this moves any of the points of a part at any place of the drive, in mm
    ///
    /// A source finds the part where the ones before it left it, so its lever can be longer by as much
    /// as those moved the part
    pub(super) fn most_shift(
        &self,
        points: &[V3],
        track: &PartTrack,
        range: Option<[f64; 2]>,
    ) -> Result<f64> {
        let mut total = 0.0;
        for source in self.of_frame(PlayFrame::Part) {
            total += source.most_shift(farthest(points, |p| source.lever(p)) + total);
        }
        for source in self.of_frame(PlayFrame::World) {
            total += source.most_shift(swept_lever(source, points, track, range)? + total);
        }
        Ok(total)
    }

    /// The place that carries a point of the modeled part farthest toward `way`, which is seen in the
    /// world when the drive has taken the part to `place`
    pub(super) fn aimed(&self, p: V3, place: Affine, back: Affine, way: V3) -> Offset {
        let mut offset = Offset::NONE;
        let (mut p, own) = (p, back.vector(way));
        for source in self.of_frame(PlayFrame::Part) {
            let by = source.toward(p, own);
            offset.before = offset.before.then(by);
            p = by.point(p);
        }
        p = place.point(p);
        for source in self.of_frame(PlayFrame::World) {
            let by = source.toward(p, way);
            offset.after = offset.after.then(by);
            p = by.point(p);
        }
        offset
    }

    /// The extreme places of each source alone
    pub(super) fn singles(&self) -> Vec<Offset> {
        let offset = |frame: PlayFrame, by: Affine| match frame {
            PlayFrame::Part => Offset {
                before: by,
                ..Offset::NONE
            },
            PlayFrame::World => Offset {
                after: by,
                ..Offset::NONE
            },
        };
        self.in_order()
            .flat_map(|s| s.extremes().into_iter().map(|by| offset(s.frame(), by)))
            .collect()
    }
}

fn corners(solid: Bounds3) -> [V3; 8] {
    let ends = [solid.0.low, solid.0.high];
    std::array::from_fn(|k| v3(ends[k & 1].x, ends[(k >> 1) & 1].y, ends[(k >> 2) & 1].z))
}

/// The ways to the faces, the edges and the corners of a cube
pub(super) fn probes() -> impl Iterator<Item = V3> {
    let steps = || [-1.0, 0.0, 1.0].into_iter();
    steps()
        .flat_map(move |x| steps().flat_map(move |y| steps().map(move |z| v3(x, y, z))))
        .filter(|way| way.len() > 0.0)
        .map(V3::unit)
}

/// The point that is farthest that way
pub(super) fn support(points: &[V3], way: V3) -> V3 {
    let far = |p: &&V3| p.dot(way);
    let found = points.iter().max_by(|a, b| far(a).total_cmp(&far(b)));
    found.copied().unwrap_or(v3(0.0, 0.0, 0.0))
}

impl fmt::Display for PlayEnvelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sources: Vec<String> = self.in_order().map(ToString::to_string).collect();
        write!(
            f,
            "{}: {}",
            self.parts.join(" with "),
            sources.join(", and ")
        )
    }
}

impl Digested for PlayEnvelope {
    fn digest_into(&self, d: &mut Digester) {
        let Self { parts, sources } = self;
        d.all(&[parts, sources]);
    }
}
