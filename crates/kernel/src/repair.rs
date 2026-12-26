//! Turns triangles with holes, cracks and turned or doubled faces into a solid

mod bench;
mod bodies;
mod cut;
mod doubt;
mod error;
mod flaps;
mod holes;
mod report;

use crate::budget::step;
use crate::error::ShapeError;
use crate::ids::Side;
use crate::mesh::Mesh;
use crate::mesh::edges::Edges;
use crate::solid::Solid;

pub use error::{RepairError, RepairErrorKind};
pub use report::{
    CutFace, DroppedPiece, FilledHole, InnerFacing, InnerSurface, RepairOptions, RepairReport,
    Repaired,
};

use bench::{Bench, Origin, is_collapsed};
use bodies::{Closed, Faced};

/// The farthest that points on open borders may be apart to become one, in mm
const MOST_WELD: f64 = 1.0;

/// Shares of the welding distance for more tries. Welding can fold a triangle that is thinner than
/// the distance over its neighbors, and most files need far less of it
const FINER_WELDS: [f64; 2] = [0.03, 0.001];

/// Two sums over the same flat cover differ by this share through rounding
const SUM_SLACK: f64 = 1e-9;

/// What is wrong with a mesh
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeshFaults {
    /// Edges with a triangle on one side only
    pub open_edges: usize,
    /// Edges with three or more triangles
    pub crowded_edges: usize,
    /// Edges whose two triangles face opposite ways
    pub turned_edges: usize,
    /// Triangles that use a point twice
    pub collapsed: usize,
}

impl MeshFaults {
    /// Whether nothing was found
    pub fn is_clean(self) -> bool {
        self == Self::default()
    }
}

impl Mesh {
    /// Counts the faults that keep a mesh from being a solid, without changing it
    pub fn faults(&self) -> MeshFaults {
        let triangles = self.rows();
        let start = |h: Side| triangles[h.triangle()][h.place()];
        let mut faults = MeshFaults {
            collapsed: triangles.iter().filter(|c| is_collapsed(c)).count(),
            ..MeshFaults::default()
        };
        for sides in Edges::of(&triangles).all() {
            match sides {
                [_] => faults.open_edges += 1,
                &[a, b] => faults.turned_edges += usize::from(start(a) == start(b)),
                _ => faults.crowded_edges += 1,
            }
        }
        faults
    }

    /// Whether there are no triangles. A [`Solid`] never is empty
    pub fn is_empty(&self) -> bool {
        self.triangles().is_empty()
    }

    /// Turns imported triangles into a solid, and reports every change
    ///
    /// In this order it welds open borders, drops collapsed and doubled triangles, cuts open edges
    /// where a point of the other side lies on them, turns triangles to face the same way, drops
    /// loose flaps and walls inside of bodies, cuts the mesh flat if asked, closes holes, drops tiny
    /// pieces and joins bodies that run into each other. Where a step has nothing to do, it changes
    /// nothing.
    ///
    /// The result is closed, faces outward and does not pass through itself. When that cannot be
    /// reached, the repair fails, and it never gives back a damaged solid. It also fails when the
    /// holes or flaps leave open what the volume was
    ///
    /// brepjs calls this `autoHeal`
    pub fn repair(&self, options: &RepairOptions) -> Result<Repaired, RepairError> {
        let &RepairOptions {
            weld,
            largest_hole,
            cut: _,
            smallest_piece,
            largest_doubt,
        } = options;
        let limits = [weld, largest_hole, smallest_piece, largest_doubt];
        if weld > MOST_WELD || !limits.iter().all(|&x| x >= 0.0) {
            return Err(RepairErrorKind::BadNumber.into());
        }
        if self.is_empty() {
            return Err(RepairErrorKind::Empty.into());
        }
        let first = match self.repaired_at(weld, options) {
            Err(e) if e.kind.may_come_from_welding() => e,
            other => return other,
        };
        for share in FINER_WELDS {
            match self.repaired_at(weld * share, options) {
                Ok(made) => return Ok(made),
                Err(e) if e.kind.is_over_budget() => return Err(e),
                // the first try tells the most about the mesh
                Err(_) => {}
            }
        }
        Err(first)
    }

