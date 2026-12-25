//! What a solid consists of, and how a model points at a part of it

use std::sync::Arc;

use bloodcad_kernel::{
    self as kernel, FaceName, FaceNameError, FaceNameErrorKind, InspectError, InspectErrorKind,
    Miss, NearMiss, Size, SizeGap,
};
use bloodcad_units::{Angle, Area, Length, Quantity};

use crate::bounds::Bounds3;
use crate::drawing::Drawing;
use crate::face::{Corner, Edge, Edges, Face, Faces, Surface};
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::feature::{Feature, FeatureFinder, ShaftFlat};
use crate::finder::{CornerFinder, EdgeFinder, FaceFinder, Order};
use crate::place::{Direction, Plane};
use crate::point::Point3;
use crate::solid::Solid;

/// How many candidates a fault shows when more than one fits
const SHOWN: usize = 3;

/// The faces, edges and corners of one solid, for more than one question about them
///
/// Triangles that lie on one surface and touch are one face. An edge is where two faces meet, and a
/// corner is where edges end
#[derive(Clone, Debug)]
pub struct Topology<'s>(kernel::Topology<'s>);

/// What a solid consists of, in numbers
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Summary {
    /// Separate bodies
    pub bodies: usize,
    /// Separate surfaces, with those around cavities
    pub surfaces: usize,
    /// Faces
    pub faces: usize,
    /// Edges between faces
    pub edges: usize,
    /// Corners where edges end
    pub corners: usize,
    /// Triangles
    pub triangles: usize,
    /// The box around it
    pub bounds: Bounds3,
}

/// A part of a solid that a finder can miss
trait Shown: std::fmt::Display {
    /// The word for one and for many
    const WORDS: [&'static str; 2];

    fn place(&self) -> Point3;
}

impl Shown for kernel::Face {
    const WORDS: [&'static str; 2] = ["face", "faces"];

    fn place(&self) -> Point3 {
        self.center().into()
    }
}

impl Shown for kernel::Edge {
    const WORDS: [&'static str; 2] = ["edge", "edges"];

    fn place(&self) -> Point3 {
        self.center().into()
    }
}

impl Shown for kernel::Vertex {
    const WORDS: [&'static str; 2] = ["corner", "corners"];

    fn place(&self) -> Point3 {
        self.at().into()
    }
}

impl Shown for kernel::Feature {
    const WORDS: [&'static str; 2] = ["feature", "features"];

    fn place(&self) -> Point3 {
        self.at().into()
    }
}

fn quantity(size: Size) -> Quantity {
    match size {
        Size::Length(x) => Length::mm(x).into(),
        Size::Area(x) => Area::mm2(x).into(),
        Size::Angle(x) => Angle::degrees(x).into(),
    }
}

/// The fault of a search that found nothing, with what came nearest
fn nothing_fits<P: Shown>(step: &str, asked: String, near: Option<NearMiss<'_, P>>) -> Fault {
    let [one, many] = P::WORDS;
    let fault = Fault::new(FaultCode::NotFound, step, format!("no {one} is {asked}"));
    let Some(near) = near else {
        return fault.hint(format!("the solid has no {many} at all"));
    };
    let shown = fault
        .at(FaultPlace::Space(near.part.place()))
        .hint(format!("the nearest is the {near}"));
    match near.missing[..] {
        // one size alone is what the reader can change
        [
            Miss {
                sizes: Some(SizeGap { found, wanted }),
                ..
            },
        ] => shown.measured(quantity(found), quantity(wanted)),
        _ => shown,
    }
}

/// The only one of what a search found
fn only<'t, P: Shown>(
    step: &str,
    asked: &str,
    found: &[&'t P],
    near: impl FnOnce() -> Result<Option<NearMiss<'t, P>>>,
) -> Result<&'t P> {
    match *found {
        [] => Err(nothing_fits(step, asked.into(), near()?)),
        [only] => Ok(only),
        _ => {
            let [_, many] = P::WORDS;
            let reason = format!("{} {many} are {asked}, and one was asked for", found.len());
            let mut fault = Fault::new(FaultCode::Several, step, reason)
                .at(FaultPlace::Space(found[1].place()))
                .hint("ask for more, such as a direction, a size or a box around it");
            for part in found.iter().take(SHOWN) {
                fault = fault.hint(format!("one of them is the {part}"));
            }
            Err(fault)
        }
    }
}

fn coded(kind: InspectErrorKind) -> (FaultCode, Option<&'static str>) {
    match kind {
        InspectErrorKind::NotFound => (FaultCode::NotFound, None),
        InspectErrorKind::Several => (
            FaultCode::Several,
            Some("ask for more, or for the one that is nearest to a place"),
        ),
        InspectErrorKind::Foreign => (
            FaultCode::WrongSolid,
            Some("find it on the solid that the step works on"),
        ),
        InspectErrorKind::BadNumber => (FaultCode::OutOfRange, None),
        InspectErrorKind::NotFlat => (FaultCode::NotFlat, None),
        InspectErrorKind::NoLength => (FaultCode::Undecided, None),
        InspectErrorKind::Empty => (FaultCode::EmptyList, None),
        InspectErrorKind::UnknownCurve => (FaultCode::Undecided, None),
        InspectErrorKind::NoSuchName => (
            FaultCode::UnknownFaceName,
            Some("`face_names` lists the names that the solid has"),
        ),
        InspectErrorKind::Shape(kind) => crate::fault::coded(kind),
    }
}

impl Fault {
    /// Says which question an error of the kernel comes from
    pub(crate) fn of_inspect(step: &str, e: InspectError) -> Self {
        let (code, hint) = coded(e.kind);
        let mut fault = Self::new(code, step, e.kind.to_string());
        if let Some(place) = e.place {
            fault = fault.at(FaultPlace::Space(place.into()));
        }
        match hint {
            Some(hint) => fault.hint(hint),
            None => fault,
        }
    }
}

trait Asked<T> {
    fn asked(self, step: &str) -> Result<T>;
}

impl<T> Asked<T> for std::result::Result<T, InspectError> {
    fn asked(self, step: &str) -> Result<T> {
        self.map_err(|e| Fault::of_inspect(step, e))
    }
}

impl Topology<'_> {
    /// All faces
    pub fn faces(&self) -> Vec<Face> {
        self.0.faces().iter().map(Face::of_kernel).collect()
    }

