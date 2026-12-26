# One page for most parts

A part is one text file that ends in `.fcad`. The command `feruscad` checks it, builds it and writes the files that a slicer opens.
Change the model below: this page is enough for most parts. Look up the rest only when you need it, as the last section shows.

## From nothing to a file

Install the command once, as [start.md](start.md#install) shows: `cargo install --locked --path crates/cli`, in the folder `rust` of this
repository. Then save the model below as `sensorbox.fcad`, in any folder, and type there:

```sh
feruscad check sensorbox.fcad                    # builds it, and tells what is wrong. It writes no part
feruscad check sensorbox.fcad width=90mm vents=5 # the same in other sizes, without a change of the file
feruscad check sensorbox.fcad --ends             # also with each size at both ends of its range
feruscad export sensorbox.fcad                   # the same as `check`, and then writes the files
```

The files are in `out/sensorbox`. Look at `pictures/overview.png` first (it marks overhangs and problems), also open `viewer.html` in a browser for an interactive offline 3D preview
(orbit, build plate view, explode, cross-section), and open `sensorbox.3mf` in OrcaSlicer. For another slicer, take
`plate-1.3mf`, or the parts one by one from `parts/`. A model with a fault writes no files.
For a quick look between two checks, `feruscad look sensorbox.fcad --view iso --cut y=0` draws one picture.
After a change `check` calls the old files stale, so `export` again before you print.

## A whole model

```fcad sensorbox.fcad
//! A box for a circuit board, with a lid and two holes for screws into a wall

/// Outside, along x
input width: Length = 70mm in 60mm..=200mm
/// Outside, along y
input depth: Length = 50mm in 40mm..=120mm
/// Outside, without the lid
input height: Length = 25mm in 15mm..=100mm
/// How many slots let air in
input vents: Int = 4 in 1..=5
/// How tight the lid sits
input fit: Fit = .Sliding

/// Of the sides, the floor and the lid
let wall = 2mm
/// Of the upright edges
let corner = 5mm

fn build() -> Result<Design> {
    // a block with a bevel around its foot, hollow and open at the top
    let block = rounded_rectangle(width, height: depth, radius: corner)?.extrude(height)?
    let block = block.chamfer(edges().beside(faces().facing(-Z)), size: 0.8mm)?
    let shell = block.shell(open: faces().facing(Z), wall)?

    // four posts for the board. They begin inside of the floor, so that all is one body
    let (x, y) = (width / 2 - 8mm, depth / 2 - 8mm)
    let posts = for at in [(-x, -y), (x, -y), (-x, y), (x, y)] {
        let hole = circle(radius: printer.hole(2.5mm) / 2, at)?
        circle(radius: 3.5mm, at)?.with_holes([hole])?.extrude(8mm, on: level(wall / 2)?)?
    }
    let body = shell.join_all(posts)?

    // slots in the floor. They stick out on both sides, so that no skin stays
    let slots = for i in 0..vents {
        let at = ((i - (vents - 1) / 2) * 4mm, 0mm)
        rounded_rectangle(width: 2mm, height: 12mm, radius: 1mm, at)?.extrude(wall + 2mm, on: level(-1mm)?)?
    }
    let body = body.cut_all(slots)?

    // screw holes from above, each with a cone for the head
    let body = for x in [-width / 4, width / 4] with body = body {
        body.drill(at: (x, 0mm, wall), way: -Z, radius: 2mm, head: .Countersink(3.6mm, 90deg))?
    }

    // the lid has a lip that goes into the box, smaller by the gap that the printer needs
    let inset = wall + printer.gap(fit)
    let lip = rounded_rectangle(width: width - 2 * inset, height: depth - 2 * inset, radius: corner - inset)?
    let plate = rounded_rectangle(width, height: depth, radius: corner)?
    let lid = plate.extrude(wall, on: level(height)?)?.join(lip.extrude(4mm, on: level(height - 3mm)?)?)?

    let base = part("box", body)?
    // modeled where it goes, and printed upside down
    let lid = part("lid", lid, print: turn(180deg, around: X))?
    design(parts: [base, lid], fits: [fit_of(base, lid, fit, pulled: Z * 1mm)?])
}

/// The level plane at a height
fn level(z: Length) -> Result<Plane> { plane(at: (0mm, 0mm, z), facing: Z) }
```

## What the lines do

- `//!` says what the file makes, and `///` what a size means. Each `input` has a default and a range, and is a size that you can give
  to the command. `let` above the functions is a size that stays
- `fn build() -> Result<Design>` is where it starts. It ends with a `design`, which lists the `parts` and the `fits` between them
- **`?` stands behind each step that can fail**, which is nearly every step that makes a shape. It takes the shape out, or ends the
  run with the reason. The last line of a function is its result, and needs no `?`
- A shape never changes. `shell.join_all(posts)?` gives a new one, and `let body = ..` gives it a name. The same name may be used again
- `for .. { .. }` gives a list of what it makes, here posts and slots. `for .. with body = body { .. }` hands one shape from round to
  round, and gives the last one
- A drawing is flat. `extrude` makes it a solid, upward from the ground or from the plane after `on:`
- `faces().facing(Z)` are the faces that look up, and `edges().beside(faces().facing(-Z))` the edges around the bottom. They are
  still the right ones when a size changes
- `printer.hole(2.5mm)` is the size to model for a hole that is 2.5 mm wide after printing, and `printer.gap(fit)` the room on each
  side between two parts. Both come from the [profile of your printer](start.md#measure-your-printer), or are guesses until you have one
- Model each part where it goes in the finished object. `print:` turns it to the way it prints
- `fit_of` checks the room between the box and the lid. `pulled` lifts the lid by 1 mm first, since the lid lies on the box and there is no
  room between them at all

Use a [type with a condition](language.md#types-with-a-condition) for a bound that several functions share.
`type Wall = Length where value >= 0.8mm` lets a function take `wall: Wall`. Make one with `Wall(size)`, or declare
`input wall: Wall = 1mm in 0.8mm..=4mm` to check the thickness when the caller gives it.

## Read the answer

```sh
feruscad check sensorbox.fcad
```

```text
printer with defaults, as no printer.json lies beside the model
part box: size (70mm, 50mm, 25mm), from (-35mm, -25mm, 0mm), volume 17875.328mm3, rough solid mass 22.2g
part lid: size (70mm, 50mm, 5mm), from (-35mm, -25mm, 22mm), volume 15910.377mm3, rough solid mass 19.7g
..
holds clearance:box+lid/0,0,1: 0.194528mm (should be from 0.18mm to 0.22mm) wanted 0.2 mm for a sliding fit, ..
..
ok, ..
```

- **Compare the sizes and volumes with your own numbers.** The lid is a plate of 70 x 50 x 2 mm and a lip of 65.6 x 45.6 x 3 mm. That is
  15974 mm3 before the corners are round, so 15910 can be right. A hole that is missing shows here
- `holds` is fine. **`warns` is a question to you:** can this place print without supports? Is this wall thick enough? The files are
  written all the same, and the last line counts them, as in `ok, with 2 warnings`
- `fails` and `not_clear` keep the files from being written. Change the model, and do not look for a way around the check
- An `error` names the line, what it found and what it expected, and most have a hint to copy

No check knows whether a part is strong, or whether a hole is where you wanted it. So look at the picture.

## Traps

| You wrote | What happens | Write |
| --- | --- | --- |
| `depth: 30` | Refused: a size needs its unit | `depth: 30mm` |
| `cylinder(diameter: 8mm, ..)` | Refused: round shapes take half of it | `radius: 4mm` |
| `box(40mm, 30mm, 5mm)` | Refused: sizes need their names | `box(width: 40mm, depth: 30mm, height: 5mm, center: (0mm, 0mm, 0mm))?` |
| `box(..)` without a place | Refused: `box` needs its `center`, and `cylinder` and `cone` need `at`, the middle of their foot | `at: (0mm, 0mm, 0mm)` |
| `rectangle(width, depth)` | Refused: a flat drawing has `width` along x and `height` along y | `rectangle(width, height: depth)?` |
| `let b = ..` in a loop, to change the `b` outside | Refused: the shape outside stays as it was | `for x in places with b = b { .. }` |
| `body.moved(..)?` on a line of its own | Refused: it changes nothing | `let body = body.moved(..)?` |
| Two shapes that are a little apart, or meet in an edge alone | Refused: they are two bodies | Let them reach 1 mm into each other |
| A cutter that ends just below the surface | **No word about it:** a thin skin closes the hole | Let it stick out by 1 mm |
| A cutter beside the part | **No word about it:** nothing is cut | Compare the volume, look at the picture |
| `drawing.extrude(10mm, on: FRONT)?` | It grows to the front, toward -y | Move the plane: `on: FRONT.moved((0mm, 10mm, 0mm))?` |
| `edges().beside(faces().facing(Z))` after holes are cut | It takes the rims of the holes too | Round first, then cut |

## Calls

These are enough for most parts. A name before a colon goes into the call, and what has an `Option` may be left out. `a.f(b)` and `f(a, b)` are
the same, so the first one can stand before the dot. All that give a `Result` need a `?`.

Flat drawings lie around the origin, or around `at`. A `Loop` works wherever a `Drawing` does:

```calls
rectangle(width: Length, height: Length, at: Option<Point2>) -> Result<Loop>
rounded_rectangle(width: Length, height: Length, radius: Length, at: Option<Point2>) -> Result<Loop>
circle(radius: Length, at: Option<Point2>) -> Result<Loop>
regular(sides: Int, across: Length, at: Option<Point2>) -> Result<Loop>
polygon(corners: List<Point2>) -> Result<Loop>
path(from: Point2) -> Result<Path>
line(path: Path, to: Point2) -> Result<Path>
arc(path: Path, through: Point2, to: Point2) -> Result<Path>
close(path: Path) -> Result<Loop>
with_holes(drawing: Drawing, holes: List<Drawing>) -> Result<Drawing>
join(drawing: Drawing, other: Drawing) -> Result<Drawing>
cut(drawing: Drawing, other: Drawing) -> Result<Drawing>
offset(drawing: Drawing, distance: Length) -> Result<Drawing>
moved(drawing: Drawing, by: Point2) -> Result<Drawing>
```

Solids:

```calls
extrude(drawing: Drawing, height: Length, on: Option<Plane>) -> Result<Solid>
revolve(drawing: Drawing, around: Axis, angle: Option<Angle>, on: Option<Plane>) -> Result<Solid>
box(width: Length, depth: Length, height: Length, center: Point3) -> Result<Solid>
cylinder(radius: Length, height: Length, at: Point3) -> Result<Solid>
cylinder_along(radius: Length, from: Point3, to: Point3) -> Result<Solid>
cone(bottom: Length, top: Length, height: Length, at: Point3) -> Result<Solid>
sphere(radius: Length, center: Point3) -> Result<Solid>
join(solid: Solid, other: Solid) -> Result<Solid>
cut(solid: Solid, other: Solid) -> Result<Solid>
join_all(solid: Solid, others: List<Solid>) -> Result<Solid>
cut_all(solid: Solid, tools: List<Solid>) -> Result<Solid>
moved(solid: Solid, by: Move) -> Result<Solid>
turn(angle: Angle, around: Axis) -> Move
mirror(through: Plane) -> Move
plane(at: Point3, facing: Direction) -> Result<Plane>
drill(solid: Solid, at: Point3, way: Direction, radius: Length, depth: Option<Length>, ..
fillet(solid: Solid, edges: EdgeChoice, radius: Length) -> Result<Solid>
chamfer(solid: Solid, edges: EdgeChoice, size: Length) -> Result<Solid>
shell(solid: Solid, open: FaceChoice, wall: Length) -> Result<Solid>
bounds(solid: Solid) -> Bounds3
volume(solid: Solid) -> Volume
```

Parts, fits and what has to hold. A gap is `.Press`, `.Snug`, `.Sliding`, `.Loose`, or a length such as `0.3mm`, and a `Part` works wherever a
`FitSide` does:

```calls
hole(printer: Printer, diameter: Length) -> Length
gap(printer: Printer, fit: Fit) -> Length
part(name: Text, solid: Solid, print: Option<Move>, ..
clearance(first: FitSide, second: FitSide, gap: Gap, pulled: Option<Point3>, ..
rests_on(upper: FitSide, lower: FitSide, down: Option<Direction>, within: Option<Length>) -> Result<PartFit>
mass_at_most(part: Part, limit: Mass, density: Density) -> Result<Requirement>
design(parts: List<Part>, fits: Option<List<PartFit>>, requirements: Option<List<Requirement>>) -> Result<Design>
```

- Directions are `X`, `Y`, `Z` and `-X`, `-Y`, `-Z`. The planes `GROUND`, `FRONT` and `SIDE` go through the origin and look up, to -y and to x
- `sin`, `cos`, `min`, `max` and `abs` are there. `polar(radius: 20mm, angle: 60deg)` is a point on a circle
- `edges()` narrows down with `.along(Z)`, `.round()`, `.convex()`, `.concave()`, `.with_radius(3mm)` and `.beside(faces)`, and `faces()` with
  `.facing(Z)`, `.flat()`, `.cylinder()` and `.named("post")`
- `require width > 2 * wall, "the walls leave no room"` beside the inputs refuses sizes that do not go together before anything is built.
  `ensure(gap > 1mm, "the holes are too close")?` does so in a function, for what the model has to work out first, and `dbg(value)` prints a
  value and gives it back

## Look up the rest

```sh
feruscad guide round edges      # what these pages say about a task, or about a call or an error
feruscad calls Drawing          # what makes a drawing and what works on one
feruscad calls thread           # every call with this word in its name, and then those that tell of it
feruscad explain no_edge_room   # what the code of an error means
feruscad fmt sensorbox.fcad     # puts the file into the usual form
```

[language.md](language.md) has the whole language with an example of nearly everything, and `models/` complete models.
