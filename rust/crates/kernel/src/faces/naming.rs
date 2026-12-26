//! Giving names to faces, and finding the faces behind a name

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use super::names::{FacePart, NamePlace, NameRow, numbers_in_use};
use super::{END_FACE, FaceNumber, Faces, START_FACE};
use crate::chosen::{ChosenEdges, ChosenFaces};
use crate::ids::{Id, Side, Table, Triangle};
use crate::inspect_error::{InspectError, InspectErrorKind::NoSuchName};
use crate::nearest::Nearby;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::topology::{Face, Topology};
use crate::vector::V3;

/// The name of a feature, or of one part of it
///
/// It holds no solid and stays right for every size of a model, so a model can keep it as a
/// constant of its own
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FaceName {
    feature: Arc<str>,
    part: FacePart,
}

impl FaceName {
    /// All faces of the feature with this name
    pub fn feature(name: &str) -> Self {
        Self {
            feature: name.into(),
            part: FacePart::All,
        }
    }

    fn part(&self, part: FacePart) -> Self {
        Self {
            feature: self.feature.clone(),
            part,
        }
    }

    /// The face where the sweep of the feature starts, such as the bottom of a box
    #[must_use]
    pub fn start(&self) -> Self {
        self.part(FacePart::Start)
    }

    /// The face where the sweep of the feature ends, such as the top of a box or the floor of a
    /// hole
    #[must_use]
    pub fn end(&self) -> Self {
        self.part(FacePart::End)
    }

    /// Wall `n`, counted from 0 as by [`FaceNumber::wall`]. `of` says how many there are
    ///
    /// A box has four: front, right, back and left. A cylinder, cone, ball or ring has one. When a
    /// size changes how many sides an outline has, the name fails with `OtherSides` and does not
    /// lead to a neighbor
    #[must_use]
    pub fn side(&self, n: usize, of: usize) -> Self {
        self.part(FacePart::Side { n, of })
    }

    /// The feature without the part
    pub fn feature_name(&self) -> &str {
        &self.feature
    }

    fn fits(&self, row: &NameRow) -> bool {
        self.part == FacePart::All || self.part == row.part
    }

    fn fails(&self, kind: FaceNameErrorKind) -> FaceNameError {
        FaceNameError {
            name: self.clone(),
            kind,
        }
    }
}

/// The feature and the part in words
impl fmt::Display for FaceName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.feature)?;
        match self.part {
            FacePart::All => Ok(()),
            FacePart::Start => f.write_str(" start"),
            FacePart::End => f.write_str(" end"),
            FacePart::Side { n, of } => write!(f, " side {n} of {of}"),
        }
    }
}

/// Why a name could not be given, or does not lead to a face
#[derive(Clone, Debug, PartialEq)]
pub struct FaceNameError {
    /// The feature with the part that was asked for
    pub name: FaceName,
    /// What is wrong
    pub kind: FaceNameErrorKind,
}

/// What is wrong with a name of a face
#[derive(Clone, Debug, PartialEq)]
pub enum FaceNameErrorKind {
    /// A name without letters
    Blank,
    /// The solid has a feature of this name already. Copies of one feature, as from a pattern, may
    /// share a name
    Taken,
    /// The faces were chosen on another solid
    Foreign,
    /// The solid does not begin with the faces of the solid that it should be an edit of
    NotAnEdit,
    /// The edit has no face that the solid before it did not have
    NoNewFace,
    /// Sides are counted from 0, so an outline of 8 sides has side 0 to 7
    BadSide,
    /// Nobody gave the solid this name
    Unknown {
        /// The names that it has
        known: Vec<Arc<str>>,
    },
    /// The feature has no such part. Only a sweep or a primitive that gets its name before any
    /// change has parts, and a ball has no start and no end
    NoParts,
    /// The outline has another number of sides than the name says, so its sides may be others too
    OtherSides {
        /// How many it has
        sides: usize,
    },
    /// The solid had the face, and nothing is left of it
    Gone,
    /// The name leads to more than one face, or to several surfaces where one was asked for
    Several {
        /// To how many
        count: usize,
    },
    /// The face is flush with a neighbor and forms one face with it
    ///
    /// `named_surface` fails with it only when that face got smaller since, as the part with the
    /// name may have gone away
    Joined {
        /// The other names on that face, if it has any
        with: Vec<Arc<str>>,
    },
    /// Only triangles tell where the face is, as for a free shape or a round face from a file
    NotExact,
    /// Both faces are there, and do not meet
    Apart {
        /// The second face
        other: FaceName,
    },
    /// The faces of the solid cannot be told apart
    Inspect(InspectError),
}

