# Pictures in Rust

What became of the Blood package `view/`, which draws parts as PNG files, and of the pictures that `kit/` makes of a design. "Same"
means the same color in every pixel and the same words in the heading and on the command line.

| Blood (`view/`, others named) | Rust (`crates/view/src`, others named) | State |
| --- | --- | --- |
| `space`, `text` | `camera.rs`, `words.rs`. Points and boxes are those of the kernel | same |
| `mesh`, `stl`, `solid` | `mesh.rs`, `mesh/shells.rs`. `files` reads STL files | same |
| `part` | `part.rs` | same |
| `raster` | `raster.rs`, `layer.rs`, `ink.rs` | same |
| `crowd` | `crowd.rs` | same |
| `overlap` | `overlap.rs` | same |
| `picture` | `picture.rs`. The `png` crate packs the file | same pixels, other bytes |
| `font` | `font.rs` | same |
| `pane`, `annotate` | `camera.rs`, `pane.rs`, `pane/{outline,annotate,marks}.rs`, `scene.rs`, `paint.rs` | same |
| `sheet` | `sheet.rs`, `sheet/{layout,heading}.rs`, `error.rs` | same |
| `main`, `folder` | the program `bloodcad-view`: `main.rs`, `args.rs`, `program.rs`, `folder.rs` | same pictures, own words for errors |
| `kit/pictures.blood` | `crates/bloodcad/src/pictures.rs`: `Verified::pictures`. `export` writes them too | same names, sizes and views |

`docs/pictures.md` shows the pictures of a design, the program and the library.

## Compared

COUNTS

## Changed on purpose

- **Limits that hold before memory is taken.** A picture has at most 20 million triangles and 100 million pixels, and its views are drawn
  a few at a time. Blood allows a billion triangles and asks for memory first
- **Errors say where and how much**: the place of an open edge or of a body that is inside out, the number of a wrong triangle, and the
  narrowest zoom that these parts take
- **Wrong numbers are refused where they come in.** A bed without a size, an angle outside of 0 to 90 degrees and a color for triangles
  that a part does not have stop a Blood program. Here they are errors, or change nothing
- **`parts.json` is read into types.** Its files must lie inside of the folder, a file with another check sum is refused, and an error
  names the part. Colors may be short, as in `#0a0`
- **No picture stops an export.** One that cannot be drawn or written is a note, and one that somebody changed stays. Blood refuses the
  whole export for either
- Names in the heading are broken between letters and not between bytes
- The program is `bloodcad-view` and not `view`. `clap` reads its options, so its help and its errors look as in the other programs

## Left out

- Pictures of a movement. They need the parts of a design in more than one place, and a scene of their own beside
  `assembled` and `plate`

## Not proven

- The volume of an overlap is an estimate, as in Blood. For common space that is only as thick as the distance between two rays it can be
  off by a third. The place and the marks are right
