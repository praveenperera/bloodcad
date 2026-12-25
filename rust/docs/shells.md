# Walls, plates and offsets

`shell` hollows a part out and leaves a wall of even thickness. The faces that you choose stay open.

```rust
use bloodcad::{Direction, FaultCode, Length, Point3, Solid, WallWay, edges, faces, mm};

fn main() -> bloodcad::Result<()> {
    // a box with round corners, open at the top, with walls of 2 mm
    let block = Solid::block(mm(60.0), mm(40.0), mm(20.0), Point3::ORIGIN)?;
    let block = block.fillet(&block.find_edges(&edges().along(Direction::Z))?, mm(6.0))?;
    let top = block.find_faces(&faces().facing(Direction::Z))?;
    let tray = block.shell(&top, mm(2.0))?;
    assert_eq!(tray.bounds(), block.bounds());

    // a cover that goes over it with 0.2 mm of room on every side
    let room = block.offset(mm(0.2))?;
    let floor = room.find_faces(&faces().facing(-Direction::Z))?;
    let cover = room.shell_around(&floor, mm(1.6))?;
    assert!(cover.volume() < block.volume());

    // the top 5 mm higher, and a plate of 3 mm on it as a part of its own
    let taller = block.move_faces(&top, mm(5.0))?;
    assert!((taller.bounds().size().z - mm(25.0)).in_mm().abs() < 1e-9);
    let plate = block.thicken(&top, mm(3.0))?;
    assert!((plate.bounds().size().z - mm(3.0)).in_mm().abs() < 1e-9);

    // a wall without room is refused
    let fault = block.hollow(mm(15.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::NoWallRoom);

    // `any_shell` always says which way it went, and how far off a grid is
    let made = block.any_shell(&top, mm(2.0), None)?;
    match made.way {
        WallWay::Exact => assert_eq!(made.solid.grid_error(), Length::ZERO),
        WallWay::Grid { error, left_out, .. } => assert!(error < mm(0.5) && left_out == Length::ZERO),
    }
    Ok(())
}
```

## Steps

- `shell` leaves the wall inside the surface, so the outside keeps its size. `hollow` does the same without an opening
- `shell_around` puts the wall outside and takes the part away, as for a case or a mold. It ends in line with the open faces
- `offset` grows or shrinks the whole part. Outer edges get rounds when it grows, and inner ones when it shrinks
- `move_faces` moves some faces and keeps edges sharp, for more room in a hole or a taller boss. `move_all_faces` moves the others too
- `thicken` makes a plate over some faces, outside or for a thickness below zero inside

## How even a wall is

- The corners of the facets on the new surface are at the thickness from the old one. The middle of a facet over a round face or a
  rounded edge is closer, by up to half a percent of the thickness, which is 0.01 mm at 2 mm and 0.05 mm at 10 mm. Where sharp
  edges meet in a corner it can be 0.04 mm closer at any thickness
- The sides of a plate from `thicken` go on along the faces beside it, so it lies flush with them and is no straight prism. Beside a face that
  turns by less than 20 degrees they stand upright on the edge. The end of a wall from `shell_around` beside an open face does the same
- A face ends at the next edge, however little the one behind it leans. Only a face that goes on without an edge, as a round into its walls, is
  taken with it
- Where two faces bend by less than 30 degrees, their walls meet in a corner without a round. It stands out by up to 4 percent of the
  thickness
- A wall that cannot be even is refused. The fault has the place, how thick the wall would be there, and the call that can still build it

## When a wall is refused

- `no_wall_room` means that the wall is too thick for the part. Use a thinner one
- `no_exact_wall` means that the faces of the part do not give this wall, as where they bend more sharply than it is thick. `any_shell`,
  `any_hollow`, `any_shell_around` and `any_offset` try the exact way first and a grid after it
- A shoulder that meets a neck, or any round part on another, can leave ledges of a few thousandths of a mm2 between the facets of the two.
  They look along the axis as well, so `faces().facing(Direction::Z)` opens them too, and there is no wall there. Open one face, as with
  `topology()?.first_face(&top, Order::Largest)?`, or turn the whole outline in one step
- A grid rounds what comes from it by its cells, about a quarter of the thickness. `WallWay::Grid` says how far off that is, and how far
  the parts reach that are too narrow for it. Checks that need it more exact answer `not_clear`
- Round edges after the hollow is made, or choose rounds that are larger than the wall. A round smaller than the wall leaves a sharp edge
  inside
