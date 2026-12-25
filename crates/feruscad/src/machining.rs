//! Work on a finished solid: holes, pockets and bosses, and edits of the features that it has

use feruscad_kernel::{
    self as kernel, EditError, FeatureError, FeatureErrorKind, InspectErrorKind, ShapeErrorKind,
    Tolerance,
};
use feruscad_units::{Angle, Length};

use crate::drawing::Drawing;
use crate::face::Faces;
use crate::fault::{Fault, FaultCode, FaultPlace, Result, coded};
use crate::feature::Feature;
use crate::place::{Direction, Plane};
use crate::point::Point3;
use crate::solid::Solid;

/// Where a drill goes, how wide and how deep
///
/// ```
/// use feruscad::{Direction, Drill, Point3, Solid, degrees, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// let plate = Solid::block(mm(20.0), mm(20.0), mm(5.0), Point3::ORIGIN)?;
/// let top = Point3::new(mm(0.0), mm(0.0), mm(2.5));
/// let screw = Drill::through(top, -Direction::Z, mm(2.1));
/// let part = plate.drill(screw.countersunk(mm(4.2), degrees(90.0)))?;
/// assert_eq!(part.features()?.len(), 1);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drill(kernel::DrillOptions);

impl Drill {
    /// A hole of this radius through the whole solid
    ///
    /// `at` is any point on its axis, and `way` the way that the drill moves, so down for a hole
    /// from the top. With a head, `at` is the place where the drill enters
    pub fn through(at: impl Into<Point3>, way: Direction, radius: Length) -> Self {
        Self(kernel::DrillOptions::through(
            at.into().into(),
            way.0,
            radius.in_mm(),
        ))
    }

    /// A hole of this radius with a flat floor, so far below the place where the drill enters
    ///
    /// A head has to end above that floor or on it
    pub fn blind(at: impl Into<Point3>, way: Direction, radius: Length, depth: Length) -> Self {
        let Self(all) = Self::through(at, way, radius);
        Self(kernel::DrillOptions {
            depth: Some(depth.in_mm()),
            ..all
        })
    }

    /// The same with a flat step for the head of a cap screw where the drill enters
    #[must_use]
    pub fn counterbored(self, radius: Length, depth: Length) -> Self {
        self.with_head(kernel::DrillHead::Counterbore {
            radius: radius.in_mm(),
            depth: depth.in_mm(),
        })
    }

    /// The same with a cone for a flat head screw where the drill enters: its radius at the surface
    /// and its full angle, usually 90 degrees
    #[must_use]
    pub fn countersunk(self, radius: Length, angle: Angle) -> Self {
        self.with_head(kernel::DrillHead::Countersink {
            radius: radius.in_mm(),
            degrees: angle.in_degrees(),
        })
    }

    fn with_head(self, head: kernel::DrillHead) -> Self {
        Self(kernel::DrillOptions { head, ..self.0 })
    }
}

/// What the edge between two faces looks like
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeFinish {
    /// The faces meet in a line
    Sharp,
    /// A round of this radius
    Round(Length),
    /// A chamfer that takes this much off both faces
    Chamfer(Length),
}

/// Holes, pockets and bosses on a finished solid
impl Solid {
    /// Drills a round hole
    ///
    /// On a slope or beside a wall, the drill also takes away what stands over the mouth. A drill
    /// that misses the solid, comes out of it at the mouth or starts inside of it is refused
    pub fn drill(&self, hole: Drill) -> Result<Self> {
        made(self.0.drill(&hole.0), "drill")
    }

    /// The plane of a drawing on a flat face, with its origin in the middle of the face
    ///
    /// On a level top, x and y of the drawing run like those of the part. On a wall, y points up
    /// and x to the right, seen from outside
    pub fn sketch_plane(&self, face: impl Into<Faces>) -> Result<Plane> {
        let plane = self.0.sketch_plane(Some(&face.into().0));
        plane
            .map(Plane)
            .map_err(|e| Fault::of_machining("sketch plane", e))
    }