impl fmt::Display for FaceNameErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Blank => "a name needs letters",
            Self::Taken => "the solid has a feature of this name already",
            Self::Foreign => "the faces were chosen on another solid",
            Self::NotAnEdit => "the solid does not begin with the faces of the one before",
            Self::NoNewFace => "the edit has no new face",
            Self::BadSide => {
                "sides are counted from 0, so the last one is one less than their number"
            }
            Self::Unknown { known } if known.is_empty() => "the solid has no names",
            Self::Unknown { known } => {
                return write!(f, "the solid has no such name, only {}", known.join(", "));
            }
            Self::NoParts => "the feature has no such part",
            Self::OtherSides { sides } => return write!(f, "the outline has {sides} sides"),
            Self::Gone => "nothing is left of the face",
            Self::Several { count } => return write!(f, "the name leads to {count} faces"),
            Self::Joined { with } if with.is_empty() => {
                "the face is flush with a neighbor and forms one face with it"
            }
            Self::Joined { with } => {
                return write!(f, "the face forms one face with {}", with.join(", "));
            }
            Self::NotExact => "only triangles tell where the face is",
            Self::Apart { other } => return write!(f, "the face does not meet {other}"),
            Self::Inspect(e) => return e.fmt(f),
        };
        f.write_str(text)
    }
}

impl fmt::Display for FaceNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.kind)
    }
}

impl std::error::Error for FaceNameError {}

/// More places than this tell nothing new about whether a solid begins with a free shape
const FREE_PLACES: usize = 2000;

/// How far an edit may leave a free face from where it was, in mm, which is more than cleaning does
const FREE_SLACK: f64 = 1e-4;

/// A chosen face: the number it has now, and the one of the face that it was a part of
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SplitFace {
    pub(crate) now: FaceNumber,
    pub(crate) was: FaceNumber,
}

impl Faces {
    /// Gives the chosen triangles face numbers of their own wherever only a part of a face is
    /// chosen, behind all others and with the same surface, names and error
    pub(crate) fn split(&mut self, chosen: &[Triangle]) -> Vec<SplitFace> {
        let count = self.face_count();
        let mut left = Table::filled(count, 0usize);
        for &f in &self.of {
            left[f] += 1;
        }
        let mut is_chosen = Table::filled(count, false);
        for &t in chosen {
            left[self.of[t]] -= 1;
            is_chosen[self.of[t]] = true;
        }
        let mut now: Table<FaceNumber, FaceNumber> = self.geometries.ids().collect();
        let mut out = Vec::new();
        for was in now.ids().filter(|&f| is_chosen[f]) {
            if left[was] > 0 {
                now[was] = self.add_geometry(self.geometry(was).clone());
                self.blur.copy(was, now[was]);
                // the walls are no longer those that a sweep counted
                self.sides = None;
            }
            out.push(SplitFace { now: now[was], was });
        }
        for &t in chosen {
            self.give(t, now[self.of[t]]);
        }
        let moved = |r: &NameRow| {
            let n = r.place.number()?;
            (now[n] != n).then(|| r.at(r.place.on(now[n])))
        };
        let more: Vec<NameRow> = self.names.iter().filter_map(moved).collect();
        self.names.extend(more);
        out
    }

    /// Adds a row for each face that does not have this name yet
    fn name(&mut self, faces: impl IntoIterator<Item = FaceNumber>, feature: &Arc<str>) {
        let mut has = Table::filled(self.face_count(), false);
        for r in &self.names {
            if let NamePlace::Whole(n) = r.place
                && r.feature == *feature
                && r.part == FacePart::All
            {
                has[n] = true;
            }
        }
        let fresh = faces.into_iter().filter(|&f| !has[f]);
        self.names.extend(fresh.map(|f| NameRow {
            feature: feature.clone(),
            part: FacePart::All,
            place: NamePlace::Whole(f),
        }));
    }
}

