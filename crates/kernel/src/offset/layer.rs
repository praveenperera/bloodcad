//! A layer of even thickness over some faces of a solid

use crate::bounds::Bounds;
use crate::error::ShapeErrorKind::{InsideOut, Nothing, Tangled};
use crate::ids::{Side, Table, Triangle};
use crate::offset::error::{GridWall, NoExactWall, OffsetError, WallTrouble};
use crate::solid::Solid;
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::vector::V3;

/// How far a slab goes through the surface that it grows from, so that no skin stays behind
const SLAB_SKIN: f64 = 0.005;

/// How deep a wedge or ball reaches into the slabs beside it
const SLAB_LAP: f64 = 0.05;

/// Where a layer lies
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LayerSide {
    Outside,
    /// In the material
    Inside,
}

impl LayerSide {
    /// The side and the size of a distance that is above zero outward
    pub(super) fn of(distance: f64) -> (Self, f64) {
        let side = if distance > 0.0 {
            Self::Outside
        } else {
            Self::Inside
        };
        (side, distance.abs())
    }

    /// 1 on the outside and -1 in the material
    pub(super) fn sign(self) -> f64 {
        match self {
            Self::Outside => 1.0,
            Self::Inside => -1.0,
        }
    }
}

/// Where a layer ends beside a face without one
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlateEnds {
    /// On that face where it bends away, as far as a plate would otherwise go through it
    OnFaces,
    /// In the plane that the face starts with
    InLine,
    /// Not before that plane, but beyond it at an outer edge where the layer goes there by itself,
    /// as what comes out of the solid is cut off
    ///
    /// Bent back at the rim of a flared vase, it would fold over
    Past,
}

/// How long to try before a layer counts as too large
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerEffort {
    /// As long as it takes, as there is no other way
    Any,
    /// Until it is clear that joining the pieces takes minutes
    Limited,
}

/// The size of a layer and how it is built
#[derive(Clone, Copy, Debug)]
pub(super) struct LayerSpec {
    pub(super) side: LayerSide,
    pub(super) depth: f64,
    /// How far it goes through the surface, or 0 for a plate that stands on it
    pub(super) skin: f64,
    /// How far below the surface it starts in addition, when that is not the true surface
    pub(super) sunk: f64,
    /// How far its pieces reach into each other
    pub(super) lap: f64,
    pub(super) tolerance: Tolerance,
    pub(super) effort: LayerEffort,
    pub(super) ends: PlateEnds,
    /// What does the same on a grid, if anything does
    pub(super) instead: Option<GridWall>,
}

/// A layer of even thickness over some faces of a solid
#[derive(Clone, Copy)]
pub(super) struct Layer<'a> {
    pub(super) solid: &'a Solid,
    /// The triangles that it covers
    pub(super) kept: &'a Table<Triangle, bool>,
    pub(super) spec: LayerSpec,
}

impl LayerSpec {
    pub(super) fn new(
        side: LayerSide,
        depth: f64,
        tolerance: Tolerance,
    ) -> Result<Self, OffsetError> {
        let is_usable = depth > 10.0 * SPECK && depth <= REACH;
        if !is_usable {
            return Err(OffsetError::BadSize);
        }
        Ok(Self {
            side,
            depth,
            skin: SLAB_SKIN.min(0.01 * depth),
            sunk: 0.0,
            lap: SLAB_LAP.min(0.05 * depth),
            tolerance,
            effort: LayerEffort::Any,
            ends: PlateEnds::OnFaces,
            instead: None,
        })
    }

    /// The same with other overlaps between the pieces
    pub(super) fn with_lap(self, lap: f64) -> Self {
        Self {
            skin: self.skin * lap,
            lap: self.lap * lap,
            ..self
        }
    }

    /// The depth, below zero for a layer in the material
    pub(super) fn height(self) -> f64 {
        self.side.sign() * self.depth
    }

    /// Where the layer starts, as a height over the surface. It goes through that a little
    pub(super) fn start_height(self) -> f64 {
        -self.side.sign() * (self.skin + self.sunk)
    }

    /// How far past the face beyond a layer ends. One in the material opens a hollow, which must
    /// not keep a skin there
    pub(super) fn end_height(self) -> f64 {
        match self.side {
            LayerSide::Inside => self.skin,
            LayerSide::Outside => 0.0,
        }
    }

    /// How far the overlap of this attempt is from the usual one, as a factor
    pub(super) fn lap_share(self) -> f64 {
        self.lap / SLAB_LAP.min(0.05 * self.depth)
    }

