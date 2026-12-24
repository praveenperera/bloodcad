//! Walls of even thickness, plates, offsets and faces that move

use bloodcad::{Length, Result, Solid, WallWay, Walled};

use super::FaceChoice;
use crate::host::Registry;

pub(super) fn register(all: &mut Registry) {
    all.open::<Walled>();
    all.open::<WallWay>();
    exact(all);
    on_any_way(all);
}

fn exact(all: &mut Registry) {
    all.function(
        "shell",
        "hollows a part out and leaves a wall inside its surface. The `open` faces get none, so the hollow opens there, as in `part.shell(open: faces().facing(Z), wall: 2mm)?`",
        ["solid", "!open", "!wall"],
        |solid: Solid, open: FaceChoice, wall: Length| solid.shell(&open.on(&solid)?, wall),
    );
    all.function(
        "hollow",
        "hollows a part out and leaves the space inside closed. The top of it needs something that carries it while it prints",
        ["solid", "!wall"],
        |solid: Solid, wall: Length| solid.hollow(wall),
    );
    all.function(
        "shell_around",
        "a wall around the outside of a part, without the part itself, as for a cover, a case or a mold. The `open` faces get none, and the wall ends in line with them",
        ["solid", "!open", "!wall"],
        |solid: Solid, open: FaceChoice, wall: Length| solid.shell_around(&open.on(&solid)?, wall),
    );
    all.function(
        "offset",
        "moves the whole surface outward, or inward for a distance below zero. Outer edges get rounds when it grows, and inner ones when it shrinks. For the room around a part that goes into another one",
        ["solid", "distance"],
        |solid: Solid, distance: Length| solid.offset(distance),
    );
    all.function(
        "thicken",
        "a plate over some faces of a part, on their outside, or inside for a thickness below zero. It is a solid of its own",
        ["solid", "faces", "!thickness"],
        |solid: Solid, faces: FaceChoice, thickness: Length| {
            solid.thicken(&faces.on(&solid)?, thickness)
        },
    );
    all.function(
        "move_faces",
        "moves some faces outward, or inward for a distance below zero. The faces around them grow or shrink to meet them, and edges stay sharp, as for more room in a hole or a taller boss. `others` moves all other faces too",
        ["solid", "faces", "!distance", "!others"],
        |solid: Solid, faces: FaceChoice, distance: Length, others: Option<Length>| {
            let faces = faces.on(&solid)?;
            solid.move_all_faces(&faces, distance, others.unwrap_or(Length::ZERO))
        },
    );
}

fn on_any_way(all: &mut Registry) {
    all.function(
        "any_shell",
        "hollows any part out, also where `shell` refuses. The exact way goes first, and a grid after it. `way` says which one it was and how far off the grid is, and `solid` is the part. The cells are a quarter of the wall, or as large as `cell` says",
        ["solid", "!open", "!wall", "!cell"],
        |solid: Solid, open: FaceChoice, wall: Length, cell: Option<Length>| {
            solid.any_shell(&open.on(&solid)?, wall, cell)
        },
    );
    all.function(
        "any_hollow",
        "hollows any part out and leaves the space inside closed, like `any_shell`",
        ["solid", "!wall", "!cell"],
        |solid: Solid, wall: Length, cell: Option<Length>| solid.any_hollow(wall, cell),
    );
    all.function(
        "any_shell_around",
        "a wall around any part, like `any_shell`. The inside of the wall is always exact",
        ["solid", "!open", "!wall", "!cell"],
        |solid: Solid, open: FaceChoice, wall: Length, cell: Option<Length>| {
            solid.any_shell_around(&open.on(&solid)?, wall, cell)
        },
    );
    all.function(
        "any_offset",
        "moves the whole surface of any part, like `any_shell`. From a grid all of the surface is new, and edges are rounded by up to a cell",
        ["solid", "distance", "!cell"],
        |solid: Solid, distance: Length, cell: Option<Length>| -> Result<Walled> {
            solid.any_offset(distance, cell)
        },
    );
}
