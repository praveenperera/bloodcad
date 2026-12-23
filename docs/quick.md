# One page for most parts

A model is a program in Blood, a language that is **not Rust**. Change the one below. This page is enough to
build, test, measure and print it. **Look up only the two or three calls that your main body needs, then
build it**, and ask again when something fails. This prints one answer, in your own folder with
`./bloodcad.sh guide`:

```sh
scripts/guide.sh snap fit           # a task
scripts/guide.sh cad.threaded_rod   # calls or types
scripts/guide.sh 'FAIL overlap'     # an error
```

## From nothing to a file

In your own folder, [once set up](start.md#start), with your program in `mypart/main.blood`:

```
./bloodcad.sh new mypart             # a starter to replace
./bloodcad.sh check mypart width=90  # sizes, volume, thinnest wall, faults
./bloodcad.sh ready mypart           # also tests, OrcaSlicer, files in mypart/print/
```

In a clone, [once set up](start.md#set-up):

```sh
. scripts/env.sh        # in every new shell
mkdir -p build models/mypart
sed 's/sensorbox/mypart/g' models/sensorbox/package.blood > models/mypart/package.blood
# write models/mypart/main.blood, like the one below
blood build mypart.main --dev -o build/mypart
build/mypart check      # add width=90 for another size
build/mypart export width=90 --out out/mypart
```

`export` writes `mypart.3mf` for OrcaSlicer, `parts/*.stl` as they print, `assembled/*.stl` as you
modeled them, and `pictures/overview.png` to look at. A `FAIL` writes no file. An overhang `WARN` is a
question: ledges to 1 mm, bridges to 20 mm and level holes to 8 mm print fine. Run one `blood` command at a time.

## A whole model

Lengths are in mm, angles in degrees, +z is up.

```blood
namespace sensorbox

struct Sizes { width: f64, depth: f64, height: f64, wall: f64, corner: f64, screw: f64, vents: u64, label: str, font: kit.File }

impl kit.Model for Sizes {
    fn id() -> str { "sensorbox" }
    fn about() -> str { "an open box for a circuit board, screwed to a wall" }
    fn folder() -> str { "models/sensorbox" }

    fn sizes(mut d: kit.Dimensions) -> Sizes {
        Sizes {
            width: d.length("width", .{ default: 70.0, min: 60.0, max: 200.0, about: "outside, along x" }),
            depth: d.length("depth", .{ default: 50.0, min: 40.0, max: 200.0, about: "outside, along y" }),
            height: d.length("height", .{ default: 20.0, min: 15.0, max: 100.0, about: "outside" }),
            wall: d.length("wall", .{ default: 2.0, min: 2.0, max: 4.0, about: "sides and floor" }),
            corner: d.length("corner", .{ default: 5.0, min: 2.5, max: 10.0, about: "upright edges" }),
            screw: d.length("screw", .{ default: 2.5, min: 2.0, max: 4.0, about: "holes in the posts" }),
            vents: d.count("vents", .{ default: 4, min: 1, max: 5, about: "slots in the floor" }),
            label: d.text("label", .{ default: "BOX", max_len: 3, about: "on the floor" }),
            font: d.file("../../fonts/inter/Inter-Bold-subset.ttf"),
        }
    }
}

layer Build: kit.Builder {
    fn build(chosen: kit.Chosen, printer: kit.Printer) -> kit.Design
    fails { kit.Error, cad.ShapeError, cad.DrawingError, cad.FeatureError, cad.FontError, cad.TextError } {
        let s = chosen.read<Sizes>()?
        let front = -s.depth / 2.0
        // the outline rounds the upright edges, so each rim is smooth and one point on it picks all of it
        let block = cad.Loop.rounded_rectangle(s.width, s.depth, s.corner)?.drawing()?.extrude(s.height)?
        let block = cad.chamfer(block, block.edges_at([cad.v3(0.0, front, 0.0)])?, .Even(0.8))?
        let body = cad.shell(block, block.faces_at([cad.v3(0.0, 0.0, s.height)])?, s.wall)?
        body = cad.fillet(body, body.edges_at([cad.v3(0.0, front, s.height)])?, 0.8)?

        // four posts as one drawing. They start inside of the floor, so that all is one body
        let (x, y) = (s.width / 2.0 - s.wall - 6.0, s.depth / 2.0 - s.wall - 6.0)
        let corners: Vec<cad.Affine2> = [cad.Affine2.shift(i * x, j * y) for (i, j) in [(-1.0f64, -1.0f64), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]]
        let post = circle(s.screw / 2.0 + 2.0)?.cut(circle(printer.hole(s.screw) / 2.0)?)?
        body = cad.union(body, post.copies(corners)?.extrude(8.0)?.moved(up(s.wall / 2.0))?)?

        // screw holes from above, each with a cone for the head
        for x in [-s.width / 4.0, s.width / 4.0] {
            body = cad.drill(body, .{ at: cad.v3(x, 0.0, s.wall), axis: cad.Z_AXIS.reversed(), radius: 2.0, mouth: .Countersink { radius: 3.0, degrees: 90.0 } })?
        }

        // slots around the middle, cut from 1 mm below the floor to 1 mm above it
        let slot = cad.Loop.rounded_rectangle(2.0, 10.0, 1.0)?.drawing()?
        let row: Vec<cad.Affine2> = [cad.Affine2.shift((i.to_f64() - (s.vents - 1).to_f64() / 2.0) * 4.0, 0.0) for i in 0..s.vents]
        body = cad.cut(body, slot.copies(row)?.extrude(s.wall + 2.0)?.moved(up(-1.0))?)?

        // a notch in the front. On this plane x is x, y is z, and it faces -y, where the cut comes from
        let notch = cad.Loop.rounded_rectangle(8.0, 12.0, 4.0)?.drawing()?.centered(cad.v2(0.0, s.height))?
        body = body.punch(notch.on(cad.Plane.named(.Xz, -front)?), .{ depth: .Some(s.wall + 1.0) })?

        // letters on the floor, 0.8 mm high
        let words = cad.Font.parse(s.font.bytes())?.draw(s.label, .{ size: 10.0 })?.centered(cad.v2(0.0, front / 2.0))?
        body = cad.union(body, words.extrude(1.8)?.moved(up(s.wall - 1.0))?)?

        let design = kit.Design.new(printer)
        let _ = design.part("box", body)?
        design
    }
}

fn circle(radius: f64) -> cad.Drawing fails { cad.ShapeError } { cad.Loop.circle(radius)?.drawing()? }
fn up(z: f64) -> cad.Affine { cad.Affine.shift(cad.v3(0.0, 0.0, z)) }

pub fn main() -> u8 needs { std.sys.Env, std.sys.Stdio, std.sys.Fs } fails { std.sys.IoError } {
    provide { std.tasks.PoolTasks, Build } { kit.run<Sizes>(std.os.args())? }
}

test "the box has its holes" {
    provide { std.sys.Host, std.tasks.PoolTasks, Build } {
        let made = kit.make<Sizes>(["vents=5"], .unmeasured(), kit.files_of<Sizes>()?)?
        assert made.passed()
        let box = made.solid("box")?
        assert box.contains(cad.v3(2.0, 0.0, 1.0)) && !box.contains(cad.v3(17.5, 0.0, 1.0))
    }
}
```

`namespace`, `id` and `folder` have the name of the folder. Leave out `folder`, `font` and `kit.files_of` in a model without a
font: its test calls `kit.make<Sizes>([])?`.

## Compare the files with the request

Each number of the request is a line, so write no program for it:

```sh
blood build check.main --release -o build/check  # once
cat > facts.txt <<'END'
part box
bounds -45 -25 0 to 45 25 20
bodies 1
solid at 0 8 from 0 to 2          # material along z. Also `air`
hole d 4 at +-22.5 0 from 0 to 1  # also `post`, and `rect 90 50 corner 5` for `d 4`
END
build/check facts out/mypart facts.txt  # or mypart/print
```

Other lines are `volume`, `wall`, `face`, `edge round`, `thread`, `teeth`, `gap A B 0.2` and `free`: `scripts/guide.sh 'facts hole'`.
In `build`, `let _ = dbg(body.volume())` prints at each `check`, by hand only with `--dev`. For parts that fit,
`design.clearance(base, lid, .Sliding)?` checks the gap. Run tests once, at the end: `blood test models/mypart`.

## Traps

- Dimension names have dashes, never underscores: `d.length("wall-thickness", ...)`. The default lies within `min` and `max`
- `?` follows every call that can fail, and no other. Helpers say
  `fails { cad.ShapeError, cad.DrawingError, cad.FeatureError }`, and `build` adds `kit.Error`.
- Arguments have no names: `cad.box(10.0, 20.0, 5.0, .Center(p))`. Only fields in `.{ }` have them
- Numbers do not mix: `n.to_f64() * pitch`, `x.floor().to_u64()`. There is no `as` or `let mut`:
  every `let` may change. A `u64` below zero stops the program: convert before `i - 1`
- A number that you name needs its type: `let w: f64 = 20.0`, `let (x, y): (f64, f64) = (8.0, 5.0)`. Without it, `w.sqrt()`
  is refused. So is `for x in [-1.0, 1.0]`: write `[-1.0f64, 1.0]`
- A list that grows, or one made with `for`, needs a name and a type first: `let tools: Vec<cad.Solid> = []`,
  `let points: Vec<cad.V2> = [cad.v2(x, 0.0) for x in xs]`
- A list takes the solid itself, so put in `first.clone()` to use it again. Calls only read it
- Points have no `+`: `a.plus(b)`, `a.minus(b)`, `a.times(2.0)`. An `f64` has `abs`, `min`, `max` and `pow(2.0)`. Pi is `std.f64.PI`
- Let cutters stick out by 1 mm, and solids to join overlap: faces that only touch leave skins or loose bodies. Put
  many holes into one drawing, or use `cut_all`
- Round and bevel edges before the cuts that cross them, or draw them into the outline

## Calls

A parameter without a type is an `f64`, a call without an arrow gives a `Solid`, `..` leaves something
out, and so does every `tolerance`. A small first word is a value: `drawing.cut(other)?`.

```calls
fails cad.ShapeError
cad.box(x, y, z, position: BoxPosition = .Corner(ORIGIN))
cad.cylinder(radius, height, options: RoundOptions = .{})
cad.cone(bottom_radius, top_radius, height, options: RoundOptions = .{})
cad.sphere(radius, options: RingOptions = .{})  // `.{ at: ... }`
cad.union(p: Solid, q: Solid)
cad.cut(p: Solid, q: Solid)
cad.intersect(p: Solid, q: Solid)
solid.moved(m: Affine)
cad.Loop.circle(radius) -> Loop  // all lie around the origin
cad.Loop.rectangle(width, height, ..) -> Loop  // or `.Corner(at)`
cad.Loop.rounded_rectangle(width, height, radius, ..) -> Loop  // a slot if radius = height / 2
cad.Loop.polygon(points: [V2]) -> Loop
cad.Loop.polysides(radius, sides: u64, sagitta = 0.0) -> Loop  // radius to a corner, first on +y
loop.drawing() -> Drawing
cad.Path.start(at: V2) -> Path
path.line_to(to: V2) -> ()
path.arc_through(middle: V2, to: V2) -> ()
path.close() -> Loop
drawing.extrude(height)
cad.Plane.named(name: PlaneName, offset = 0.0) -> Plane
sheet.extrude(distance)
cad.Profile.new(outline: Loop) -> Profile
cad.revolve(profile: Profile, degrees = 360.0)  // around z: x is the radius, y is the height
cad.loft(sections: [Section])  // outlines of equal edge count

fails cad.DrawingError
drawing.cut(other: Drawing) -> Drawing
drawing.join(other: Drawing) -> Drawing
drawing.copies(places: [Affine2]) -> Drawing
drawing.moved(m: Affine2) -> Drawing
drawing.offset(distance, join: CornerJoin = .Round) -> Drawing
drawing.fillet(radius) -> Drawing
solid.punch(s: Sheet, options: PunchOptions = .{})  // no depth: right through

fails cad.FeatureError
cad.cut_all(base: Solid, tools: [Solid])
solid.edges_at(places: [V3]) -> ChosenEdges  // a point on each edge, not at its end
solid.faces_at(places: [V3], ..) -> ChosenFaces
cad.fillet(s: Solid, edges: ChosenEdges, radius)
cad.chamfer(s: Solid, edges: ChosenEdges, size: ChamferSize, ..)
cad.shell(s: Solid, open: ChosenFaces, thickness)
cad.drill(s: Solid, options: DrillOptions)

fails nothing, so without `?`
drawing.on(plane: Plane) -> Sheet
cad.Section.at_height(profile: Profile, z) -> Section
cad.Affine.shift(by: V3) -> Affine  // also `turn_x`, `turn_y`
cad.Affine.turn_z(degrees) -> Affine
affine.then(next: Affine) -> Affine
cad.Affine2.shift(x, y) -> Affine2  // also `turn`
printer.hole(diameter) -> f64
printer.gap(fit: Fit) -> f64  // on each side, for `.Press`, `.Snug`, `.Sliding` or `.Loose`

RoundOptions { at: V3 = ORIGIN, axis: Direction = Z_AXIS, centered: bool = false }
BoxPosition { Corner(V3), Center(V3) }
DrillOptions { at: V3, axis: Direction = Z_AXIS, radius, depth: Option<f64> = .None, mouth: HoleMouth = .Plain }
HoleMouth { Plain, Counterbore { radius, depth }, Countersink { radius, degrees } }
ChamferSize { Even(f64), .. }
PlaneName { Xy, Yz, Zx, Xz, .. }  // `Xz` faces -y, `Yz` +x, `Zx` +y
```

`design.part(id, solid, .{ ... })?` takes `print: cad.Affine.turn_x(180.0)` for a part modeled another way up, `bodies: 2` for
separate pieces, and `supports: .Some(.Everywhere)`. Dimensions can also be `d.angle`, `d.switch`, `d.fit` and `d.choice`.