    /// All edges
    pub fn edges(&self) -> Vec<Edge> {
        self.0.edges().iter().map(Edge::of_kernel).collect()
    }

    /// All corners
    pub fn corners(&self) -> Vec<Corner> {
        self.0.vertices().iter().map(Corner::of_kernel).collect()
    }

    /// The faces that fit, maybe none
    pub fn find_faces(&self, finder: &FaceFinder) -> Result<Vec<Face>> {
        let found = self.0.find_faces(&finder.0).asked("find faces")?;
        Ok(found
            .as_slice()
            .iter()
            .map(|f| Face::of_kernel(f))
            .collect())
    }

    /// The edges that fit, maybe none
    pub fn find_edges(&self, finder: &EdgeFinder) -> Result<Vec<Edge>> {
        let found = self.0.find_edges(&finder.0).asked("find edges")?;
        Ok(found
            .as_slice()
            .iter()
            .map(|e| Edge::of_kernel(e))
            .collect())
    }

    /// The corners that fit, maybe none
    pub fn find_corners(&self, finder: &CornerFinder) -> Result<Vec<Corner>> {
        let found = self.0.find_vertices(&finder.0).asked("find corners")?;
        Ok(found
            .as_slice()
            .iter()
            .map(|c| Corner::of_kernel(c))
            .collect())
    }

    /// The only face that fits. The fault names the nearest one when none does
    pub fn find_face(&self, finder: &FaceFinder) -> Result<Face> {
        let step = "find face";
        let found = self.0.find_faces(&finder.0).asked(step)?;
        let near = || self.0.near_miss_face(&finder.0).asked(step);
        only(step, &finder.to_string(), found.as_slice(), near).map(Face::of_kernel)
    }

    /// The only edge that fits. The fault names the nearest one when none does
    pub fn find_edge(&self, finder: &EdgeFinder) -> Result<Edge> {
        let step = "find edge";
        let found = self.0.find_edges(&finder.0).asked(step)?;
        let near = || self.0.near_miss_edge(&finder.0).asked(step);
        only(step, &finder.to_string(), found.as_slice(), near).map(Edge::of_kernel)
    }

