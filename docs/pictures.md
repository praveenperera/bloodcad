# Pictures of parts

`view` draws a part as a PNG file, in plain Blood without a graphics card. Look at
the picture before you print. Volume and size do not tell you that a hole is on the
wrong side, that a cavity is sealed or that two parts are in each other's way.

```sh
. scripts/env.sh
blood build view.main --release -o build/view
build/view bracket.stl -o bracket.png
```

![A tray from four views, two of them cut open](pictures/tray.png)

One sheet has six views: top, a corner from above, a corner from below, front, right,
and a cut through the middle. The title of the cut says where it is. Other places are
better in three cases:

- The middle runs along inside a wall, as with a divider in a tray. The cut then goes to
  the nearest place beside it that shows more
- It misses every sealed cavity. The cut then goes through the largest one
- There is only air in it. The cut then goes through the largest body

Flat pieces of a broken mesh may leave nothing to cut, and then this view is
missing. The sheet is 1500 pixels wide, so that the small print stays readable.

## Reading a sheet

- The heading gives the size, the lowest and highest coordinates, the volume and the
  color of each part. It also names the largest sealed cavities, which only a cut shows,
  and counts the rest. A red bar names a problem.
- Straight views have rulers with the coordinates of the part in mm, so you can read
  where a hole is. The black numbers are the ends of the parts. These views share one
  scale, unless the name says "larger scale".
- Every view has its own scale bar and its axes: x red, y green, z blue.
- Paper that shows inside a part is a hole that goes through. A pocket has a floor in
  the color of the part, with soft shade along its walls.
- Yellow with hatching is material that the cut went through. Dark lines are outlines
  and edges sharper than 30 degrees. Lines so close that they would run into each other,
  as on hundreds of narrow facets, are left out. `--zoom` brings them back.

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

With `--cut`, the view from below makes room for one of the opened part. A cut that
goes through no material is refused, also one through the air between two parts.

## Several parts

```sh
build/view gear-a.stl gear-b.stl --sides top,corner --zoom 20,0,8,14 -o gears.png
```

![Two gears that collide, seen closely, with the shared space in red](pictures/gears.png)

Parts that share more than 0.05 mm are named in the heading and marked in red. Parts
that only touch are fine. The search uses rays, so it can miss an overlap that is
smaller than a hundredth of the space where both parts could meet. The volume is an
estimate.

A folder with `parts.json`, as described in [printing.md](printing.md), is shown
assembled. Bodies of one part have names such as `sign.letters`, and a part or body
whose filament has a color is drawn in it, and so is a face with a filament of its own.
With `--plate 1` you see the parts of that plate on their bed, and a warning if they run
off it, float above it or reach below it. The bodies of a part count as a whole here:

```sh
build/view out/bassinet-170 --plate 2 --overhangs -o plate.png
```

## Mistakes

`view` never draws a broken mesh as if it were a good one. It writes no picture and
exits with 1 if a file is cut short, empty, not closed or inside out, also if only one
of its bodies is. To find the place, add `--flawed`. The picture then has open edges
and inner sides in red, and a red bar that names the fault.

Exit code 2 means that the command line is wrong. Exit code 0 only means that a
picture was written. Read the lines that start with `problem:`, or the red bars.

Overhangs are those of the position in which the part is drawn. Use the plate, not
the assembled object. `view` does not search a single part for surfaces that cross
each other or for thin walls. `check` finds the first kind.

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
  `with_color`, `see_through`, `with_overhangs` and `with_face` change how it is drawn.
- `Sheet.new` has the usual six views. `with_views`, `with_width`, `with_point`, `zoomed` and
  `on_bed` change it.
- A `Drawing` has the `picture`, the `problems` in words, the `overlaps` with their
  places, and the `panes`. `Pane.pixel_of` tells where a point of the part is in the
  picture, and `Picture.pixel` its color.

The same input gives the same file, byte for byte. A mesh of 100,000 triangles takes
about a quarter of a second.
