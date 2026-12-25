# Rounds and chamfers

`fillet` rounds edges and `chamfer` cuts them flat. Both work on edges that you name or describe, as in [faces.md](faces.md), and on
outward and inward edges alike: an outward one loses material, and an inward one, such as the foot of a post, gains some.

```rust
use feruscad::{Across, Direction, FaceName, FaultCode, Point3, RoundRoom, Solid, degrees, edges, faces, mm};

fn main() -> feruscad::Result<()> {
    let plate = Solid::block(mm(60.0), mm(40.0), mm(6.0), Point3::ORIGIN)?.named("plate")?;
    let post = Solid::cylinder(mm(6.0), mm(20.0), Point3::ORIGIN)?.named("post")?;
    let part = plate.join(&post)?;

    // the four uprights of the plate, by what they are
    let part = part.fillet(&part.find_edges(&edges().along(Direction::Z))?, mm(5.0))?;

    // the foot of the post and its rim, by the names of the faces beside them
    let (post, plate) = (FaceName::feature("post"), FaceName::feature("plate"));
    let foot = part.named_edges(&post.side(0, 1), &plate.end())?;
    let part = part.fillet(&foot, mm(3.0))?;
    let rim = part.named_edges(&post.side(0, 1), &post.end())?;
    let top = part.named_faces(&post.end())?;
    let part = part.chamfer_from(&rim, &top, mm(1.0), Across::Angle(degrees(60.0)))?;

    // a radius that does not fit is refused, and the fault says where, and what fits
    let rim = part.named_edges(&plate.end(), &plate.side(0, 4))?;
    let fault = part.fillet(&rim, mm(8.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::NoEdgeRoom);
    assert!(fault.place.is_some() && fault.required.is_some());
    assert_ne!(part.fillet_room(&rim, mm(8.0))?, RoundRoom::Enough);

    // rounds go away again
    let rounds = part.find_faces(&faces().cylinder().with_radius(mm(5.0)))?;
    let sharp = part.without_faces(&rounds)?;
    assert_eq!(sharp.topology()?.find_edges(&edges().along(Direction::Z))?.len(), 4);
    Ok(())
}
```

- A round is the surface that a ball leaves which rolls along both faces. The facets of a round are within 0.01 mm of that surface along a
  straight edge and within 0.02 mm along a curved one. At a corner of a box they can be 0.03 mm off, and at the tip of a slim spike more
  than 0.2 mm, with no fixed limit
- An edge that goes on smoothly is one edge, so the rim of a hole or the outline of a rounded box needs one place only. It ends where one of
  its two faces ends, however little the next one leans, and the round runs out over that one. Only in a part from a file, whose faces are
  not known, facets that turn by less than 20 degrees count as one face
- Choose all edges that meet at a corner in one step. Then the ball rounds the corner too, or a smooth patch does where outward and inward
  edges meet. One after the other gives another corner, or none
- `fillet_each` takes edges with radii of their own. Two of them that meet beside a sharp edge cross in a line. `fillet_varying` changes the
  radius along an edge that has two ends
- `chamfer_from` goes a distance along the faces that you give, and another one, or an angle, on the other side
- Large sizes are never cut short in silence. The fault names a place, the size asked for and one that was tried and works.
  `fillet_room` looks for the largest one
- Do rounds late. Each one needs room, and the steps after it have to find their edges among more faces
- `without_faces` takes away holes, pockets, bosses, rounds and chamfers, when all of their faces are chosen. Everything else keeps its name
