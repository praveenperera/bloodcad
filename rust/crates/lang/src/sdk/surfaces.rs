//! Curves in space, the smooth surfaces through them, and parts that get longer

use feruscad::{
    Angle, Axis, ControlOptions, Direction, DrawingAt, FreePatch, FreeSurface, GuidedLoft, Hand,
    Length, LineEnds, LoftEnd, Loop, Move, PatchOptions, Path, Plane, Point3, Result, Solid,
    SurfaceOptions, SurfaceSpot, SurfaceSweep, SweepFrame, SweepSize, SweepTwist, WallSide, Wire,
};

use super::{Describe, FaceChoice, corner, counted, way};
use crate::host::{List, Lists, Registry};

impl Describe for Wire {
    fn describe(&self) -> String {
        format!(
            "Wire(from: {}, to: {}, length: {:.3})",
            corner(self.start()),
            corner(self.end()),
            self.length()
        )
    }
}

impl Describe for FreeSurface {
    fn describe(&self) -> String {
        "FreeSurface".into()
    }
}

impl Describe for FreePatch {
    fn describe(&self) -> String {
        "FreePatch".into()
    }
}

impl Describe for LoftEnd {
    fn describe(&self) -> String {
        match self {
            Self::Free => "Free".into(),
            Self::Along(to) => format!("Along({})", way(*to)),
            Self::Leaning(angle) => format!("Leaning({angle})"),
            Self::Point(tip) => format!("Point({})", corner(*tip)),
            Self::Round(tip) => format!("Round({})", corner(*tip)),
        }
    }
}

/// Rows of points for a surface
fn grid<T>(rows: Lists<T>) -> Vec<Vec<T>> {
    rows.0.into_iter().map(|row| row.0).collect()
}

fn ends(rows: Option<LineEnds>, columns: Option<LineEnds>) -> SurfaceOptions {
    SurfaceOptions {
        rows: rows.unwrap_or_default(),
        columns: columns.unwrap_or_default(),
    }
}

pub(super) fn register(all: &mut Registry) {
    wires(all);
    surfaces(all);
    lofts(all);
    sweeps(all);
    patches(all);
    stretches(all);
}