/// The names in alphabetical order, each once
fn sorted_names<'a>(all: impl Iterator<Item = &'a NameRow>) -> Vec<Arc<str>> {
    let mut out: Vec<Arc<str>> = all.map(|r| r.feature.clone()).collect();
    out.sort();
    out.dedup();
    out
}

fn middle([a, b, c]: [V3; 3]) -> V3 {
    (a + b + c) * (1.0 / 3.0)
}

impl Solid {
    /// Names every face of the solid
    ///
    /// Do this before the solid is joined to others or cut out of them. Moves, Booleans and the
    /// other edits then keep the name on the faces. When a sweep or a primitive gets its name
    /// before anything but a move changed it, [`FaceName::start`], [`FaceName::end`] and
    /// [`FaceName::side`] name its parts too
    pub fn named(&self, name: &str) -> Result<Self, FaceNameError> {
        let name = self.free_name(name)?;
        let mut faces = self.faces().clone();
        let part = |f: FaceNumber| match faces.sides {
            None => FacePart::All,
            Some(_) if f == START_FACE => FacePart::Start,
            Some(_) if f == END_FACE => FacePart::End,
            Some(of) => FacePart::Side { n: f.row() - 2, of },
        };
        let used = numbers_in_use(&faces.of, self.face_count());
        let rows: Vec<NameRow> = used
            .ids()
            .filter(|&f| used[f])
            .map(|f| NameRow {
                feature: name.feature.clone(),
                part: part(f),
                place: NamePlace::Whole(f),
            })
            .collect();
        faces.names.extend(rows);
        Ok(self.clone().with_faces(faces))
    }

    /// Names the faces that edits added to `before`, such as the walls of a pocket
    ///
    /// Fails with `NotAnEdit` when the solid does not begin with the faces of `before`, as after a
    /// move. A piece of an old face that [`Solid::with_faces_named`] split off is not new
    pub fn with_new_faces_named(&self, name: &str, before: &Self) -> Result<Self, FaceNameError> {
        let name = self.free_name(name)?;
        let old = before.face_count();
        let begins_alike = self.face_count() >= old
            && before.faces().geometries.ids().all(|f| {
                self.faces()
                    .surface(f)
                    .is_unchanged(before.faces().surface(f))
            });
        if !begins_alike || !self.keeps_free_faces(before) {
            return Err(name.fails(FaceNameErrorKind::NotAnEdit));
        }
        let used = numbers_in_use(&self.faces().of, self.face_count());
        let split = self.split_from(before);
        let fresh: Vec<FaceNumber> = used
            .ids()
            .skip(old)
            .filter(|&f| used[f] && !split[f])
            .collect();
        if fresh.is_empty() {
            return Err(name.fails(FaceNameErrorKind::NoNewFace));
        }
        let mut faces = self.faces().clone();
        faces.name(fresh, &name.feature);
        Ok(self.clone().with_faces(faces))
    }

    /// Which face numbers behind those of `before` only stand for a piece of one of its faces
    fn split_from(&self, before: &Self) -> Table<FaceNumber, bool> {
        let known = before.faces();
        let mut out: Table<FaceNumber, bool> = self
            .faces()
            .geometries
            .ids()
            .map(|f| {
                let surface = self.faces().surface(f);
                f.row() >= known.face_count()
                    && (surface.is_free()
                        || known.surfaces_iter().any(|x| x.is_flush_with(surface)))
            })
            .collect();
        if !out.iter().any(|&is| is) {
            return out;
        }
        // the same surface can also go on beside an old face, so all triangles have to lie where
        // one was
        let near = before.nearby();
        for t in self.triangles() {
            let f = self.faces().of[t];
            if out[f] {
                let at = middle(self.triangle(t));
                out[f] = (near.nearest(at) - at).len() <= LEVEL;
            }
        }
        out
    }

    /// Whether faces without an exact surface still lie on those of `before`, whose surfaces cannot
    /// tell
    fn keeps_free_faces(&self, before: &Self) -> bool {
        let faces = self.faces();
        let is_old_and_free = |t: &Triangle| {
            let f = faces.of[*t];
            f.row() < before.face_count() && faces.surface(f).is_free()
        };
        let free: Vec<Triangle> = self.triangles().filter(is_old_and_free).collect();
        if free.is_empty() {
            return true;
        }
        let near: Nearby<'_> = before.nearby();
        // another shape is off nearly everywhere, so many places spread over all faces are enough
        let step = 1 + free.len() / FREE_PLACES;
        free.iter().step_by(step).all(|&t| {
            let at = middle(self.triangle(t));
            (near.nearest(at) - at).len() <= FREE_SLACK
        })
    }

