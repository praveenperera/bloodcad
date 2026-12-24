# Pictures of parts

A wall may be missing or a hole may end too early, and numbers do not show it. So every export draws the design too. The heading of a
picture has the sizes and names what is wrong, and red marks show where.

| File | Shows |
| --- | --- |
| `pictures/overview.png` | all parts, for a first look. It has up to twelve |
| `pictures/assembled.png` | the finished object from six sides, one of them cut open |
| `pictures/plate-1.png` | a plate on the bed of the printer, one picture for each |
| `pictures/parts/NAME.png` | a part the way it prints, with its overhangs in orange |

Parts have the colors of their filaments. What a picture says is wrong does not stop an export, as the checks decide that, and
neither does a picture that cannot be written. `Export::notes` has both in words, and a picture that somebody changed stays. `pictures` draws the same without a folder:

```rust
use bloodcad::{Design, Exceptions, Part, Point3, Printer, Solid, mm};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let post = Solid::cylinder(mm(20.0), mm(12.0), Point3::ORIGIN)?;
    let cap = Solid::cylinder(mm(24.0), mm(4.0), (mm(60.0), mm(0.0), mm(0.0)))?;
    let parts = vec![Part::new("post", &post)?, Part::new("cap", &cap)?];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![])?;

    let pictures = design.verify(&Exceptions::none())?.pictures()?;
    let names: Vec<&str> = pictures.files.iter().map(|f| f.path()).collect();
    assert_eq!(names[0], "pictures/assembled.png");
    assert_eq!(names[4], "pictures/overview.png");
    assert!(pictures.notes.is_empty());
    Ok(())
}
```

## Pictures of files

`bloodcad-view` draws finished files as one PNG with several views and a cut through the middle. It needs no graphics card, window or
network.
```sh
bloodcad-view base.stl lid.stl -o parts.png                    # six views of two files
bloodcad-view out/box -o plate.png --plate 1                   # a folder with parts.json, as it lies on the plate
bloodcad-view base.stl -o cut.png --cut x=12 --sides cut,open  # where a wall is thin
bloodcad-view base.stl -o hole.png --features --zoom 20,8,5,6  # 6 mm around a place, with the holes numbered
```

It finds two parts in the same place, a surface that is not closed, and a part that floats over its plate, and prints what the heading
says. A broken file gives no picture but with `--flawed`, which shows its open edges.

The library `bloodcad_view` gives the same sheets to a program:

```rust
use bloodcad_kernel::{BoxPosition, RoundOptions, block, cylinder, v3};
use bloodcad_view::{Cut, Mesh, Part, Sheet, View};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let plate = block(v3(40.0, 30.0, 6.0), BoxPosition::Corner(v3(0.0, 0.0, 0.0)))?;
    let round = |z| RoundOptions { at: v3(20.0, 15.0, z), ..RoundOptions::default() };
    let hole = cylinder(4.0, 10.0, round(-2.0))?;
    let pin = cylinder(4.1, 12.0, round(0.0))?;
    let parts = vec![
        Part::new("plate", Mesh::of_solid(&plate.cut(&hole)?)?)?,
        Part::new("pin", Mesh::of_solid(&pin)?)?,
    ];

    let views = vec![View::Corner, View::Cut(Cut::y(15.0))];
    let drawing = Sheet::new("a pin in its hole", parts).with_views(views).with_width(1200).draw()?;

    // the pin is 0.1 mm too thick all around
    assert_eq!(drawing.overlaps[0].names(), ["plate", "pin"]);
    assert!(drawing.problems[0].starts_with("collision 1: plate and pin share about"));
    // where a point of the part shows, in pixels
    let [x, _] = drawing.panes[1].pixel_of(v3(20.0, 15.0, 3.0));
    assert!((0.0..1200.0).contains(&x));
    let file: Vec<u8> = drawing.picture.to_png();
    assert!(!file.is_empty());
    Ok(())
}
```

- The same parts give the same bytes on every machine and for any number of threads
- `Part::new` refuses a surface that is open or inside out, and names a place. `Part::flawed` draws it with the fault in red
- Overlaps are searched with rays. Common space less than 0.05 mm deep along a ray counts as touching, and the volume in the heading is
  an estimate, a rough one for common space that is much thinner than wide
- A picture is 900 to 3000 pixels wide and has at most 12 views, 20 million triangles and 100 million pixels. More is refused before
  anything is drawn