fn wires(all: &mut Registry) {
    all.function(
        "wire",
        "straight lines from point to point in space. Repeat the first point at the end to close it",
        ["points"],
        |points: List<Point3>| Wire::lines(&points.0),
    );
    all.function(
        "wire_arc",
        "an arc of a circle in space, through a point on its way to another",
        ["from", "through", "to"],
        |from: Point3, through: Point3, to: Point3| Wire::arc(from, through, to),
    );
    all.function(
        "wire_tangent_arc",
        "an arc of a circle in space that leaves a point in a direction, on its way to another",
        ["from", "!leave", "to"],
        |from: Point3, leave: Direction, to: Point3| Wire::tangent_arc(from, leave, to),
    );
    all.function(
        "wire_bent",
        "straight lines from corner to corner with an arc of this radius at each of them, as a tube or a handle is bent. Repeat the first corner at the end to close it",
        ["corners", "!radius"],
        |corners: List<Point3>, radius: Length| Wire::bent(&corners.0, radius),
    );
    all.function(
        "wire_helix",
        "a screw line that climbs by `pitch` with each turn, up to `height` above where the axis starts. It turns like common screws if `hand` is not named",
        ["!radius", "!pitch", "!height", "!around", "!hand"],
        |radius: Length, pitch: Length, height: Length, around: Axis, hand: Option<Hand>| {
            Wire::helix(radius, pitch, height, hand.unwrap_or_default(), around)
        },
    );
    all.function(
        "wire_bezier",
        "a curve that leaves the first point towards the second one and arrives at the last one from the one before it, as drawing programs have it",
        ["points"],
        |points: List<Point3>| Wire::bezier(&points.0),
    );
    all.function(
        "at",
        "the point at a part of the way, from 0 at its start to 1 at its end",
        ["wire", "part"],
        |wire: Wire, part: f64| wire.at(part),
    );
    all.function(
        "direction",
        "the direction that it has at a part of the way, from 0 at its start to 1 at its end",
        ["wire", "part"],
        |wire: Wire, part: f64| wire.direction(part),
    );
    all.function(
        "reversed",
        "the same from its end to its start",
        ["wire"],
        |wire: Wire| wire.reversed(),
    );
    all.function(
        "wire_circle",
        "a full circle in space. The axis goes through its center",
        ["!radius", "!around"],
        |radius: Length, around: Axis| Wire::circle(radius, around),
    );
    all.function(
        "wire_through",
        "a smooth curve through all points in their order",
        ["points"],
        |points: List<Point3>| Wire::through(&points.0),
    );
    all.function(
        "wire_ring_through",
        "a smooth ring through at least three points. Do not repeat the first one",
        ["points"],
        |points: List<Point3>| Wire::ring_through(&points.0),
    );
    all.function(
        "joined_wires",
        "one wire from several that meet end to end, in any order",
        ["wires"],
        |wires: List<Wire>| Wire::joined(&wires.0),
    );
    all.function(
        "on",
        "lays it on a plane in space, as an outline of a `loft` or the loop of a `patch`",
        ["outline", "plane"],
        |own: Loop, plane: Plane| own.on(plane),
    );
    all.function(
        "on",
        "lays it on a plane in space",
        ["path", "plane"],
        |own: Path, plane: Plane| own.on(plane),
    );
    all.function(
        "moved",
        "moves, turns, mirrors or stretches it",
        ["wire", "by"],
        |own: Wire, by: Move| own.moved(by),
    );
    all.function(
        "is_closed",
        "whether it ends where it starts",
        ["wire"],
        |own: Wire| own.is_closed(),
    );
    all.function("start", "where it starts", ["wire"], |own: Wire| {
        own.start()
    });
    all.function("end", "where it ends", ["wire"], |own: Wire| own.end());
    all.function(
        "length",
        "its length along all curves",
        ["wire"],
        |own: Wire| own.length(),
    );
}

fn surfaces(all: &mut Registry) {
    all.case::<LineEnds, _, _>("Open", "at its first and its last point", [], || {
        LineEnds::Open
    });
    all.case::<LineEnds, _, _>("Ring", "it is a ring, and its last point goes on smoothly to its first. Do not repeat the first point", [], || LineEnds::Ring);
    all.function(
        "surface_through",
        "a smooth surface through every point of a grid, row by row. Its front is on the side from which rows run to the right and follow upward. A first or last row that is one point again and again closes it there, as at the top of a dome",
        ["rows", "!row_ends", "!column_ends"],
        |rows: Lists<Point3>, row_ends: Option<LineEnds>, column_ends: Option<LineEnds>| {
            FreeSurface::through(&grid(rows), ends(row_ends, column_ends))
        },
    );
    all.function(
        "surface_near",
        "stays within a distance of measured points and leaves out their noise. Take a little more than the points are off",
        ["rows", "!within", "!row_ends", "!column_ends"],
        |rows: Lists<Point3>, within: Length, row_ends: Option<LineEnds>, column_ends: Option<LineEnds>| {
            FreeSurface::near(&grid(rows), within, ends(row_ends, column_ends))
        },
    );
    all.function(
        "surface_from_controls",
        "follows a grid of control points as a NURBS surface does, by the third degree without other wishes. `weights` has the same rows as the points. An open row of n points takes n + degree + 1 knots, and a ring n + 1",
        ["controls", "!degree_along", "!degree_up", "!weights", "!row_ends", "!column_ends", "!knots_along", "!knots_up"],
        |controls: Lists<Point3>, degree_along: Option<i64>, degree_up: Option<i64>, weights: Option<Lists<f64>>, row_ends: Option<LineEnds>, column_ends: Option<LineEnds>, knots_along: Option<List<f64>>, knots_up: Option<List<f64>>| {
            let usual = ControlOptions::default();
            let degree = |asked: Option<i64>, usual| asked.map_or(Ok(usual), |count| counted("degree", count));
            let how = ControlOptions {
                degree_along: degree(degree_along, usual.degree_along)?,
                degree_up: degree(degree_up, usual.degree_up)?,
                weights: weights.map(grid),
                ends: ends(row_ends, column_ends),
                knots_along: knots_along.map(|own| own.0),
                knots_up: knots_up.map(|own| own.0),
            };
            FreeSurface::from_controls(&grid(controls), &how)
        },
    );
    all.function(
        "spot",
        "the place this far along the rows and up the columns, both from 0 to 1",
        ["surface", "along", "up"],
        |own: FreeSurface, along: f64, up: f64| own.spot(along, up),
    );
    all.open::<SurfaceSpot>();
    all.case::<WallSide, _, _>(
        "Front",
        "in front of the surface, which becomes the back of the wall",
        [],
        || WallSide::Front,
    );
    all.case::<WallSide, _, _>(
        "Back",
        "behind the surface, which stays the front",
        [],
        || WallSide::Back,
    );
    all.case::<WallSide, _, _>("Middle", "half on each side", [], || WallSide::Middle);
    all.function(
        "with_thickness",
        "a wall of the same thickness everywhere, square to the surface. Where it bends too tightly, the fault says which wall fits",
        ["surface", "wall", "side"],
        |own: FreeSurface, wall: Length, side: WallSide| own.with_thickness(wall, side),
    );
    all.function(
        "down_to",
        "a block between the surface and a plane below it, with upright sides",
        ["surface", "floor"],
        |own: FreeSurface, floor: Plane| own.down_to(floor),
    );
    all.function(
        "filled",
        "the solid inside a closed surface, with flat lids on its open ends",
        ["surface"],
        |own: FreeSurface| own.filled(),
    );
}