    /// The refusal of a layer for this reason, or `other` where no grid helps
    pub(super) fn refusal_or(self, why: WallTrouble, other: OffsetError) -> OffsetError {
        self.instead.map_or(other, |instead| {
            OffsetError::NoExactWall(NoExactWall { why, instead })
        })
    }

    pub(super) fn refusal(self) -> OffsetError {
        self.refusal_or(WallTrouble::Apart, OffsetError::TooLarge)
    }

    pub(super) fn uneven(self, place: V3, by: f64) -> OffsetError {
        self.refusal_or(WallTrouble::Uneven { place, by }, OffsetError::TooLarge)
    }
}

impl<'a> Layer<'a> {
    pub(super) fn new(
        solid: &'a Solid,
        kept: &'a Table<Triangle, bool>,
        spec: LayerSpec,
    ) -> Result<Self, OffsetError> {
        if !kept.iter().any(|&k| k) {
            return Err(OffsetError::NoFaces);
        }
        Ok(Self { solid, kept, spec })
    }

    /// Whether the layer goes on evenly over a side, with one corner point for both faces
    pub(super) fn is_joined(self, h: Side) -> bool {
        self.covers_both(h) && self.is_even_over(h)
    }

    /// Whether it opens like a fan at a sharp edge
    pub(super) fn is_arc(self, h: Side) -> bool {
        self.covers_both(h)
            && !self.is_even_over(h)
            && self.solid.bulge(h) * self.spec.side.sign() > 0.0
    }

    /// Whether one corner point serves both faces beside a side
    ///
    /// It does at a shallow edge too, where the pieces of a fan are so thin that they often do not join
    fn is_even_over(self, h: Side) -> bool {
        self.solid.is_smooth(h) || self.solid.is_within_round(h)
    }

    fn covers_both(self, h: Side) -> bool {
        self.kept[h.triangle()] && self.kept[self.beyond(h)]
    }

    /// The triangle on the other side
    pub(super) fn beyond(self, h: Side) -> Triangle {
        self.solid.pair()[h].triangle()
    }

    pub(super) fn middle(self, t: Triangle) -> V3 {
        let [a, b, c] = self.solid.triangle(t);
        (a + b + c) * (1.0 / 3.0)
    }

    /// How far a corner of the result may be off, measured from the facets of the solid
    ///
    /// The layer follows the true surface of a round face, which stands out over its facets
    pub(super) fn slack(self) -> f64 {
        2.0 * self.spec.tolerance.chord + self.sag_near(self.solid.bounds()) + 1e-3
    }

    /// How far the true faces under the layer stand out over their facets, for the facets that
    /// reach into a box
    pub(super) fn sag_near(self, room: Bounds) -> f64 {
        let s = self.solid;
        self.kept
            .marked()
            .filter(|&t| Bounds::of(&s.triangle(t)).gap2(room) <= 0.0)
            .filter_map(|t| s.surface_at(t.side(0)).height_over(self.middle(t)))
            .fold(0.0, |sag, over| sag.max(over.abs()))
    }
}

impl Solid {
    /// Whether one smooth face goes on over a side
    pub(crate) fn bends_on(&self, h: Side) -> bool {
        self.runs_on(h) || self.is_within_round(h)
    }

    /// Whether a side lies between two facets of one round face. Coarse ones turn as much as an edge
    /// does
    fn is_within_round(&self, h: Side) -> bool {
        let faces = self.faces();
        let (t, other) = (h.triangle(), self.pair()[h].triangle());
        let own = faces.of[t];
        own == faces.of[other]
            && faces.surfaces[own].is_round()
            && self.normal(t).dot(self.normal(other)) > 0.0
    }

    /// The direction out of the material at a corner that lies on the true surface of a round face
    pub(super) fn on_round(&self, h: Side) -> Option<V3> {
        let surface = self.surface_at(h);
        if !surface.is_round() {
            return None;
        }
        let at = self.corner(h);
        let out = surface.outward_beside(at)?.vector();
        let over = surface.height_over(at)?;
        (over.abs() <= crate::tolerance::LEVEL).then_some(out)
    }
}

/// Whether a refusal only says that the pieces did not fit together
///
/// Which step found it says nothing to the caller, and could be taken for a fault of the part
pub(super) fn is_apart(e: OffsetError) -> bool {
    matches!(e, OffsetError::Shape(e) if matches!(e.kind, Tangled | InsideOut | Nothing))
}