    /// The only corner that fits. The fault names the nearest one when none does
    pub fn find_corner(&self, finder: &CornerFinder) -> Result<Corner> {
        let step = "find corner";
        let found = self.0.find_vertices(&finder.0).asked(step)?;
        let near = || self.0.near_miss_vertex(&finder.0).asked(step);
        only(step, &finder.to_string(), found.as_slice(), near).map(Corner::of_kernel)
    }

    /// The first of the faces that fit. Fails with `several` when two are equally good
    pub fn first_face(&self, finder: &FaceFinder, order: Order) -> Result<Face> {
        let step = "first face";
        match self.0.first_face(&finder.0, order.kernel()) {
            Ok(f) => Ok(Face::of_kernel(f)),
            Err(e) if e.kind == InspectErrorKind::NotFound => {
                let near = self.0.near_miss_face(&finder.0).asked(step)?;
                Err(nothing_fits(step, finder.to_string(), near))
            }
            Err(e) => Err(Fault::of_inspect(step, e)),
        }
    }

    /// The first of the edges that fit. Fails with `several` when two are equally good
    pub fn first_edge(&self, finder: &EdgeFinder, order: Order) -> Result<Edge> {
        let step = "first edge";
        match self.0.first_edge(&finder.0, order.kernel()) {
            Ok(e) => Ok(Edge::of_kernel(e)),
            Err(e) if e.kind == InspectErrorKind::NotFound => {
                let near = self.0.near_miss_edge(&finder.0).asked(step)?;
                Err(nothing_fits(step, finder.to_string(), near))
            }
            Err(e) => Err(Fault::of_inspect(step, e)),
        }
    }

    /// The holes, bosses, slots, pockets, rounded edges and the like, in the order of kind, size and
    /// place. Each tells itself in a line
    ///
    /// A flat face alone is no feature
    pub fn features(&self) -> Vec<Feature> {
        self.0.features().iter().map(Feature::of_kernel).collect()
    }

    /// The features that fit, maybe none
    pub fn find_features(&self, finder: &FeatureFinder) -> Result<Vec<Feature>> {
        let all = self.0.features();
        let found = all.find(&finder.0).asked("find features")?;
        Ok(found
            .as_slice()
            .iter()
            .map(|f| Feature::of_kernel(f))
            .collect())
    }

    /// The only feature that fits. The fault names the nearest one when none does
    pub fn find_feature(&self, finder: &FeatureFinder) -> Result<Feature> {
        let step = "find feature";
        let all = self.0.features();
        let found = all.find(&finder.0).asked(step)?;
        let near = || all.near_miss(&finder.0).asked(step);
        only(step, &finder.to_string(), found.as_slice(), near).map(Feature::of_kernel)
    }

    /// The feature that fits and whose place is nearest to a point, such as one that was read off a
    /// picture. Fails with `several` when two are equally near
    pub fn nearest_feature(
        &self,
        finder: &FeatureFinder,
        to: impl Into<Point3>,
    ) -> Result<Feature> {
        let step = "nearest feature";
        let all = self.0.features();
        match all.nearest(&finder.0, to.into().into()) {
            Ok(f) => Ok(Feature::of_kernel(f)),
            Err(e) if e.kind == InspectErrorKind::NotFound => {
                let near = all.near_miss(&finder.0).asked(step)?;
                Err(nothing_fits(step, finder.to_string(), near))
            }
            Err(e) => Err(Fault::of_inspect(step, e)),
        }
    }

    /// The flat faces along the whole shaft that a boss is a step of, from its first end on. Others
    /// have none
    pub fn flats_on(&self, f: &Feature) -> Result<Vec<ShaftFlat>> {
        let found = self.0.flats_on(f.kernel());
        let found = found.map_err(|e| self.lost_feature("flats on a shaft", f, e))?;
        Ok(found.into_iter().map(ShaftFlat::from).collect())
    }

    /// The edges around a face. A whole ball has none
    pub fn edges_of(&self, f: &Face) -> Result<Vec<Edge>> {
        let found = self
            .0
            .edges_of(f.kernel())
            .map_err(|e| self.lost_face("edges of a face", f, e))?;
        Ok(found
            .as_slice()
            .iter()
            .map(|e| Edge::of_kernel(e))
            .collect())
    }

    /// The faces that share an edge with a face
    pub fn neighbors_of(&self, f: &Face) -> Result<Vec<Face>> {
        let found = self
            .0
            .neighbors_of(f.kernel())
            .map_err(|e| self.lost_face("neighbors of a face", f, e))?;
        Ok(found
            .as_slice()
            .iter()
            .map(|f| Face::of_kernel(f))
            .collect())
    }