fn lofts(all: &mut Registry) {
    all.case::<LoftEnd, _, _>("Free", "as the outlines nearby suggest", [], || {
        LoftEnd::Free
    });
    all.case::<LoftEnd, _, _>(
        "Along",
        "in this direction everywhere, pointing onward along the loft",
        ["to"],
        LoftEnd::Along,
    );
    all.case::<LoftEnd, _, _>(
        "Leaning",
        "leaning outward by this angle from the way square to the outline. A negative one narrows",
        ["angle"],
        |angle: Angle| LoftEnd::Leaning(angle),
    );
    all.case::<LoftEnd, _, _>(
        "Point",
        "a sharp tip beyond the outline",
        ["tip"],
        LoftEnd::Point,
    );
    all.case::<LoftEnd, _, _>(
        "Round",
        "a tip beyond the outline that is smooth and level, as on a dome",
        ["tip"],
        LoftEnd::Round,
    );
    all.function(
        "loft",
        "a smooth surface through outlines, one after the other, all closed or all open. `filled` or `with_thickness` makes a solid of it. `start_pull` of 2 keeps the direction at the start about twice as long as 1. `guides` are curves from end to end that touch every outline. One that swells past its outlines by more than `bulge` is refused with the place",
        ["outlines", "!start", "!end", "!start_pull", "!end_pull", "!guides", "!bulge"],
        |outlines: List<Wire>, start: Option<LoftEnd>, end: Option<LoftEnd>, start_pull: Option<f64>, end_pull: Option<f64>, guides: Option<List<Wire>>, bulge: Option<Length>| {
            let usual = GuidedLoft::default();
            let how = GuidedLoft {
                start: start.unwrap_or(usual.start),
                end: end.unwrap_or(usual.end),
                start_pull: start_pull.unwrap_or(usual.start_pull),
                end_pull: end_pull.unwrap_or(usual.end_pull),
                guides: guides.map_or(usual.guides, |own| own.0),
                bulge: bulge.unwrap_or(usual.bulge),
            };
            FreeSurface::loft(&outlines.0, &how)
        },
    );
}

fn swept(
    up: Option<Direction>,
    frame: Option<SweepFrame>,
    twist: Option<SweepTwist>,
    size: Option<SweepSize>,
    bulge: Option<Length>,
) -> SurfaceSweep {
    let usual = SurfaceSweep::default();
    SurfaceSweep {
        frame: frame.unwrap_or(usual.frame),
        up: up.unwrap_or(usual.up),
        twist: twist.unwrap_or(usual.twist),
        size: size.unwrap_or(usual.size),
        bulge: bulge.unwrap_or(usual.bulge),
    }
}