    /// Names chosen faces. When only a part of a face is chosen, that part gets a face number of
    /// its own
    ///
    /// Use it for a place that no step made on its own, and find it while the solid is still simple
    pub fn with_faces_named(
        &self,
        name: &str,
        chosen: &ChosenFaces,
    ) -> Result<Self, FaceNameError> {
        let name = self.free_name(name)?;
        let Ok(triangles) = chosen.triangles_on(self) else {
            return Err(name.fails(FaceNameErrorKind::Foreign));
        };
        Ok(self.tagged(triangles, &name.feature))
    }

    /// The same without a look at the names that are there. More faces can join a name this way
    pub(crate) fn tagged(&self, triangles: &[Triangle], feature: &Arc<str>) -> Self {
        let mut faces = self.faces().clone();
        let split = faces.split(triangles);
        faces.name(split.into_iter().map(|s| s.now), feature);
        self.clone().with_faces(faces)
    }

    /// The name of a new feature
    fn free_name(&self, name: &str) -> Result<FaceName, FaceNameError> {
        let feature = FaceName::feature(name);
        if name.trim().is_empty() {
            return Err(feature.fails(FaceNameErrorKind::Blank));
        }
        if self.faces().names.iter().any(|r| *r.feature == *name) {
            return Err(feature.fails(FaceNameErrorKind::Taken));
        }
        Ok(feature)
    }

    /// Every name that the solid knows, in alphabetical order. The faces of some can be gone
    pub fn face_names(&self) -> Vec<Arc<str>> {
        sorted_names(self.faces().names.iter())
    }