    /// The faces on both sides of an edge
    pub fn faces_of(&self, e: &Edge) -> Result<[Face; 2]> {
        match self.0.faces_of(e.kernel()) {
            Ok(both) => Ok(both.map(Face::of_kernel)),
            Err(error) => Err(self.lost_edge("faces of an edge", e, error)),
        }
    }

    /// A flat face as a drawing on its plane, with its holes. It lies there as [`Plane::facing`] turns it
    pub fn drawing_of(&self, f: &Face) -> Result<(Drawing, Plane)> {
        let (profile, plane) = self
            .0
            .profile_of(f.kernel())
            .map_err(|e| self.lost_face("drawing of a face", f, e))?;
        let turned = Plane::facing(plane.origin(), Direction(plane.normal()))?;
        let profile = profile
            .moved(turned.seen_from(plane))
            .step("drawing of a face")?;
        Ok((Drawing(Arc::new(profile.into())), turned))
    }

    /// The place on a face that is nearest to a point
    pub fn nearest_on(&self, f: &Face, to: impl Into<Point3>) -> Result<Point3> {
        let found = self.0.nearest_on(f.kernel(), to.into().into());
        found
            .map(Point3::from)
            .map_err(|e| self.lost_face("nearest place on a face", f, e))
    }

    /// The direction away from the material at the place of a face that is nearest to a point
    pub fn outward_at(&self, f: &Face, to: impl Into<Point3>) -> Result<Direction> {
        let found = self.0.outward_at(f.kernel(), to.into().into());
        found
            .map(Direction)
            .map_err(|e| self.lost_face("direction of a face", f, e))
    }

    /// The face behind a name, when it is whole: one piece, and not a part of a larger face
    pub fn named_face(&self, name: &FaceName) -> Result<Face> {
        let found = self.0.named_face(name).map(Face::of_kernel);
        found.map_err(|e| self.lost_name("named face", e))
    }

    /// What a face is called
    pub fn names_of(&self, f: &Face) -> Result<Vec<FaceName>> {
        let found = self.0.names_of(f.kernel());
        found.map_err(|e| self.lost_face("names of a face", f, e))
    }

    fn lost_face(&self, step: &str, f: &Face, e: InspectError) -> Fault {
        let fault = Fault::of_inspect(step, e);
        match self.0.face_like(f.kernel()) {
            Some(near) if e.kind == InspectErrorKind::Foreign => fault
                .at(FaultPlace::Space(near.place()))
                .hint(format!("most like it here is the {near}")),
            _ => fault,
        }
    }

    fn lost_feature(&self, step: &str, lost: &Feature, e: InspectError) -> Fault {
        match e.kind {
            InspectErrorKind::Foreign => self.foreign_feature(step, lost),
            _ => Fault::of_inspect(step, e),
        }
    }

    /// The fault of a feature of another solid, with the one of its kind that is nearest here
    pub(crate) fn foreign_feature(&self, step: &str, lost: &Feature) -> Fault {
        let fault = Fault::of_inspect(step, InspectErrorKind::Foreign.into());
        let lost = lost.kernel();
        let all = self.0.features();
        let of_kind = all
            .iter()
            .filter(|f| f.kind().shape() == lost.kind().shape());
        let gap = |f: &kernel::Feature| (f.at() - lost.at()).len();
        match of_kind.min_by(|a, b| gap(a).total_cmp(&gap(b))) {
            Some(near) => fault
                .at(FaultPlace::Space(near.place()))
                .hint(format!("most like it here is the {near}")),
            None => fault,
        }
    }

    fn lost_edge(&self, step: &str, lost: &Edge, e: InspectError) -> Fault {
        let fault = Fault::of_inspect(step, e);
        match self.0.edge_like(lost.kernel()) {
            Some(near) if e.kind == InspectErrorKind::Foreign => fault
                .at(FaultPlace::Space(near.place()))
                .hint(format!("most like it here is the {near}")),
            _ => fault,
        }
    }