    /// Cuts a drawing into a flat face, so deep. [`sketch_plane`](Self::sketch_plane) tells where
    /// the drawing lies
    pub fn pocket(&self, face: impl Into<Faces>, drawing: &Drawing, depth: Length) -> Result<Self> {
        let face = &face.into().0;
        let cut = self
            .0
            .pocket(&drawing.0, depth.in_mm(), Some(face), Tolerance::STANDARD);
        made(cut, "pocket")
    }

    /// Raises a drawing from a flat face, so high. [`sketch_plane`](Self::sketch_plane) tells where
    /// the drawing lies
    pub fn boss(&self, face: impl Into<Faces>, drawing: &Drawing, height: Length) -> Result<Self> {
        let face = &face.into().0;
        let raised = self
            .0
            .boss(&drawing.0, height.in_mm(), Some(face), Tolerance::STANDARD);
        made(raised, "boss")
    }

    /// A block whose top runs through heights on a grid, such as a landscape
    ///
    /// The rows go along y and the columns along x, spread over `width` and `depth`. The bottom
    /// lies `base` below the lowest point
    pub fn relief(
        heights: &[Vec<Length>],
        width: Length,
        depth: Length,
        base: Length,
    ) -> Result<Self> {
        let rows: Vec<Vec<f64>> = heights
            .iter()
            .map(|row| row.iter().map(|z| z.in_mm()).collect())
            .collect();
        let options = kernel::ReliefOptions {
            width: Some(width.in_mm()),
            depth: Some(depth.in_mm()),
            scale_z: 1.0,
            base: base.in_mm(),
        };
        made(kernel::relief(&rows, options), "relief")
    }
}

/// Edits of what is there
impl Solid {
    /// Moves faces outward by a distance, or into the material for one below zero, and keeps the
    /// rest where it is
    ///
    /// A flat face moves the way it looks, and the wall of a hole, a boss or a pin gets another
    /// radius. The faces beside them grow or shrink, and rounds, chamfers and countersinks keep
    /// their size and follow. So a plate gets thicker, a boss longer or a pocket wider, whatever is
    /// in it. [`stretched_at`](Self::stretched_at) also takes along what lies in front
    pub fn push_faces(&self, faces: impl Into<Faces>, distance: Length) -> Result<Self> {
        self.edited(
            "push faces",
            self.0.push_faces(&faces.into().0, distance.in_mm()),
        )
    }

    /// Moves a hole, slot, pocket, boss or post, with the rounds and chamfers beside it
    ///
    /// `by` is the way from the old place to the new one. What it leaves closes, and what it meets
    /// opens. Along its own axis a boss gets longer, and a blind hole deeper. Refused where it would
    /// run into something else or over an edge
    pub fn move_feature(&self, feature: &Feature, by: impl Into<Point3>) -> Result<Self> {
        let moved = self.0.move_feature(feature.kernel(), by.into().into());
        self.edited_at("move feature", feature, moved)
    }

    /// Gives a round hole or boss another radius. Its place, depth, floor and head stay, and so do
    /// the rounds at its ends
    ///
    /// A hole has to stay narrower than its head
    pub fn resize_feature(&self, feature: &Feature, radius: Length) -> Result<Self> {
        let sized = self
            .0
            .resize_feature(feature.kernel(), 2.0 * radius.in_mm());
        self.edited_at("resize feature", feature, sized)
    }

    /// Gives a rounded or chamfered edge another shape: sharp, a round or a chamfer
    ///
    /// For a hole with a countersink, that is the edge at its mouth
    pub fn change_edge(&self, feature: &Feature, finish: EdgeFinish) -> Result<Self> {
        let finish = match finish {
            EdgeFinish::Sharp => kernel::EdgeFinish::Sharp,
            EdgeFinish::Round(radius) => kernel::EdgeFinish::Round(radius.in_mm()),
            EdgeFinish::Chamfer(size) => kernel::EdgeFinish::Bevel(size.in_mm()),
        };
        let changed = self.0.change_edge(feature.kernel(), finish);
        self.edited_at("change edge", feature, changed)
    }

    /// The result of an edit of a feature. One of another solid is told with the one that is most
    /// like it here
    fn edited_at(
        &self,
        step: &str,
        feature: &Feature,
        done: std::result::Result<kernel::Solid, EditError>,
    ) -> Result<Self> {
        match done {
            Err(EditError::Shape(e)) if e.kind == ShapeErrorKind::WrongSolid => {
                Err(self.topology()?.foreign_feature(step, feature))
            }
            done => self.edited(step, done),
        }
    }