    /// All steps, where points up to `weld` apart on open borders become one
    fn repaired_at(&self, weld: f64, options: &RepairOptions) -> Result<Repaired, RepairError> {
        let &RepairOptions {
            weld: _,
            largest_hole,
            cut,
            smallest_piece,
            largest_doubt,
        } = options;
        // each step below goes over all triangles once or a few times
        let pass = self.triangles().len();
        let mut b = Bench::of(self);
        b.drop_useless();
        b.drop_backs();
        step(pass)?;
        b.weld(weld);
        b.drop_useless();
        step(pass)?;
        b.split_open(weld);
        b.drop_useless();
        step(pass)?;
        if b.report.welded + b.report.split_edges > 0 {
            b.drop_backs();
        }
        step(pass)?;
        if let Some(plane) = cut {
            b.drop_below(plane)?;
        }
        if b.is_empty() {
            return Err(RepairErrorKind::Nothing.into());
        }
        b.face_alike()?;
        step(pass)?;
        b.drop_loose_flaps(cut)?;
        step(pass)?;
        b.drop_inner_walls()?;
        step(pass)?;
        let open_holes = cut.map(|plane| b.cut_flat(plane)).transpose()?;
        b.fill_holes(largest_hole)?;
        step(pass)?;
        // a wall in a body that had a hole shows only now that this is closed
        b.drop_inner_walls()?;
        step(pass)?;
        if b.is_empty() {
            return Err(RepairErrorKind::Nothing.into());
        }
        let solid = b.closed()?;
        let Bench {
            origin, mut report, ..
        } = b;
        let closed = Closed { solid, origin }.without_specks(smallest_piece, &mut report)?;
        let Faced { closed, filled } = closed.faced_outward(&mut report)?;
        let Closed { solid, origin } = closed;
        let is_turned = |o: &&Origin| **o == Origin::Given { turned: true };
        report.flipped = origin.iter().filter(is_turned).count();
        let solid = solid.with_bodies_joined(filled, &mut report)?;
        if let Some(place) = solid.self_crossing()? {
            return Err(RepairErrorKind::CrossesItself.at(place));
        }
        if !solid.has_outside_out() {
            return Err(RepairErrorKind::Misfacing.into());
        }
        report.volume_after = solid.volume();
        report.area_after = solid.area();
        // bodies that overlap share a part of the cut face, so it is measured after they are joined
        report.cut = cut.zip(open_holes).map(|(plane, open_holes)| CutFace {
            area: solid.area_on(plane),
            open_holes,
        });
        let holes = report.holes.iter();
        report.volume_doubt = holes.fold(report.volume_doubt, |sum, h| sum + h.volume_doubt);
        if report.volume_doubt > (largest_doubt + SUM_SLACK) * report.volume_after {
            return Err(RepairError {
                kind: RepairErrorKind::UncertainVolume {
                    share: report.volume_doubt / report.volume_after,
                    most: largest_doubt,
                },
                place: report.doubtful_place(),
            });
        }
        Ok(Repaired { solid, report })
    }
}

impl Solid {
    /// The same solid with fewer triangles
    ///
    /// It merges triangles in one plane and points along a straight edge, and drops surfaces thinner
    /// than a speck of 0.00002 mm. Booleans do this on their own. An imported solid can hold many
    /// triangles in one flat face. Flush faces become one and share the lower face number. Fails with
    /// `Nothing` when the whole solid is that thin, and with `Tangled` when a contact is too close to
    /// tidy up
    ///
    /// brepjs calls this `simplify`
    pub fn simplified(&self) -> Result<Self, ShapeError> {
        self.with_seams_joined(self.face_count()).settled()
    }
}