fn sweeps(all: &mut Registry) {
    all.function(
        "swept_surface",
        "the skin of an outline that follows a path, as in `circle(radius: 6mm)?.swept_surface(path, size: .EasedTo(2))?`. The origin of the outline runs on the path, square to it, and `up` is where its y points at the start, which is Z if it is not named. The path has to be smooth: use `wire_through` or `wire_bezier` when the skin grows, twists or changes shape and will become a wall, or `wire_bent` for a constant cross-section. `filled` or `with_thickness` makes a solid of it",
        ["outline", "path", "!up", "!frame", "!twist", "!size"],
        |outline: Loop, path: Wire, up: Option<Direction>, frame: Option<SweepFrame>, twist: Option<SweepTwist>, size: Option<SweepSize>| {
            FreeSurface::sweep(&outline, &path, &swept(up, frame, twist, size, None))
        },
    );
    all.function(
        "swept_surface",
        "the same for an outline that changes on its way, as in `[drawing_at(0, foot), drawing_at(1, neck)].swept_surface(path)?`. Holes are left out, and the path cannot be closed. One that swells past its outlines by more than `bulge` is refused with the place",
        ["stops", "path", "!up", "!frame", "!twist", "!size", "!bulge"],
        |stops: List<DrawingAt>, path: Wire, up: Option<Direction>, frame: Option<SweepFrame>, twist: Option<SweepTwist>, size: Option<SweepSize>, bulge: Option<Length>| {
            FreeSurface::sweep_between(&stops.0, &path, &swept(up, frame, twist, size, bulge))
        },
    );
}

fn patches(all: &mut Registry) {
    all.function(
        "patch",
        "a smooth surface across a closed loop, like a skin on a wire. The loop may have any number of sides and need not be flat. It goes through `points` and follows `guides`. `facing` is the side from which it is seen, where the loop does not tell",
        ["outline", "!points", "!guides", "!facing"],
        |outline: Wire, points: Option<List<Point3>>, guides: Option<List<Wire>>, facing: Option<Direction>| {
            let how = PatchOptions {
                points: points.map_or_else(Vec::new, |own| own.0),
                guides: guides.map_or_else(Vec::new, |own| own.0),
                facing,
            };
            FreePatch::across(&outline, &how)
        },
    );
    all.function(
        "spot",
        "the place on the patch in line with a point, seen square to the patch as a whole",
        ["patch", "at"],
        |own: FreePatch, at: Point3| own.spot(at),
    );
    all.function(
        "with_thickness",
        "a wall of the same thickness everywhere, square to the patch",
        ["patch", "wall", "side"],
        |own: FreePatch, wall: Length, side: WallSide| own.with_thickness(wall, side),
    );
    all.function(
        "down_to",
        "a block between the patch and a plane below it, with upright sides",
        ["patch", "floor"],
        |own: FreePatch, floor: Plane| own.down_to(floor),
    );
    all.function(
        "filled",
        "the solid between the patch and its loop, which has to be flat. Join it to a flat face with the same outline, and the face becomes a cap",
        ["patch"],
        |own: FreePatch| own.filled(),
    );
}

fn stretches(all: &mut Registry) {
    all.function(
        "stretched",
        "moves everything in front of a plane and fills the gap, so that a part gets longer and its holes and rounds keep their size. A distance below zero takes a slab out behind the plane. The part has to run straight there",
        ["solid", "at", "!by"],
        |solid: Solid, at: Plane, by: Length| solid.stretched(at, by),
    );
    all.function(
        "stretched_at",
        "moves a flat face along the way it looks, with the rounds and holes beside it, up to the nearest place behind it where the part runs straight",
        ["solid", "face", "!by"],
        |solid: Solid, face: FaceChoice, by: Length| -> Result<Solid> {
            solid.stretched_at(face.on(&solid)?, by)
        },
    );
}
