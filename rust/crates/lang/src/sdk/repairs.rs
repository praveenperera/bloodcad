//! Meshes of other programs that are no solid yet, and solids with more triangles than they need

use feruscad::{
    Angle, DroppedPiece, Fewer, FewerTriangles, FilledHole, InnerFacing, InnerSurface, Length,
    MeshFaults, Plane, Repair, RepairReport, Repaired, ScannedPart, Solid, ThinParts, Volume,
};

use super::grids::cells;
use crate::host::Registry;

pub(super) fn register(all: &mut Registry) {
    all.open::<MeshFaults>();
    all.open::<Repaired>();
    all.open::<RepairReport>();
    all.open::<FilledHole>();
    all.open::<DroppedPiece>();
    all.open::<InnerSurface>();
    all.case::<InnerFacing, _, _>(
        "Outward",
        "the material goes on through it, so it is filled",
        [],
        || InnerFacing::Outward,
    );
    all.case::<InnerFacing, _, _>(
        "Unclear",
        "it can be a body or a hollow, as its triangles do not agree",
        [],
        || InnerFacing::Unclear,
    );
    all.open::<FewerTriangles>();
    all.case::<ThinParts, _, _>("Refuse", "fail, with the place", [], || ThinParts::Refuse);
    all.case::<ThinParts, _, _>(
        "LeaveOut",
        "go on without them, and nothing tells where they were",
        [],
        || ThinParts::LeaveOut,
    );
    repairs(all);
    all.function(
        "with_fewer_triangles",
        "fewer triangles, for dense scans and solids from a grid. No point of the surface moves farther than `within`. Edges that turn by `keep_edges` or more stay, which is 30 degrees if it is not named",
        ["solid", "!within", "!keep_edges"],
        |solid: Solid, within: Length, keep_edges: Option<Angle>| {
            let how = Fewer::within(within);
            solid.with_fewer_triangles(keep_edges.into_iter().fold(how, Fewer::keep_edges))
        },
    );
    all.function(
        "simplified",
        "without the points and triangles that flat faces do not need. Nothing moves",
        ["solid"],
        |solid: Solid| solid.simplified(),
    );
}

fn repairs(all: &mut Registry) {
    all.function(
        "faults",
        "what keeps the mesh from being a solid, in numbers. Bodies that cross each other are not in it",
        ["part"],
        |own: ScannedPart| own.faults(),
    );
    all.function(
        "repaired",
        "a sound solid out of a broken mesh, and what was changed to get it. It joins points up to `weld` apart, which is 0.001mm if it is not named, and closes holes up to `close_holes` wide, which is 10mm. `cut_at` cuts a scan flat first and keeps what lies in front of the plane. `drop_pieces` leaves out loose pieces that are smaller. `allow_doubt` is the share of the volume that may be a guess, which is 0.01",
        ["part", "!weld", "!close_holes", "!cut_at", "!drop_pieces", "!allow_doubt"],
        |own: ScannedPart,
         weld: Option<Length>,
         close_holes: Option<Length>,
         cut_at: Option<Plane>,
         drop_pieces: Option<Volume>,
         allow_doubt: Option<f64>| {
            let how = weld.into_iter().fold(Repair::standard(), Repair::weld);
            let how = close_holes.into_iter().fold(how, Repair::close_holes);
            let how = cut_at.into_iter().fold(how, Repair::cut_at);
            let how = drop_pieces.into_iter().fold(how, Repair::drop_pieces);
            own.repaired(allow_doubt.into_iter().fold(how, Repair::allow_doubt))
        },
    );
    all.function(
        "voxel_repaired",
        "a solid built anew from cells, for a mesh that `repaired` refuses. Edges get as round as a cell is large, and a hole of any width closes without a word, so look at `faults` first",
        ["part", "!cell", "!thin"],
        |own: ScannedPart, cell: Option<Length>, thin: Option<ThinParts>| {
            own.voxel_repaired(cells(cell)?, thin.unwrap_or_default())
        },
    );
}