    /// The parts of a feature that are still there, whole or not, in the order in which they were made
    pub fn parts_of(&self, feature: &str) -> Vec<FaceName> {
        let here = self
            .faces()
            .names
            .iter()
            .filter(|r| *r.feature == *feature && r.place.number().is_some());
        let mut out: Vec<FaceName> = Vec::new();
        for r in here {
            let name = FaceName {
                feature: r.feature.clone(),
                part: r.part,
            };
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }

    /// The surface of a face with a name that has nothing left
    pub(crate) fn gone_surface(&self, name: &FaceName) -> Option<Surface> {
        let mut own = self
            .faces()
            .names
            .iter()
            .filter(|r| r.feature == name.feature);
        own.find_map(|r| match r.place {
            NamePlace::Gone(Some(was)) if name.fits(r) => self.surface(was),
            _ => None,
        })
    }

    /// The names that all of some faces have as a whole, in alphabetical order
    pub(crate) fn names_on(&self, faces: &[FaceNumber]) -> Vec<Arc<str>> {
        let mut wanted = Table::filled(self.face_count(), false);
        for &f in faces {
            wanted[f] = true;
        }
        let count = wanted.iter().filter(|&&is| is).count();
        // a face can have a name twice, once for a part and once as a whole
        let mut has: HashMap<&Arc<str>, HashSet<FaceNumber>> = HashMap::new();
        for r in &self.faces().names {
            if let NamePlace::Whole(n) = r.place
                && wanted[n]
            {
                has.entry(&r.feature).or_default().insert(n);
            }
        }
        let mut names = self.face_names();
        names.retain(|n| has.get(n).is_some_and(|on| on.len() == count));
        names
    }

    /// The rows behind a name whose faces are there, at least one
    fn rows_of(&self, name: &FaceName) -> Result<Vec<PlacedRow>, FaceNameError> {
        if let FacePart::Side { n, of } = name.part
            && n >= of
        {
            return Err(name.fails(FaceNameErrorKind::BadSide));
        }
        let is_own = |r: &&NameRow| r.feature == name.feature;
        let now;
        let mut own: Vec<&NameRow> = self.faces().names.iter().filter(is_own).collect();
        // only a part of a face needs a look at the areas
        if own
            .iter()
            .any(|r| matches!(r.place, NamePlace::Within { .. }))
        {
            now = self.rows_now();
            own = now.iter().filter(is_own).collect();
        }
        if own.is_empty() {
            let known = self.face_names();
            return Err(name.fails(FaceNameErrorKind::Unknown { known }));
        }
        if !own.iter().any(|r| name.fits(r)) {
            let sides = own.iter().find_map(|r| match (name.part, r.part) {
                (FacePart::Side { of, .. }, FacePart::Side { of: sides, .. }) if sides != of => {
                    Some(sides)
                }
                _ => None,
            });
            return Err(name.fails(match sides {
                Some(sides) => FaceNameErrorKind::OtherSides { sides },
                None => FaceNameErrorKind::NoParts,
            }));
        }
        let here: Vec<PlacedRow> = own
            .iter()
            .filter(|r| name.fits(r))
            .filter_map(|r| PlacedRow::of(r.place))
            .collect();
        if here.is_empty() {
            Err(name.fails(FaceNameErrorKind::Gone))
        } else {
            Ok(here)
        }
    }

    /// Which face numbers a name covers as a whole. Fails with `Joined` when it covers only a part
    /// of another one
    fn numbers_named(&self, name: &FaceName) -> Result<Table<FaceNumber, bool>, FaceNameError> {
        let mut out = Table::filled(self.face_count(), false);
        let rows = self.rows_of(name)?;
        for r in &rows {
            if r.covers == Covers::Whole {
                out[r.face] = true;
            }
        }
        match rows.iter().find(|r| !out[r.face]) {
            None => Ok(out),
            Some(r) => Err(self.joined(name, &[r.face])),
        }
    }

    /// The error for a name whose face is one with others
    fn joined(&self, name: &FaceName, faces: &[FaceNumber]) -> FaceNameError {
        let is_beside = |r: &&NameRow| {
            r.place.number().is_some_and(|n| faces.contains(&n)) && r.feature != name.feature
        };
        let with = sorted_names(self.faces().names.iter().filter(is_beside));
        name.fails(FaceNameErrorKind::Joined { with })
    }

    /// The exact surface that all faces behind a name lie on, to place a sketch, take a distance or
    /// find the axis of a hole
    ///
    /// It does not matter how many pieces are left, or whether a neighbor is flush with them. Fails
    /// with `Several` when the faces lie on more than one surface, with `NotExact` when only
    /// triangles tell where they are, and with `Joined` when the line to a neighbor is gone and the
    /// face of both got smaller, since the part with the name may have gone away
    pub fn named_surface(&self, name: &FaceName) -> Result<Surface, FaceNameError> {
        let rows = self.rows_of(name)?;
        let surface = |r: &PlacedRow| self.faces().surface(r.face);
        let mut seen = HashSet::new();
        let mut found: Vec<Surface> = Vec::new();
        for r in rows.iter().filter(|r| r.covers != Covers::Unsure) {
            // a free face is flush with nothing, not even with itself
            if seen.insert(r.face) && !found.iter().any(|f| f.is_flush_with(surface(r))) {
                found.push(surface(r));
            }
        }
        // a face that may be gone changes nothing only when it lies on the same surface
        for r in rows.iter().filter(|r| r.covers == Covers::Unsure) {
            let is_same = matches!(found[..], [only] if only.is_flush_with(surface(r)));
            if !is_same {
                return Err(self.joined(name, &[r.face]));
            }
        }
        match found[..] {
            [only] if only.is_free() => Err(name.fails(FaceNameErrorKind::NotExact)),
            [only] => Ok(only),
            _ => Err(name.fails(FaceNameErrorKind::Several { count: found.len() })),
        }
    }

    /// The faces behind a name in any number of pieces, for a color, a shell or another change
    ///
    /// These are the triangles of the feature alone, also where a neighbor is flush with them.
    /// Fails with `Joined` when the line between both is gone, as after
    /// [`Solid::with_flush_faces_joined`]
    pub fn choose_named(&self, name: &FaceName) -> Result<ChosenFaces, FaceNameError> {
        let wanted = self.numbers_named(name)?;
        let of = &self.faces().of;
        let triangles: Vec<Triangle> = self.triangles().filter(|&t| wanted[of[t]]).collect();
        self.choose_faces(&triangles)
            .map_err(|_| name.fails(FaceNameErrorKind::Gone))
    }

    /// The edges where two named faces meet, for a round or a chamfer
    ///
    /// Flush faces have no edge between them. Fails with `Apart` when both are there and share no
    /// edge
    pub fn named_edges(&self, a: &FaceName, b: &FaceName) -> Result<ChosenEdges, FaceNameError> {
        let (first, second) = (self.numbers_named(a)?, self.numbers_named(b)?);
        let faces = self.faces();
        let is_between = |&(h, &other): &(Side, &Side)| {
            let (own, across) = (faces.of[h.triangle()], faces.of[other.triangle()]);
            own != across
                && first[own]
                && second[across]
                && !faces.surface(own).is_flush_with(faces.surface(across))
        };
        let sides: Vec<Side> = self
            .pair()
            .numbered()
            .filter(is_between)
            .map(|(h, _)| h)
            .collect();
        self.choose_edges(&sides)
            .map_err(|_| a.fails(FaceNameErrorKind::Apart { other: b.clone() }))
    }
}

/// How much of a face a name covers
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Covers {
    Whole,
    /// Some part of it
    Within,
    /// Some part of it, unless that part went away
    Unsure,
}

/// A row of a name whose face is there
#[derive(Clone, Copy, Debug)]
struct PlacedRow {
    face: FaceNumber,
    covers: Covers,
}

impl PlacedRow {
    fn of(place: NamePlace) -> Option<Self> {
        let (face, covers) = match place {
            NamePlace::Whole(n) => (n, Covers::Whole),
            NamePlace::Within { face, .. } => (face, Covers::Within),
            NamePlace::Unsure(n) => (n, Covers::Unsure),
            NamePlace::Gone(_) => return None,
        };
        Some(Self { face, covers })
    }
}

impl Topology<'_> {
    /// The face behind a name, when it has to be whole: one piece, and not a part of a larger face
    ///
    /// Fails with `Several` when it is in pieces, and with `Joined` when a flush neighbor forms one
    /// face with it
    pub fn named_face(&self, name: &FaceName) -> Result<&Face, FaceNameError> {
        let s = self.solid();
        let wanted = s.numbers_named(name)?;
        let of = &s.faces().of;
        let is_named = |t: &Triangle| wanted[of[*t]];
        let found: Vec<&Face> = self
            .faces()
            .iter()
            .filter(|f| f.triangles().iter().any(is_named))
            .collect();
        let [only] = found[..] else {
            return Err(name.fails(match found.len() {
                0 => FaceNameErrorKind::Gone,
                count => FaceNameErrorKind::Several { count },
            }));
        };
        let strangers: Vec<FaceNumber> = only
            .triangles()
            .iter()
            .filter(|t| !is_named(t))
            .map(|&t| of[t])
            .collect();
        if strangers.is_empty() {
            Ok(only)
        } else {
            Err(s.joined(name, &strangers))
        }
    }