    /// The fault of a name that leads nowhere, with what is left near it
    fn lost_name(&self, step: &str, e: FaceNameError) -> Fault {
        let fault = Fault::of_name(step, &e);
        match e.kind {
            FaceNameErrorKind::Gone => {
                let left = self.0.solid().parts_of(e.name.feature_name());
                let left: Vec<String> = left.iter().map(ToString::to_string).collect();
                let fault = if left.is_empty() {
                    fault
                } else {
                    fault.hint(format!("still there: {}", left.join(", ")))
                };
                let Some(near) = self.0.face_beside_gone(&e.name) else {
                    return fault;
                };
                let called = match self.0.names_of(near).unwrap_or_default().first() {
                    Some(name) => format!(", named {name}"),
                    None => String::new(),
                };
                fault
                    .at(FaultPlace::Space(near.place()))
                    .hint(format!("nearest to where it was is the {near}{called}"))
            }
            FaceNameErrorKind::Apart { other } => match self.0.edge_toward(&e.name, &other) {
                Some(near) => fault
                    .at(FaultPlace::Space(near.place()))
                    .hint(format!("its edge nearest to the other face is the {near}")),
                None => fault,
            },
            _ => fault,
        }
    }
}

impl Fault {
    /// Says which step an error of a name comes from
    fn of_name(step: &str, e: &FaceNameError) -> Self {
        use FaceNameErrorKind as Kind;
        let (code, hint) = match &e.kind {
            Kind::Blank => (FaultCode::BadName, None),
            Kind::Taken => (FaultCode::NameTaken, Some("choose another name")),
            Kind::Foreign => (
                FaultCode::WrongSolid,
                Some("find the faces on the solid that gets the name"),
            ),
            Kind::NotAnEdit => (
                FaultCode::WrongSolid,
                Some("name the new faces right after the edit and before a move"),
            ),
            Kind::NoNewFace => (FaultCode::NotFound, None),
            Kind::BadSide => (FaultCode::OutOfRange, None),
            Kind::Unknown { .. } => (
                FaultCode::UnknownFaceName,
                Some("give a solid its name with `named` before it is joined or cut"),
            ),
            Kind::NoParts => (
                FaultCode::UnknownFaceName,
                Some("give the shape its name before any other step, or ask for the whole feature"),
            ),
            Kind::OtherSides { .. } => (
                FaultCode::OtherSides,
                Some("the outline changed, so look again which side it is"),
            ),
            Kind::Gone => (FaultCode::Gone, None),
            Kind::Several { .. } => (
                FaultCode::Several,
                Some("name one part of it, or give each copy a name of its own"),
            ),
            Kind::Joined { .. } => (
                FaultCode::Joined,
                Some("ask for the surface, or let the shapes differ by a step"),
            ),
            Kind::NotExact => (FaultCode::NotExact, None),
            Kind::Apart { .. } => (FaultCode::NotBeside, None),
            Kind::Inspect(e) => return Self::of_inspect(step, *e),
        };
        let fault = Self::new(code, step, e.to_string());
        match hint {
            Some(hint) => fault.hint(hint),
            None => fault,
        }
    }
}

/// Naming and finding parts of it
impl Solid {
    /// Its faces, edges and corners, for more than one question
    pub fn topology(&self) -> Result<Topology<'_>> {
        self.0.topology().asked("topology").map(Topology)
    }

    /// Counts what it consists of
    pub fn summary(&self) -> Result<Summary> {
        let d = self.0.describe().asked("describe")?;
        Ok(Summary {
            bodies: d.bodies,
            surfaces: d.surfaces,
            faces: d.faces,
            edges: d.edges,
            corners: d.corners,
            triangles: d.triangles,
            bounds: Bounds3(d.bounds),
        })
    }

    /// The only face that fits a description
    ///
    /// The fault names the nearest face when none fits, and shows some when more than one does
    pub fn find_face(&self, finder: &FaceFinder) -> Result<Face> {
        self.topology()?.find_face(finder)
    }

    /// The only edge that fits a description
    pub fn find_edge(&self, finder: &EdgeFinder) -> Result<Edge> {
        self.topology()?.find_edge(finder)
    }

    /// The faces that fit a description, at least one, for a step that works on them
    pub fn find_faces(&self, finder: &FaceFinder) -> Result<Faces> {
        let step = "find faces";
        let t = self.topology()?;
        let found = t.0.find_faces(&finder.0).asked(step)?;
        if found.count() == 0 {
            let near = t.0.near_miss_face(&finder.0).asked(step)?;
            return Err(nothing_fits(step, finder.to_string(), near));
        }
        let picked = t.0.pick_faces(found.as_slice().iter().copied());
        picked.asked(step).map(|f| Faces(Arc::new(f)))
    }

