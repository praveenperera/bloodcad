//! What a repair may change, and what it did

use crate::plane::Plane;
use crate::solid::Solid;
use crate::vector::{ORIGIN, V3};

/// What a repair may change
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepairOptions {
    /// Points on open borders that are this close become one, in mm. At most 1
    pub weld: f64,
    /// Holes up to this wide are closed, in mm. A wider one fails with `HoleTooWide`, and at any
    /// width one with more than 800 corners that is not flat with `HoleTooRagged`
    pub largest_hole: f64,
    /// Cuts the mesh flat before its holes are closed, and keeps what lies in front of the plane
    ///
    /// The cut face is flat however wide it is, so a scan loses its ragged bottom this way. Fails with
    /// `Missed` when nothing lies behind the plane
    pub cut: Option<Plane>,
    /// Separate surfaces that enclose less than this are dropped, in mm³
    pub smallest_piece: f64,
    /// How much of the volume the covers of holes may leave open, as a share
    ///
    /// With more doubt the repair fails with `UncertainVolume`. With `f64::INFINITY` the solid comes
    /// anyway, and [`RepairReport::volume_doubt`] tells how much of it is a guess
    pub largest_doubt: f64,
}

impl Default for RepairOptions {
    fn default() -> Self {
        Self {
            weld: 0.001,
            largest_hole: 10.0,
            cut: None,
            smallest_piece: 0.0,
            largest_doubt: 0.01,
        }
    }
}

/// A hole that the repair closed
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilledHole {
    /// The middle of the box around it
    pub center: V3,
    /// The diagonal of that box, in mm
    pub width: f64,
    /// The area of the cover, in mm²
    pub area: f64,
    /// An estimate of how much the volume differs between the covers that fit this hole, in mm³
    ///
    /// It compares every way to span the points of the rim, and the faces around the hole drawn on
    /// until they meet, as at a lost corner. Two holes that a tube could join, as when the wall of a
    /// bore is lost, share the volume of a tube as wide as the larger one. It is 0 for a flat hole in
    /// a flat face or between parallel walls. Something that stood on the missing face leaves no
    /// trace, so 0 is no proof
    pub volume_doubt: f64,
}

/// A separate surface that the repair left out, or a flap or wall that hung on edges of others
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroppedPiece {
    /// The middle of the box around it
    pub center: V3,
    /// For a flap, what it could have enclosed, in mm³
    pub volume: f64,
    /// How many triangles it had
    pub triangles: usize,
}

/// Which way a closed surface inside of the material faces
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InnerFacing {
    /// Outward, so the material goes on through it. It is a body within another one, or a hollow that
    /// a program wrote inside out
    Outward,
    /// Its triangles do not agree, so it can be a body or a hollow. The result has what the larger
    /// part of its area says
    Unclear,
}

/// A closed surface inside of the material that the file does not give as a hollow. Its volume counts
/// as doubt
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InnerSurface {
    /// The middle of the box around it
    pub center: V3,
    /// What it encloses, in mm³
    pub volume: f64,
    /// Which way its triangles face
    pub facing: InnerFacing,
}

/// The flat face that a cut left
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutFace {
    /// In mm²
    pub area: f64,
    /// Holes that the cut went through, whose rest above it was closed like any other hole
    pub open_holes: usize,
}

/// Everything that a repair changed
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepairReport {
    /// Points that moved onto another point
    pub welded: usize,
    /// The farthest that one of them moved, in mm
    pub farthest_move: f64,
    /// Triangles without area after welding
    pub collapsed: usize,
    /// Exact copies of another triangle
    pub copies: usize,
    /// Open edges that were cut in two, because a point of the other side lies on them
    pub split_edges: usize,
    /// Given triangles that face the other way in the result, to match their neighbors or to face
    /// away from the material
    pub flipped: usize,
    /// The face that the cut left, when there was one
    pub cut: Option<CutFace>,
    /// The holes that were closed
    pub holes: Vec<FilledHole>,
    /// The surfaces that were left out
    pub dropped: Vec<DroppedPiece>,
    /// Bodies that ran into each other and were joined into one, without those that lie whole inside of
    /// another one, which are in `inner`
    pub joined: usize,
    /// Surfaces inside of the material that are filled, or of which nothing tells whether they are
    /// hollow
    pub inner: Vec<InnerSurface>,
    /// Whether the mesh already was a closed surface with all triangles turned the same way
    pub was_closed: bool,
    /// Volume within the triangles as given, seen from the middle of their box. For an open surface
    /// this is only an estimate
    pub volume_before: f64,
    /// The volume of the solid, in mm³
    pub volume_after: f64,
    /// The doubt of all holes together and the volume of all flaps and inner surfaces, in
    /// mm³
    pub volume_doubt: f64,
    /// The area of the triangles as given, in mm²
    pub area_before: f64,
    /// The area of the solid, in mm²
    pub area_after: f64,
}

impl RepairReport {
    /// Whether the repair had nothing to do
    pub fn is_unchanged(&self) -> bool {
        let Self {
            welded,
            farthest_move: _,
            collapsed,
            copies,
            split_edges,
            flipped,
            cut,
            holes,
            dropped,
            joined,
            inner,
            was_closed,
            volume_before: _,
            volume_after: _,
            volume_doubt: _,
            area_before: _,
            area_after: _,
        } = self;
        let steps = [welded, collapsed, copies, split_edges, flipped, joined];
        *was_closed
            && steps.iter().all(|&&n| n == 0)
            && cut.is_none()
            && holes.is_empty()
            && dropped.is_empty()
            && inner.is_empty()
    }

    /// The middle of the hole, flap or inner surface that leaves the most volume open
    pub(super) fn doubtful_place(&self) -> Option<V3> {
        let holes = self.holes.iter().map(|h| (h.volume_doubt, h.center));
        let flaps = self.dropped.iter().map(|d| (d.volume.abs(), d.center));
        let inner = self.inner.iter().map(|s| (s.volume, s.center));
        let most = |a: (f64, V3), b: (f64, V3)| if b.0 > a.0 { b } else { a };
        let (doubt, place) = holes.chain(flaps).chain(inner).fold((0.0, ORIGIN), most);
        (doubt > 0.0).then_some(place)
    }
}

/// A repaired solid with what was changed to get it
#[derive(Clone, Debug)]
pub struct Repaired {
    /// Closed, facing outward and free of places where it passes through itself
    pub solid: Solid,
    /// What was changed
    pub report: RepairReport,
}