    /// What a face is called: every name with a part of it, and the features that it is a piece of
    pub fn names_of(&self, f: &Face) -> Result<Vec<FaceName>, InspectError> {
        self.own_face(f)?;
        let s = self.solid();
        let mut on = Table::filled(s.face_count(), false);
        for &t in f.triangles() {
            on[s.faces().of[t]] = true;
        }
        let mut out: Vec<FaceName> = Vec::new();
        for r in &s.faces().names {
            let name = FaceName {
                feature: r.feature.clone(),
                part: r.part,
            };
            if r.place.number().is_some_and(|n| on[n]) && !out.contains(&name) {
                out.push(name);
            }
        }
        Ok(out)
    }

    /// Which face numbers a name covers, for finders. A name that the solid does not have is
    /// refused, and one whose faces are gone covers none
    pub(crate) fn numbers_under(
        &self,
        name: &FaceName,
    ) -> Result<Table<FaceNumber, bool>, InspectError> {
        let mut out = Table::filled(self.solid().face_count(), false);
        match self.solid().rows_of(name) {
            Ok(rows) => {
                for r in rows.iter().filter(|r| r.covers != Covers::Unsure) {
                    out[r.face] = true;
                }
            }
            Err(e) if e.kind == FaceNameErrorKind::Gone => {}
            Err(_) => return Err(NoSuchName.into()),
        }
        Ok(out)
    }
}
