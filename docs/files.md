# Files of other programs

A scan, a downloaded part, a panel from a drawing program or a logo comes in as a solid or a drawing, and goes on like one
that the model made. The model reads the bytes, and `feruscad` reads the format.

```rust
use feruscad::{DrawingFile, FileUnit, MeshFile, ScaleSource, Solid, mm, write_stl_text};

fn main() -> feruscad::Result<()> {
    // a panel from a drawing program, with its size in real units
    let svg = br#"<svg width="60mm" height="40mm" viewBox="0 0 60 40">
        <rect width="60" height="40" rx="5"/>
        <circle cx="30" cy="20" r="8"/>
        <text x="4" y="8">front</text>
    </svg>"#;
    let file = DrawingFile::svg(svg)?;
    assert_eq!(file.scale_source(), ScaleSource::File);
    // letters have to be paths, so the text is left out, and the file says so
    assert_eq!(file.skipped(), [("text".to_owned(), 1)]);
    let panel = file.drawing()?.extrude(mm(3.0))?;
    assert_eq!(panel.bounds().size().x, mm(60.0));

    // an STL file has no unit, so the model says which one it is
    let bytes = write_stl_text(&[panel], "panel")?;
    let scan = MeshFile::stl(bytes.as_bytes(), FileUnit::Millimeter)?.solid()?;
    let slot = Solid::block(mm(4.0), mm(30.0), mm(10.0), (mm(10.0), mm(-20.0), mm(0.0)))?;
    assert!(scan.cut(&slot)?.volume() < scan.volume());

    // a fault names the line
    let fault = DrawingFile::svg(b"<svg>\n<circle r='much'/></svg>").unwrap_err();
    assert_eq!(fault.to_string(), "SVG file: line 2: a number is missing or malformed [bad_file]. \
        Hint: check that this is a file of the named format, and export it again");
    Ok(())
}
```

| File | Call | Unit |
| --- | --- | --- |
| STL, binary or text | `MeshFile::stl(bytes, unit)` | none in the format, so name it |
| OBJ | `MeshFile::obj(bytes, unit)` | none in the format, so name it |
| 3MF | `MeshFile::threemf(bytes)` | from the file. The format says millimeters where it is left out |
| GLB | `MeshFile::glb(bytes)` | meters by the format. `glb_in(bytes, unit)` for programs that wrote others |
| DXF as text | `DrawingFile::dxf(bytes, &options)` | from the file, or from `options.unit` |
| SVG | `DrawingFile::svg(bytes)` | from a `width` in mm, cm, in, pt, pc or Q, or `svg_in(bytes, unit)` |
| The `d` of an SVG path | `DrawingFile::svg_path(d, unit)` | name it |
| PNG as heights | `HeightPicture::png(bytes, channel)` | heights from 0 to 1, in 65,536 steps with 16 bits |

- `scale_source()` is `Assumed` when a drawing names no unit. A unit is one millimeter then. Check a size that you know before
  you use the drawing
- `parts()` of a mesh file have a name, and in 3MF and GLB files a color. A 3MF part of a slicer also has its filament
  `slot()`. `solids()` splits a part into its bodies, and `painted()` gives them with the colors of their faces
- A mesh that is open, inside out or passes through itself is a fault with the place. Nothing is repaired in silence. `repaired()`
  makes a solid of it and says what it changed, as [repair.md](repair.md) shows
- `outlines()` of a drawing file have the layer or the `id` as their name. Take them one by one when some are open or cross each
  other. `open_paths()` gives the ones that are open, and `close()` joins the ends of one
- `DxfOptions { layer, .. }` reads one layer. All others are ignored then, with everything in them that the reader does not know
- `skipped()` counts what is left out: texts, blocks, hatches and hidden shapes of drawings, `clip-path` and `mask`, whose
  shapes stay whole, and supports, hidden meshes and lines of meshes. What would change a shape, such as a pose or packed triangles, is a fault instead
- A file may have up to 512 MB and 4,000,000 triangles, or 200,000 curves
- `write_obj` and `write_stl_text` write solids for other programs. For a printer, export the verified design
- [step.md](step.md) shows how to read a STEP file of a maker, and how to write one for a CAD program

`Painted` holds a solid with colors and tags on its faces, which `join`, `cut` and `moved` carry along.
`solid.painted().with_face_color(&face, color)?` starts one.
