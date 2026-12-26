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
| `main`, `folder` | the program `feruscad-view`: `main.rs`, `args.rs`, `program.rs`, `folder.rs` | same pictures, own words for errors |
| `kit/pictures.blood` | `crates/feruscad/src/pictures.rs`: `Verified::pictures`. `export` writes them too | same names, sizes and views |
| `models/calibration`, `docs/start.md`, `docs/printers.md` | `models/calibration.fcad`, `feruscad calibrate`, `docs/printers.md` | same sizes |

`docs/pictures.md` shows the pictures of a design, the program and the library, and `docs/printers.md` how a part gets its fits and how to
print the calibration plate.

## Compared

| Pictures | Same | Different |
| --- | --- | --- |
| Six designs and files, with 45 pictures of all views, cuts, zooms, overhangs, beds and marks | 81,662,618 pixels | 0 |
| 500 random ones, 100 each of whole, from the side, cut, close by and broken | 500 pictures and what they say is wrong | 0 |
| Pictures of a design: the box with a lid, and the nameplate raised, engraved and in two colors | every pixel | 0 |
| Pictures of a curved channel in pieces | all but 26,000 to 73,000 pixels in each | those, most of them by 1 of 255 |

These counts are from before the changes of rulers, captions, names of marks and the scale (below). With them 110,380 of the 81,662,618
pixels differ, in those places.

The channel differs since its solid does, in the last digits of its points. The same STL files give the same pictures in both.

The files of the calibration part agree with those of Blood for rods of 3, 5 and 8 mm in the size, place, volume and area of each body, and
both refuse one of 9 mm. `cli/tests/kits.rs` compares them.
Blood takes the step around the first layer of each foot as an option of the part (`relief`), and leaves it out of the pictures. The model in Rust
builds the step itself, so the pictures show it, with up to 9 mm² of overhang below it.

`feruscad-compare pictures FIRST SECOND` counts the pixels of two files or folders. `stress digest pictures` gives a line for each random
picture, and `stress pictures` holds them against rays through all triangles, away from edges: 0 wrong.

The tests of the crate need no reference. They hold boxes, balls, cylinders and turned plates against formulas, owner and height at
every sample of ten views, and show that an overlap of 0.1 mm, a hole of 0.4 mm and a gap of 0.4 mm are seen.

| Processor time | Blood | Rust |
| --- | --- | --- |
| Box with a lid, six views | 0.16 s | 0.15 s |
| Channel, ten views, 2,400 pixels wide | 0.38 to 0.44 s | 0.34 s |
| Calibration part | 0.19 s | 0.13 s |

The pictures of an export take 0.3 s for the box with a lid and 1 s for a channel of seven parts, with 8 threads, and up to 410 MB until
they are written. With 2 threads that is 0.8 s, 1.5 s and 130 MB.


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
- **Pictures side by side end where the last one ends.** Blood adds one empty row of pixels
- **The upright ruler names the top of the parts.** In Blood that number fell out of the field in each view that a part fills
- **A word longer than a line goes on in the next one.** Blood breaks at spaces only, so a long name ran off the picture
- **The volume of an overlap comes from the direction that sees its largest side**, and not from the one that finds the most. For a layer of
  0.1 mm between two boxes that was off by a third, and now by less than 2 of 100
- **Names of marks at the same place stand above each other**, as far as five of them have room near their mark. In Blood the last one covers
  the others
- **A caption is whole or shorter.** A narrow view cut it off within a word or a number. The number of the scale no longer runs into the
  ends of its bar, and stays inside of the view
- **The number of the scale is as long as its bar.** Blood stops at six decimals, so a very close zoom has a bar of `0 mm`
- **A mark outside of what a zoom shows is not drawn.** In Blood it can cover the ruler, the caption or the scale
- **Overhangs are named for each limit.** Blood adds the areas of parts with different limits, and names the last limit
- **Points that no triangle needs do not count for the size.** In Blood the corners of a triangle without area still make its part larger
- **A zoom counts the way from its place to the parts**, and is at least a millionth of a millimeter wide. Blood counts only the parts, so a
  narrow zoom far away overflowed, or left no room beside its rulers
- **The level ruler has room for its number at the left in each view.** Blood takes the low ends of the parts for it, so from the back and in a
  zoom a long number covered the axes
- **An old picture that cannot be taken away stops no export.** It is named with those that could not be written
- The program is `feruscad-view` and not `view`. `clap` reads its options, so its help and its errors look as in the other programs

## Left out

- Pictures of a movement. They need the parts of a design in more than one place, and a scene of their own beside
  `assembled` and `plate`

## Not proven

- The volume of an overlap is an estimate from 256 rays along its longer side. For common space that is about as thin as the distance
  between two rays in two directions, such as a needle, it stays rough. The place and the marks are right
