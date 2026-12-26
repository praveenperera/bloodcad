# Pictures of parts

A wall may be missing or a hole may end too early, and numbers do not show it. So every export draws the design too. The heading of a
picture has the sizes and names what is wrong, and red marks show where.

| File | Shows |
| --- | --- |
| `pictures/overview.png` | all parts that print, for a first look. It has up to twelve |
| `pictures/assembled.png` | the finished object from six sides, one of them cut open |
| `pictures/plate-1.png` | a plate on the bed of the printer, one picture for each |
| `pictures/parts/NAME.png` | a part the way it prints, with its overhangs in orange |
| `viewer.html` | interactive offline 3D viewer for desktop and mobile browsers. It [plays motions and the assembly](motion.md#playback-in-the-viewer) |

Parts have the colors of their filaments, and [reference parts](reference-parts.md) their own. Those are in `assembled.png` and in
`viewer.html`, where a button hides them. What a picture says is wrong does not stop an export, as the checks decide that, and neither
does a picture or `viewer.html` that cannot be written. `Export::notes` has both in words, and one that somebody changed stays. `pictures`
draws the PNGs without a folder, and `viewer` builds `viewer.html`:

```rust
use feruscad::{Design, Exceptions, Part, Point3, Printer, Solid, mm};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let post = Solid::cylinder(mm(20.0), mm(12.0), Point3::ORIGIN)?;
    let cap = Solid::cylinder(mm(24.0), mm(4.0), (mm(60.0), mm(0.0), mm(0.0)))?;
    let parts = vec![Part::new("post", &post)?, Part::new("cap", &cap)?];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![])?;

    let verified = design.verify(&Exceptions::none())?;
    let pictures = verified.pictures()?;
    let names: Vec<&str> = pictures.files.iter().map(|f| f.path()).collect();
    assert_eq!(names[0], "pictures/assembled.png");
    assert_eq!(names[4], "pictures/overview.png");
    assert!(pictures.notes.is_empty());

    let viewer = verified.viewer()?;
    assert_eq!(viewer.path(), "viewer.html");
    assert!(viewer.bytes().starts_with(b"<!DOCTYPE html>"));
    Ok(())
}
```

## Links into the viewer

What stands behind a `#` in the address of `viewer.html` says what it shows, so a link can point at a place. It needs no server:

```text
viewer.html#view=front&cut=z:12&explode=0.4&hide=lid
```

| Key | Value |
| --- | --- |
| `view` | `front`, `back`, `left`, `right`, `top`, `bottom` or `iso` |
| `cut` | an axis and a place on it in mm, such as `x:0` or `z:12.5`. The half before the viewer goes away |
| `explode` | a fraction from 0 to 1, or a percentage such as `40%` |
| `hide` | names of parts with commas between them. A name with a comma, a `&` or a `%` in it is written as in any address, such as `%2C` |

Each key can be left out, and is then as in a viewer that was just opened. A key or a value that the viewer does not know is ignored, and the
others still count. The page also follows a change of the address while it is open. The sliders update the address. See [motion](motion.md#a-link-to-a-view) for playback and percentage cuts.

## A picture before any check

`feruscad look` draws a model without a browser and without a check, and [command.md](command.md#a-picture-without-a-browser) has its options.
`Design::look` is the same in Rust:

```rust
use feruscad::{Design, Direction, Look, LookFrom, Part, Plane, Point3, Printer, Solid, mm};

fn main() -> feruscad::Result<()> {
    let post = Solid::cylinder(mm(20.0), mm(12.0), Point3::ORIGIN)?;
    let cap = Solid::cylinder(mm(24.0), mm(4.0), (mm(0.0), mm(0.0), mm(12.5)))?;
    let parts = vec![Part::new("post", &post)?, Part::new("cap", &cap)?];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![])?;

    let cut = Plane::facing((mm(0.0), mm(0.0), mm(5.0)), Direction::Z)?;
    let looked = design.look(&Look {
        from: LookFrom::Top,
        cut: Some(cut),
        explode: 0.0,
        hide: vec!["cap".into()],
    })?;
    assert!(looked.png.starts_with(b"\x89PNG"));
    assert_eq!(looked.parts[0].name.as_str(), "post");
    assert_eq!(looked.hidden[0].as_str(), "cap");
    Ok(())
}
```

## Pictures of files

`feruscad-view` draws finished files as one PNG with several views and a cut through the middle, or writes a self-contained offline 3D
HTML viewer when `-o` ends in `.html`. It needs no graphics card, window or network.
```sh
feruscad-view base.stl lid.stl -o parts.png                    # six views of two files
feruscad-view out/box -o plate.png --plate 1                   # a folder with parts.json, as it lies on the plate
feruscad-view out/box -o viewer.html                           # interactive offline 3D viewer from an export folder
feruscad-view base.stl -o cut.png --cut x=12 --sides cut,open  # where a wall is thin
feruscad-view base.stl -o hole.png --features --zoom 20,8,5,6  # 6 mm around a place, with the holes numbered
```

It finds two parts in the same place, a surface that is not closed, and a part that floats over its plate, and prints what the heading
says. A broken file gives no picture but with `--flawed`, which shows its open edges.

The library `feruscad_view` gives the same sheets to a program:

```rust
use feruscad_kernel::{BoxPosition, RoundOptions, block, cylinder, v3};
use feruscad_view::{Cut, Mesh, Part, Sheet, View};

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
- A picture is 900 to 3000 pixels wide and has at most 12 views, 20 million triangles and 100 million pixels. An interactive 3D viewer takes
  at most 1 million triangles. More is refused before anything is drawn
