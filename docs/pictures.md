# Pictures of parts

`view` draws a part as a PNG file, in plain Blood without a graphics card. Look at
the picture before you print. Volume and size do not tell you that a hole is on the
wrong side, that a cavity is sealed or that two parts are in each other's way.

```sh
. scripts/env.sh
blood build view.main --release -o build/view
build/view bracket.stl -o bracket.png
```

In a folder of your own designs, `./bloodcad.sh view bracket.stl -o bracket.png` does the same.

`-o` makes the folder of the picture if it is not there.

![A tray from four views, two of them cut open](pictures/tray.png)

One sheet contains six views: top, isometric from above, isometric from below, front, right,
and a cross-section through the middle. The cross-section's title shows where it cuts. The cut
moves automatically in three cases:

- The midpoint runs inside a wall (such as a tray divider), so the cut shifts to
  the nearest adjacent plane that shows more
- It misses every sealed cavity, so it moves through the largest one
- It slices through empty air, so it moves through the largest body

Flat pieces of a broken mesh may leave nothing to slice, omitting this view.
The sheet is 1500 pixels wide so small labels stay readable.

A model with `kit` gets its pictures from `export`: `pictures/overview.png` has all parts in one, each from above, from below and
cut open, and [models.md](models.md) names the others.

## Reading a sheet

- The heading lists the size, min and max coordinates, volume, and
  color of each part. It also names the largest sealed cavities (visible only in a cut)
  and counts any remaining ones. A red bar flags a problem.
- Orthographic views include rulers with part coordinates in mm so you can read
  feature positions directly. Black labels mark part extents. These views share one
  scale unless labeled "larger scale".
- Every view has its own scale bar and axes: x red, y green, z blue.
- Background paper visible inside a part indicates a through-hole. A pocket shows a floor in
  the part's color with soft shading along its walls.
- Hatched yellow shows solid material sliced by the cut plane. Dark lines mark outlines
  and edges sharper than 30 degrees. Lines dense enough to blur together (such as hundreds
  of narrow facets) are omitted; `--zoom` brings them back.

| Mark | Meaning |
| --- | --- |
| Orange | Leans out more than the angle given with `--overhangs` |
| Pink | The face chosen with `--face` |
| Ring with a cross, P1 | A place given with `--point`. It shows through the part |
| Ring with a cross, 1 | A feature, with `--features`. The list in the terminal tells what it is |
| Red area in a ring | Two parts are in the same place |
| Thick red line | An edge without a triangle on each side, with `--flawed` |
| Red surface | The inner side of a surface, so part of the mesh is inside out |

## Options

| Option | Use |
| --- | --- |
| `--sides LIST` | Any of `top`, `bottom`, `front`, `back`, `left`, `right`, `corner`, `under`, `cut` and `open`, joined by commas. One or two views come out larger |
| `--cut PLACE` | Where `cut` and `open` cut. See below |
| `--size PIXELS` | Width of the picture, 900 to 3000. Use `--zoom` for more detail |
| `--title TEXT` | Heading of the picture |
| `--see-through NAME` | Draws a part see-through, with its hidden edges. `all` means every part |
| `--overhangs [DEGREES]` | Marks faces that need support, 45 if you give no angle |
| `--zoom X,Y,Z,MM` | Shows only what is around a place, MM millimeters across. Use it for small features and collisions |
| `--point X,Y,Z` | Marks a place |
| `--face X,Y,Z` | Marks the face nearest to a place, up to its sharp edges |
| `--features` | Numbers the holes, slots, rounds and other features of one STL file in the picture, and prints the list |
| `--flawed` | Draws a mesh that is not closed or is inside out |

A value may follow a space or an equals sign: `--zoom 0,0,5,8` or `--zoom=0,0,5,8`.

You can give several files, `--see-through`, `--point` and `--face` several times.
Parts are drawn where their files put them.

Cuts:

| `--cut` | Takes away | Seen from |
| --- | --- | --- |
| `x`, `x=12` | what is right of the middle, or of x = 12 | the right |
| `y`, `y=12` | what is in front of it | the front |
| `z`, `z=12` | what is above it | the top |
| `-x`, `-y=12`, ... | the other side | the other side |
| `1,1,0@5,5,0` | the side that the direction 1,1,0 points to, from the point 5,5,0 | that side |

With `--cut`, the bottom-corner view is replaced by an opened cutaway of the part. A cut that
intersects no material is refused, including one through empty air between two parts.

## Several parts

```sh
build/view gear-a.stl gear-b.stl --sides top,corner --zoom 20,0,8,14 -o gears.png
```

![Two gears that collide, seen closely, with the shared space in red](pictures/gears.png)

Parts overlapping by more than 0.05 mm are named in the heading and highlighted in red. Parts
that only touch are fine. Overlap detection uses ray casting, so it can miss an overlap
smaller than a hundredth of the bounding box where both parts overlap. The reported volume is an
estimate.

A folder with `parts.json` (see [printing.md](printing.md)) is shown
assembled. Bodies of one part use dotted names such as `sign.letters`, and parts, bodies,
or painted faces with filament colors are drawn in those colors. [Things that are not printed](things.md) are not in it: look at `pictures/assembled.png`, where
the heading says which they are.
With `--plate 1`, you see that plate's parts on the bed, plus warnings if any hang
off the bed, float above it, or extend below it. Multi-body parts are treated as a whole here:

```sh
build/view out/bassinet --plate 2 --overhangs -o plate.png
```

## Mistakes

`view` never silently renders a broken mesh. It writes no image and
exits with 1 if a file is truncated, empty, open, or inverted, even if only one
of its bodies is affected. To inspect the defect, add `--flawed`: open edges
and inner faces render in red, with a red banner naming the fault.

Exit code 2 means invalid command-line arguments. Exit code 0 only means an
image was written; still check `problem:` lines on stdout or red banners in the image.

Overhangs are evaluated in the rendered orientation, so inspect `--plate`, not
the assembled view. `view` does not check a single part for self-intersections
or thin walls; use `check` for self-intersections.

## From Blood

```blood
let part = view.Part.new("tray", view.Mesh.from_solid(solid)?)?
let cut = view.Cut.x(10.0)
let drawing = view.Sheet.new("tray", [part]).with_views([.Corner, .Front, .Opened(cut), .Cut(cut)]).draw()?
std.sys.Fs.write_atomic("tray.png", drawing.picture.to_png())?
```

`view/example/` is the whole program, and made the first picture on this page.

- `Mesh.from_solid`, `Mesh.from_stl` and `Mesh.from_triangles` read a shape.
- `Part.new` refuses an open or inverted mesh, and `Part.flawed` takes any.
  `with_color`, `see_through`, `not_printed`, `with_overhangs` and `with_face` change how it is drawn.
- `Sheet.new` has the usual six views. `with_views`, `with_width`, `with_point`, `zoomed` and
  `on_bed` change it.
- A `Drawing` has the `picture`, the `problems` in words, the `overlaps` with their
  places, and the `panes`. `Pane.pixel_of` tells where a point of the part is in the
  picture, and `Picture.pixel` its color.

The same input gives the same file, byte for byte. A mesh of 100,000 triangles takes
about a quarter of a second.
