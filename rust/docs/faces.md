# Faces and edges

A step such as a round or a second hole needs to know which face or edge it works on. Point at one by what it is, never by a
number, so that the model still works at other sizes.

```rust
use bloodcad::{Direction, FaceName, Point3, Solid, Surface, edges, faces, mm};

fn main() -> bloodcad::Result<()> {
    let (width, height) = (mm(60.0), mm(5.0));
    let plate = Solid::block(width, mm(40.0), height, Point3::ORIGIN)?.named("plate")?;
    let post = Solid::cylinder(mm(6.0), mm(12.0), Point3::ORIGIN)?.named("post")?;
    let part = plate.join(&post)?;

    // by name: the end of a block is its top, and side 0 of 1 is the wall of a cylinder
    let (post, plate) = (FaceName::feature("post"), FaceName::feature("plate"));
    let foot = part.named_edges(&post.side(0, 1), &plate.end())?;
    let Surface::Cylinder { radius, .. } = part.named_surface(&post.side(0, 1))? else {
        unreachable!("a post is round")
    };
    assert_eq!(radius, mm(6.0));

    // by what it is: the highest flat face that looks up
    let top = part.find_face(&faces().facing(Direction::Z).at_distance(mm(12.0), Point3::ORIGIN))?;
    assert_eq!(top.center().z, mm(12.0));
    assert_eq!(part.find_edges(&edges().round().concave())?, foot);

    // a post of another radius is not there, and the fault says what is
    let fault = part.find_face(&faces().cylinder().with_radius(mm(7.0))).unwrap_err();
    assert_eq!(fault.code.as_str(), "not_found");
    assert_eq!(fault.measured, Some(mm(6.0).into()));
    Ok(())
}
```

## Names

- `solid.named("post")` names a shape. Do it right after the shape is made. Moves, joins and cuts keep the name on its faces
- `start()` and `end()` are where a sweep begins and ends: the bottom and the top of a block, or the floor of a hole that was cut with a
  named cylinder. `side(n, of)` is one wall. A block has four: front, right, back and left
- `with_new_faces_named("pocket", &before)` names what an edit added, and `with_faces_named` a face that you found
- `named_surface` gives the plane, axis or radius, also when the face is in pieces. `named_faces` and `named_edges` give what a step works on
- A name never moves to another face. If its face is gone, joined with a neighbor, or the outline has another number of sides, you get a
  fault that says so and names what is left

## Descriptions

- `faces()`, `edges()` and `corners()` start a description. Each call narrows it: `edges().round().with_radius(mm(3.0)).on_plane(top)`
- `find_face` and `find_edge` want exactly one. `find_faces` and `find_edges` want at least one, for a step that works on all of them
- `facing` goes by the mean direction of a round face, so a dome on top faces up. A face that goes all the way around, such as the shoulder
  of a bottle, a rounded rim or a pipe bend, faces nowhere and does not come along
- `not`, `or` and `any_of` combine descriptions. `beside` and `between` go by the faces next to it
- `solid.topology()` answers more questions about one solid: `edges_of`, `faces_of`, `names_of`, `drawing_of`, `first_face`

A face, an edge or a selection belongs to the solid that it was found on. After a cut, find it again.
