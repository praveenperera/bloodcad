//! Another shape for a rounded or chamfered edge

use crate::edge::{ChamferSize, EdgeError};
use crate::heal::RemoveError;
use crate::ids::{Side, Table, Triangle};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::topology::FaceId;

use super::super::Feature;
use super::super::kinds::{FeatureKind, HoleEnd};
use super::super::rims::Rims;
use super::super::unround::Sharpened;
use super::error::EditError;

/// What an edge between two faces looks like. Sizes are in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeFinish {
    /// The faces meet in a line
    Sharp,
    /// A round of this radius
    Round(f64),
    /// A chamfer that takes this much off both faces
    Bevel(f64),
}

impl Solid {
    /// Gives a rounded or chamfered edge another shape: sharp, a round of another radius, or a
    /// chamfer
    ///
    /// For a hole with a countersink that is the edge at its mouth, since a chamfer around a hole
    /// counts as its head. The edge gets sharp first, and then the new shape. A wide chamfer around a
    /// thin pin, which counts as a [`FeatureKind::Cone`], works too. Fails with
    /// [`EditError::OtherKind`] for any other feature, with [`EditError::Remove`] where the faces
    /// beside it do not meet, and with [`EditError::Edge`] when the new shape does not fit
    pub fn change_edge(&self, feature: &Feature, finish: EdgeFinish) -> Result<Self, EditError> {
        let is_good = match finish {
            EdgeFinish::Sharp => true,
            EdgeFinish::Round(size) | EdgeFinish::Bevel(size) => size > SPECK && size <= REACH,
        };
        if !is_good {
            return Err(EditError::BadSize);
        }
        let is_headed = match feature.kind() {
            FeatureKind::Hole {
                mouth: HoleEnd::Countersink { .. },
                ..
            } => true,
            FeatureKind::Round { .. } | FeatureKind::Chamfer { .. } | FeatureKind::Cone { .. } => {
                false
            }
            _ => return Err(EditError::OtherKind),
        };
        let t = self.topology()?;
        let mut gone = Table::filled(self.triangle_count(), false);
        for &f in t.faces_of_feature(feature)? {
            let is_edge = !is_headed || t.cone_down(f, feature).is_some_and(|down| down < 0.5);
            for &k in t.faces()[f].triangles() {
                gone[k] = is_edge;
            }
        }
        let rims = Rims::new(&t);
        let bare = rims.without_strip(&gone)?;
        let (EdgeFinish::Round(size) | EdgeFinish::Bevel(size)) = finish else {
            return Ok(bare.into_edges()?);
        };
        // a round beside a wall follows the wall, which a file does not tell
        let surfaces = &bare.solid.faces().surfaces;
        let is_known = !surfaces
            .iter()
            .any(|f| matches!(f, Surface::Unknown { .. }));
        let found;
        let clean = if is_known {
            &bare.solid
        } else {
            found = bare.solid.with_surfaces_found(None)?;
            &found
        };
        let edges = clean.edges_at(&bare.edges)?;
        // where the edge goes on in line as that of another face, such as the lower side of a wider
        // chamfer, it would change too
        let sides = edges.sides_on(clean)?;
        let length = sides.iter().fold(0.0, |sum, &h| {
            sum + (clean.corner(h.after()) - clean.corner(h)).len()
        });
        if length > 1.01 * bare.length + SPECK {
            return Err(EditError::SharedEdge(bare.edges[0]));
        }
        let made: Result<Self, EdgeError> = match finish {
            EdgeFinish::Bevel(_) => clean.chamfer(&edges, ChamferSize::Even(size), None),
            _ => clean.fillet(&edges, size, Tolerance::STANDARD),
        };
        Ok(made?)
    }
}

impl Rims<'_, '_> {
    /// The solid without a round or a chamfer, of which some triangles are marked
    fn without_strip(&self, gone: &Table<Triangle, bool>) -> Result<Sharpened, RemoveError> {
        let (t, s) = (self.t, self.t.solid());
        let own: Vec<Surface> = t
            .faces()
            .iter()
            .filter(|f| gone[f.triangles()[0]])
            .map(|f| f.surface())
            .collect();
        let is_band = |x: Surface| own.iter().any(|o| o.is_band_with(x));
        let band: Table<FaceId, bool> = t.faces().map(|f| is_band(f.surface()));
        let beyond = |h: Side| t.face_of()[s.pair()[h].triangle()];
        let round = s.spread_over(gone, |h| band[beyond(h)]);
        self.sharpened(&round).or_else(|_| {
            // pieces of the round that nobody could prove go with the others
            let is_piece = |f: FaceId| band[f] || self.surface(f).is_free();
            self.sharpened(&s.spread_over(&round, |h| s.is_smooth(h) && is_piece(beyond(h))))
        })
    }
}