    fn edited(
        &self,
        step: &str,
        done: std::result::Result<kernel::Solid, EditError>,
    ) -> Result<Self> {
        done.map(Self::from_kernel)
            .map_err(|e| Fault::of_edit(step, &e))
    }
}

fn made(done: std::result::Result<kernel::Solid, FeatureError>, step: &str) -> Result<Solid> {
    done.map(Solid::from_kernel)
        .map_err(|e| Fault::of_machining(step, e))
}

impl Fault {
    fn of_machining(step: &str, e: FeatureError) -> Self {
        use FeatureErrorKind as Kind;
        let plain = |code| Self::new(code, step, e.kind.to_string());
        let fault = match e.kind {
            Kind::BadSize => plain(FaultCode::BadSize),
            Kind::BadAngle => plain(FaultCode::BadAngle),
            Kind::Missed => plain(FaultCode::Missed).hint("put it where the part is"),
            Kind::Backwards => plain(FaultCode::Missed).hint("let the drill move the other way"),
            Kind::Buried => plain(FaultCode::Blocked)
                .hint("put the place on the surface, where the drill enters"),
            Kind::NotFlat => plain(FaultCode::NotFlat).hint("choose one flat face"),
            Kind::SeveralHighest => plain(FaultCode::Several).hint("choose the face"),
            Kind::Mismatch => plain(FaultCode::BadRows),
            Kind::Shape(kind) => {
                let (code, hint) = coded(kind);
                hint.into_iter().fold(plain(code), Self::hint)
            }
        };
        match e.place {
            Some(p) => fault.at(FaultPlace::Space(p.into())),
            None => fault,
        }
    }

    fn of_edit(step: &str, e: &EditError) -> Self {
        let plain = |code, reason: &str| Self::new(code, step, reason);
        let at = |code, reason: &str, p: &kernel::V3| {
            plain(code, reason).at(FaultPlace::Space((*p).into()))
        };
        match e {
            EditError::Shape(e) => Self::of_shape(step, *e),
            EditError::Inspect(e) => {
                let fault = Self::of_inspect(step, *e);
                if e.kind == InspectErrorKind::Several {
                    fault.hint("choose the face itself, or a place away from its edges")
                } else {
                    fault
                }
            }
            EditError::Remove(e) => Self::of_removal(step, e),
            EditError::Edge(e) => Self::of_edge(step, e),
            EditError::BadSize => plain(
                FaultCode::BadSize,
                "a distance or size is zero or not a usable number",
            ),
            EditError::Unchanged => plain(
                FaultCode::BadSize,
                "nothing would change, as every face only slides in itself",
            ),
            EditError::OtherKind => plain(
                FaultCode::OtherFeature,
                "this kind of feature does not have what should change",
            )
            .hint("`features()` tells the kind of each feature"),
            EditError::NotFlat(p) => at(
                FaultCode::NotFlat,
                "the face is neither flat nor the wall of a cylinder",
                p,
            ),
            EditError::Parted(p) => at(
                FaultCode::CannotClose,
                "the faces around a corner go different ways and do not meet anymore",
                p,
            )
            .hint("move the faces beside it too, or by less"),
            EditError::RunsInto(p) => at(
                FaultCode::NoWallRoom,
                "what moves would run into another face or come out of the part",
                p,
            )
            .hint("move it by less, or cut away what is in its way first")
            .hint("to let a blind hole go through, remove it and drill it through"),
            EditError::TooLarge(p) => at(
                FaultCode::NoWallRoom,
                "a face would vanish or run into another one",
                p,
            )
            .hint("use less"),
            EditError::MeetsOther(p) => at(
                FaultCode::NoWallRoom,
                "the hole would start, end or run in something else than before",
                p,
            )
            .hint("keep it on the face that it starts in, or remove it and drill a new one"),
            EditError::SharedEdge(p) => at(
                FaultCode::BadEdge,
                "the edge goes on as one of another face, which would change too",
                p,
            )
            .hint("change that one first"),
        }
    }
}