    /// The edges that fit a description, at least one, for a step that works on them
    pub fn find_edges(&self, finder: &EdgeFinder) -> Result<Edges> {
        let step = "find edges";
        let t = self.topology()?;
        let found = t.0.find_edges(&finder.0).asked(step)?;
        if found.count() == 0 {
            let near = t.0.near_miss_edge(&finder.0).asked(step)?;
            return Err(nothing_fits(step, finder.to_string(), near));
        }
        let picked = t.0.pick_edges(found.as_slice().iter().copied());
        picked.asked(step).map(|e| Edges(Arc::new(e)))
    }

    /// Its holes, bosses, slots, pockets, rounded edges and the like
    pub fn features(&self) -> Result<Vec<Feature>> {
        Ok(self.topology()?.features())
    }

    /// The only feature that fits a description
    ///
    /// The fault names the nearest feature when none fits, and shows some when more than one does
    pub fn find_feature(&self, finder: &FeatureFinder) -> Result<Feature> {
        self.topology()?.find_feature(finder)
    }

    /// The features that fit a description, at least one
    pub fn find_features(&self, finder: &FeatureFinder) -> Result<Vec<Feature>> {
        let step = "find features";
        let t = self.topology()?;
        let all = t.0.features();
        let found = all.find(&finder.0).asked(step)?;
        if found.count() == 0 {
            let near = all.near_miss(&finder.0).asked(step)?;
            return Err(nothing_fits(step, finder.to_string(), near));
        }
        let found = found.as_slice().iter();
        Ok(found.map(|f| Feature::of_kernel(f)).collect())
    }

    /// Names every face of it
    ///
    /// Do this before it is joined to others or cut out of them. The name stays on its faces through
    /// moves, joins and cuts, at every size. Right after the shape was made it also names its
    /// parts: [`FaceName::start`], [`FaceName::end`] and [`FaceName::side`]
    pub fn named(&self, name: &str) -> Result<Self> {
        let made = self.0.named(name);
        made.map(|s| Self(Arc::new(s)))
            .map_err(|e| Fault::of_name("name", &e))
    }

    /// Names the faces that edits added to `before`, such as the walls of a pocket
    pub fn with_new_faces_named(&self, name: &str, before: &Self) -> Result<Self> {
        let made = self.0.with_new_faces_named(name, &before.0);
        made.map(|s| Self(Arc::new(s)))
            .map_err(|e| Fault::of_name("name new faces", &e))
    }

    /// Names chosen faces
    pub fn with_faces_named(&self, name: &str, chosen: &Faces) -> Result<Self> {
        let made = self.0.with_faces_named(name, &chosen.0);
        made.map(|s| Self(Arc::new(s)))
            .map_err(|e| Fault::of_name("name faces", &e))
    }

    /// Every name that it knows, in alphabetical order. The faces of some can be gone
    pub fn face_names(&self) -> Vec<String> {
        let names = self.0.face_names();
        names.iter().map(ToString::to_string).collect()
    }

    /// The exact surface behind a name, to place a sketch, take a distance or find the axis of a
    /// hole. It does not matter in how many pieces the face is
    pub fn named_surface(&self, name: &FaceName) -> Result<Surface> {
        let found = self.0.named_surface(name).map(Surface::from);
        found.map_err(|e| self.lost_name("named surface", e))
    }

    /// The faces behind a name, for a step that works on them
    pub fn named_faces(&self, name: &FaceName) -> Result<Faces> {
        let found = self.0.choose_named(name).map(|f| Faces(Arc::new(f)));
        found.map_err(|e| self.lost_name("named faces", e))
    }

    /// The edges where two named faces meet, for a round or a chamfer
    pub fn named_edges(&self, one: &FaceName, other: &FaceName) -> Result<Edges> {
        let found = self.0.named_edges(one, other).map(|e| Edges(Arc::new(e)));
        found.map_err(|e| self.lost_name("named edges", e))
    }

    /// The fault of a name that leads nowhere, with what is left near it
    pub(crate) fn lost_name(&self, step: &str, e: FaceNameError) -> Fault {
        match self.topology() {
            Ok(t) => t.lost_name(step, e),
            Err(_) => Fault::of_name(step, &e),
        }
    }
}
