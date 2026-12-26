# The FerusCAD language

A part is one text file that ends in `.fcad` (existing `.bcad` files continue to work the same way). It declares its sizes, builds solids with functions, and ends in a `Design`.
Everything is checked before anything runs, and nothing is compiled.

```sh
feruscad check models/starter.fcad width=80mm                       # check, build, and look at what it has to hold
feruscad export models/starter.fcad width=80mm --out out/starter    # the same, then write the files
feruscad calls Solid                                                # what makes a Solid and what works on one
feruscad explain open_path                                          # what a code in an error means, with an example
```

[The command](command.md) has all of them, with sizes from a file, the ends of the ranges and what to do before a print.

The models [starter](../models/starter.fcad), [nameplate](../models/nameplate.fcad), [channel](../models/channel.fcad) and
[bassinet](../models/bassinet.fcad) show most of it. The last one has curved skins and parts with a spot. A loft makes the
[funnel](../models/funnel.fcad), and the [screw](../models/screw.fcad) turns in its nut.

| Model | It shows |
| --- | --- |
| [bracket](../models/bracket.fcad) | an outline with an arc, holes with a countersink, and a bevel along one edge |
| [calibration](../models/calibration.fcad) | a table of texts that says what to cut, and a size that comes from the printer |
| [crank](../models/crank.fcad) | parts that turn and slide on each other, and the gaps between them |
| [duct](../models/duct.fcad) | a sweep from a round outline to a flat one, and a fault in words of its own |
| [handle](../models/handle.fcad) | a grip through ovals with a round end |
| [knob](../models/knob.fcad) | a grip and letters around a round part, and a check that a nozzle can draw them |
| [label](../models/label.fcad) | a sign that grows with its text, raised and engraved |
| [measure](../models/measure.fcad) | an STL file as an input, and what its faces are |
| [sensorbox](../models/sensorbox.fcad) | a tray with posts, vents and raised letters on its floor |
| [vase](../models/vase.fcad) | a turned part with a hollow, and a picture from a formula all the way around |

An export draws the design too, and writes a self-contained offline 3D `viewer.html`. Look at `pictures/overview.png` in its folder first, also open `viewer.html`
in a browser for interactive 3D inspection, and check `pictures/assembled.png`, which has the finished object from six sides and cut open: a wall that is missing shows
there and in no number. `note:` in the answer says what a picture found, or why a picture or `viewer.html` was not written. None of it stops
an export, see [pictures.md](pictures.md).

## A whole model

```fcad
//! A bracket for a wall, with screw holes along its middle

/// Along the wall
input length: Length = 80mm in 30mm..=200mm
/// How many screws hold it
input screws: Int = 2 in 1..=5

/// The hole that a screw goes through, wider at the top for its head
struct Screw { hole: Length, head: Length }

fn build() -> Result<Design> {
    let screw = Screw(hole: printer.hole(4mm), head: 8.5mm)
    let thick = 5mm
    let gap = length / screws
    ensure(gap > screw.head + 4mm, "the screws are too close together")?

    let bar = rounded_rectangle(width: length, height: 20mm, radius: 4mm)?.extrude(thick)?
    let bracket = for i in 0..screws with bracket = bar {
        let x = (i + 0.5) * gap - length / 2
        bracket.cut(screw_hole(screw, thick)?.moved((x, 0mm, 0mm))?)?
    }

    let bracket = part("bracket", bracket)?
    design(parts: [bracket], requirements: [mass_at_most(bracket, 30g, density: 1.24g/cm3)?])
}

fn screw_hole(screw: Screw, thick: Length) -> Result<Solid> {
    let through = cylinder(radius: screw.hole / 2, height: thick + 2mm, at: (0mm, 0mm, -1mm))?
    let sink = cone(bottom: screw.hole / 2, top: screw.head / 2, height: 2.5mm, at: (0mm, 0mm, thick - 2.5mm))?
    // a little more on top, so that the cut goes through the face
    let above = cylinder(radius: screw.head / 2, height: 1mm, at: (0mm, 0mm, thick))?
    through.join(sink)?.join(above)
}
```

## A file

| Item | Example |
| --- | --- |
| What the file makes | `//! A box with a lid` in the first lines |
| A size that the caller may change | `/// Outside, along x` above `input width: Length = 60mm in 20mm..=250mm` |
| Sizes that go together | `require diameter > 2 * wall, "the walls leave no hole"` |
| A value | `let lip = 4mm` |
| A function | `fn post(radius: Length) -> Result<Solid> { cylinder(radius, height: 8mm) }` |
| A type with a condition | `type Wall = Length where value >= 0.8mm` |
| A record | `struct Hole { at: Point2, radius: Length }` |
| A choice of cases | `enum Mouth { Plain, Countersink(radius: Length, angle: Angle) }` |
| A named test | `test "default model" { holds }` |

The order of the items does not matter. `fn build() -> Result<Design>` is where a run starts. Inputs and `printer` can be read
everywhere. Every input has a text, a default and, where its type has an order, a range that holds both ends. They are plain values that
read no other input and no `printer`, also not through a function. For a `Text` the range counts characters. It is one line, and a character that
nobody sees, such as U+200B from a page on the web, is refused with its place. A `Font` or a `File` names a file, seen
from the folder of the model. A path that the caller gives goes from where the command runs. The digest of a design covers what the file holds,
and `report.json` has its SHA-256 beside the other inputs with their units.

### Scalar guards across ranges

[`check --all-sizes`](command.md#all-sizes-at-once) can bound a direct `ensure(condition, "reason")?` in `build`
when the condition is expressed in terms of numeric inputs, scalar bindings, arithmetic and comparisons. For example:

```text
let wall = (outside - hole) / 2
ensure(wall > 0.8mm, "the hole needs a thicker wall")?
```

The bound applies to the scalar condition wherever the build reaches it. A model can express dimensions such as wall thickness,
clearance and the distance between a hole and a boss this way. The geometry is still checked at concrete sizes. Unsupported
expressions and bounds that may include a zero denominator leave the guard open. Boolean operators keep their short-circuit behavior.

## Rules between inputs

Each input has a range of its own, and a rule says which of their values go together:

```text
/// Outside
input diameter: Length = 20mm in 5mm..=90mm
/// Of the tube
input wall: Length = 2mm in 1mm..=10mm

require diameter > 2 * wall, "the walls leave no hole"
```

`require` takes a `Bool`, and behind a comma the reason for whoever breaks it, a text without values inside. It stands at the outermost level, in
any number and order. A rule is known before anything is built: `feruscad list` shows it beside the inputs, and sizes that break it are refused
with `broken_rule` before a file is read or a line of the model runs. All broken rules are told at once, each with the values that it read.

- A rule reads inputs and has plain values, cases without values inside, the signs for arithmetic, comparisons, `&&`, `||` and `!`, and the functions
  `abs`, `min`, `max`, `clamp`, `sqrt`, `squared`, `cubed`, `hypot`, `floor`, `ceil`, `round`, `div`, `pow`, `exp`, `ln`, those for angles, and `len` of
  a `Text`. Units are checked as everywhere
- Anything else is refused with `bad_rule` at its place: a `let`, a function of the model, `printer`, a `Font` or a `File`, geometry, `dbg`, `if`, `match`, a loop
  and a list. What needs one of them is a matter for `ensure` in a function
- For what holds only sometimes, write `!lid || height > 5mm`
- The defaults keep to every rule, or the model is refused with `bad_rule`, whatever sizes the caller gives
- A rule that has no value for some sizes, as after a division by zero, ends the run with the error of that step, such as `not_finite`. Where another rule is broken
  only that one is told, so `require count > 0` stands guard over `require width / count > 3mm`
- An input that only rules read changes nothing that is built, so a warning tells of it

## Tests inside a model

Write examples beside `build` and run them with [`feruscad test`](command.md#run-the-tests-in-a-model).
Each test has a unique quoted name and may have a description in `///` lines above it.

```fcad blocks.fcad
//! Two blocks

/// Across both blocks
input width: Length = 10mm in 5mm..=20mm

fn build() -> Result<Design> {
    ensure(width >= 8mm, "the base needs room for screws")?
    let base = part("base", box(width, depth: 10mm, height: 4mm, center: (0mm, 0mm, 0mm))?)?
    let lid = part("lid", box(width, depth: 10mm, height: 4mm, center: (0mm, 0mm, 0mm))?, place: (0mm, 0mm, 6mm))?
    design(parts: [base, lid])
}

/// Dimensions of the largest version
test "wide blocks" {
    given width = 20mm
    holds
    has part "lid"
    part count is 2
    volume of "base" between 799mm3 and 801mm3
    size x of "lid" at most 20.01mm
    low z of "lid" at least 3.99mm
    high z of design at most 8.01mm
    gap between "base" and "lid" between 1.99mm and 2.01mm
    parts "base" and "lid" are separate
}

test "no room for screws" {
    given width = 5mm
    refuses "refused" because "room for screws"
}
```

- `given name = value` overrides an input for this case. Use a literal such as `20mm`, `false`, `.Wide` or `"some text"`.
  Override values follow the input type and range. Each input can be given once. File paths are relative to the model.
- Every case says `holds` or `refuses` once. `holds` requires a successful build and all design checks to hold.
  A skipped check, for example a width check waived with `least_width: 0mm`, fails the test even when export is allowed.
  Warnings whose verdict holds are allowed. Geometry assertions can follow `holds`.
- `refuses` expects a broken input rule, definite model refusal, geometry fault or failed design check. An optional quoted code or check ID selects it,
  as in `refuses "bed:lid"`. An optional `because "text"` matches part of its message, with the same case. Both restrictions apply
  when both are given. For a broken input rule, use `refuses "broken_rule" because "no room"`. Here the text must
  match the whole reason declared on the rule. Invalid overrides, missing files and exhausted limits cannot satisfy a refusal.
  If any verification check is unclear or unsupported, the test is unclear even when another check fails.
- `volume`, `size x`, `low x` and `high x` accept the target `of "part-name"` or `of design`. Use `x`, `y` or `z` for
  an axis. Volume uses cubic units such as `mm3`, and coordinates, sizes and gaps use lengths such as `mm`.
  `between A and B`, `at least A` and `at most B` include the limits.
- Measurements use assembled positions before print preparation. The design volume sums the volumes of its modeled parts. Contact
  uses the overlap check's tolerance. Contact counts as a zero gap, and overlap fails a gap or contact assertion. Gap and contact
  are unclear when a compared surface has recorded grid error. Use
  `parts "base" and "lid" touch` to require contact and `are separate` to require a positive gap. Face, triangle and vertex counts
  are outside the test grammar.

Each clause ends with a line break or a semicolon. Test strings are literals without interpolation. Regular builds check the
declarations and run only their own variant. The formatter also checks files that contain tests before changing them.
## Values and types

- `2.5mm`, `30deg`, `2kg`, `1.24g/cm3`. A unit stands right behind its number. Plain numbers are `Int` (`3`) or `Number` (`0.5`).
  A literal and a size of the caller are the nearest number to what they say, so `3in == 76.2mm`. For `rad`, `psi` and `ksi` the conversion can affect the last digits. Pressure accepts `kPa`, `MPa`, `GPa`, `psi` and `ksi`. One `ksi` is 1,000 `psi`
- Quantities: `Length`, `Area`, `Volume`, `Angle`, `Mass`, `Time`, `Temperature`, `Force`, `Pressure`, `Density`, `Torque`. A product or
  a power of them is a type too, as in `Length^4`. Arithmetic keeps track: `2mm * 3mm` is an `Area`, `6mm / 3mm` a `Number`.
  No power goes past 12, up or down, and no step on the way to a result may either. So with `a: Length^12`, `a * 1mm / 1mm` is refused
  and `a * (1mm / 1mm)` is not. `*` and `/` of up to four quantities with a name never get there, and a power can, as `volume.cubed().squared()`
- An `Angle` is no number. `turn.radians()` makes one, and `sin(turn)` takes the angle itself
- `Int` fits where a `Number` is expected. `/` always gives a `Number`, so `i / 7` is exact. `a.div(b)` and `a % b` stay whole. A list fits where its elements do
- `a % b` is at least 0 and below the size of `b`, so `-10deg % 360deg` is `350deg`. A zero has no sign, and `-0mm` is `0mm`
- A bare `0` fits every quantity, since zero of any unit is the same. As a factor it is a plain number like any
  other: `0 * 5mm` is a `Length`. A name for it fits none: `let x = 0` is an `Int`
- `(x, y)` is a `Point2` and `(x, y, z)` a `Point3`, both of lengths. Points add, subtract and scale, and have `.x`, `.y`, `.z`
- `Bool`, `Text` with `"pin-{i}"` for values inside, `List<T>` as `[a, b]`, `Option<T>` with `Some(x)` and `None`
- Geometry is opaque, and its state is its type: `Path` (open), `Loop` (closed), `Drawing`, `Solid`, `Design`. Only a `Loop` or a
  `Drawing` can be extruded

Types are written at the borders of functions and on inputs. Inside, they follow from the values.

## Types with a condition

Give a scalar type a name and a condition when several places need the same guarantee:

```text
type Wall = Length where value >= 0.8mm
type PositiveLength = Length where value > 0mm

/// Thickness of the shell
input shell: Wall = 1mm in 0.8mm..=4mm

struct Shell { wall: Wall }

fn thicker(wall: Wall, by: Length) -> Wall {
    Wall(wall + by)
}
```

The base can be a quantity, `Number` or `Int`. The condition must give a `Bool`. It reads the proposed scalar as `value` and can use
scalar literals, arithmetic, comparisons, `!`, `&&` and `||`. Each declaration creates a distinct type. The powers and products in
a type expression take base quantities.

- `Wall(size)` makes a `Wall` by checking the condition once. If the condition is false, the run ends with `refinement_failed`.
  The diagnostic names the type, value and condition, and points to the call and the declaration of the condition
- Functions can take and return `Wall`. It can also be a record field, a case payload or the element type of a list. A plain `Length`
  in any of those places needs `Wall(size)` first. Moving a checked value through those places takes no extra check
- A `Wall` fits where a `Length` does. Scalar arithmetic and numeric functions give base values, so check the result with `Wall(...)`
  if it needs to be a wall again
- An input with a type such as `Wall` still declares its range in the base units. The default and each supplied value must also keep
  to the condition. Give the command a scalar as usual, such as `shell=1.5mm`. Keep the declared range ends within the condition
  if you want `check --ends` to build those sizes
- The constructor and each supplied input check take a step from the run's budget. The usual errors for non-finite numbers and
  arithmetic limits apply inside a condition too

## Calls

`f(x, more)` and `x.f(more)` are the same call. Arguments have names, as in `box(width: 20mm, depth: 10mm, height: 5mm, center: (0mm, 0mm, 0mm))`. A name can be left out for

- the value before the dot, or the first argument of a function of your own
- a variable that is named like the parameter: `circle(radius)`. It goes there wherever it stands, so a value beside it needs its name where it could
  be meant for the same parameter: with `let count = 2`, `div(7, count)` is refused, and `div(count: 7, by: count)` or `7.div(count)` is right
- a value that only one parameter of the call could take: `drawing.extrude(5mm)`. An `Option<Length>` takes a length too, a `Number` a whole number,
  a `Drawing` a `Loop`, and a bare `0` can be any quantity. A list that a `for` makes inside the call may be asked for its name without need
- the values of a few calls whose words say the order, as in `cut(plate, hole)`, `distance_to(a, b)` or `rgb(255, 80, 0)`, and those of the language
  itself, such as `clamp(x, 1mm, 9mm)`

So two lengths cannot be swapped without a word: in another order, the values give the same call, or an error that says which names to write. The
sizes and places of shapes always need theirs, as in `circle(radius: 4mm)`: a bare `4mm` could be meant as the diameter. `feruscad calls circle`
shows the names, and says which of them are always written and where values without names go in their order. Some calls share a name, such as
`cylinder(radius: 4mm, height: 9mm, at: (0mm, 0mm, 0mm))` for a solid and `faces().cylinder()` for its faces. The one is meant that takes all of the
values. If two of them do, it is the one whose first value has just the type of its parameter, and without such a one the call is refused with both.
Arguments of type `Option<T>` may be left out, and take a plain `T`. Records and cases are made the same way:
`Hole(at: (0mm, 0mm), radius: 2mm)`, `.Countersink(radius: 3mm, angle: 90deg)`.

## Drawings and solids

- `rectangle`, `circle`, `rounded_rectangle`, `regular(sides: 6, across: 7mm)?`, `polygon(points)?` and `path(from)?.line(to)?..close()?` give a `Loop`. All but the last two lie around
  the origin, or around a point as in `circle(radius: 2mm, at: (9mm, 0mm))?`. Loops and drawings join and cut each other,
  and `join_all(drawings)?` and `drawing.cut_all(others)?` take a list of either in one step
- `drawing.with_holes(holes)?` makes many holes at once, as in `plate.with_holes(for x in [-9mm, 9mm] { circle(radius: 2mm, at: (x, 0mm))? })?`.
  The drawing and each hole may be a loop or a drawing, such as `slot.rounded(1mm)?`, and holes that are there already stay. Each new one lies inside
  the material. One that reaches over an edge, touches another hole or lies beside the drawing is refused with its place, where a cut would take
  it without a word. A ring is no hole either, as its middle would hang on nothing: `drawing.cut(ring)?` makes an area of its own there
- `drawing.extrude(5mm)?` goes up from the ground. `on: plane` puts the drawing elsewhere: `GROUND` faces up, `FRONT` faces -Y with the y of the drawing
  upward, and `SIDE` faces X. `FRONT.moved((0mm, 10mm, 0mm))?` is farther back, and `plane(at, facing)?` is any other. The y of a
  drawing goes up on every plane that is not level, and `.with_x(X)?` turns it there
- `half.revolve(around: Z, on: FRONT)?` makes a turned part from half of its section, with the distance from the axis as x and the height as y
- `cylinder` and `cone` stand upright at a point. `cylinder_along(from: a, to: b, radius: 2mm)?` lies or leans, as for a hole from the side
- `at + Z * 5mm` is the point 5 mm above another, and `axis.at(5mm)` one along an axis. `way.angle_to(other)` is the angle between two directions,
  and `way.x()`, `way.y()` and `way.z()` are its shares, from -1 to 1
- `solid.moved((0mm, 0mm, 5mm))?` shifts, `solid.moved(turn(30deg, around: Z))?` turns, and `mirror(through: plane)` mirrors

## Steps that can fail

A call that can fail gives a `Result`. `?` takes the value out, or ends the function with the `Fault`. Leaving a `Result` unused is an error,
also when it has a name that nothing reads or lies in a list or record. The same holds for a parameter
that takes a `Result` and never looks at it, and for a field that no place of the model reads while it reads others beside it. That goes by
the type: where the field is read from one value, nothing is said about another value of the same type whose field nobody reads. A name such
as `_other` says that a failure does not matter. `_` alone means "not here", and a name with `_` in front means "I know, and I do not want it".

To count is not to look. `len`, `is_empty`, `is_some` and `is_none` are refused for a list or an `Option` whose values can hold a failure, a fit
or a requirement. Write `?` behind the steps first, as in `for one in all { one? }`, and count what that gives. In a `match`, a `_` that could take a failure is refused unless an arm before it names that
failure: `Err(_) => ..` says that it is meant. What an arm leaves out, as in `Some => ..` or `.Slot(size, ..)`, counts as
a `_` at the name of its case.

The checker promises that every name, field and parameter that can hold a failure is read in some line, by more than a count. It does not see
whether that line runs: the `?` may stand in a branch that is not taken or in a loop without rounds, and `all[1]?` says nothing of a failed
`all[0]`. So a run ends with a warning, `unanswered_failure`, for each place whose step failed and had no answer. The files are written all the same.
An answer is a `?` that ends the run or whose function has a caller that answers, a `match` that comes to its `Err`, or a name such as `_other`.
`dbg` is none, and neither is `_` alone, which only leaves the value out of this line. So no failure passes without a word.

A failed check is more than that. `ensure`, and any other step whose `Result` holds no value, has nothing else to tell than that the model is
wrong. If no line that ran answered it, the run ends with the error `unanswered_check` and no design comes out. A name such as `_fits` says that
it does not matter, and `_` alone does not. A function that would give a value stays a warning, as a model may try several ways and need one.

A function that ends with a failure gives nothing else to its caller. So all fits, requirements and failures that it made on the way are
forgotten, and the caller answers the one that comes out: `match lid(1mm) { Ok(own) => own, Err(_) => lid(2mm)? }`.

The same rules hold for a fit and a requirement, and for a list or a record with one in it: only a design that has it is checked for it. What the
checker cannot see, such as one element of a list that is left out, ends the run with `lost_requirement`. So the design that `build` returns
has every fit and requirement that the model made about its parts, each with all that it asks for: a loose limit does not stand for a strict one.
A design that the model tried and replaced does not count, so what it asked for goes into the new one or is given up. A name such as `_limit`
gives up all fits and requirements in its value, however deep they lie, as a `let`, a parameter, a field or in a pattern. `_` alone gives up none
of them, and neither does what a pattern leaves out: it says that this line does not need the value, and the design still has to get it from
another one. A fit or a requirement about a part whose name is not in the design may stay behind, as a part that is not
made needs no limit. One about an earlier shape of a part, as in a search over sizes, may stay behind too if the design has one of the same sort
for the last shape: from the same call, such as `volume_at_most`, for the part of the same name, or for a fit for both names,
where `rests_on(a, b)` does not stand in for `rests_on(b, a)`. Without one it is lost. So finish the part first, and ask for its limits then. A search in which only some of the sizes ask for a second sort is refused if the size
that it takes did not ask for it: ask after the search, or give it a name such as `_limit`. The numbers of the two are not compared.
A `match` that takes a whole case with a name such as `_other` does not read what is in it: the field of a case that can hold a requirement still
has to be read somewhere.

A function that returns `Result<T>` may end in a `T` or in a `Result<T>`. `ensure(wall < width / 4, "the walls leave no room")?` refuses sizes
that do not go together once the model runs, for what no [rule between inputs](#rules-between-inputs) can say, and `return Err(fault("why"))`
ends a function early, as the last line of an `if`. A value that may be missing, an `Option`, becomes one that can fail with
`value.ok_or("why it has to be there")?`, or another value with `value.or(other)`. To go on after a fault, `match` it:

```text
match body.cut(room) {
    Ok(rest) => rest
    Err(fault) => match fault.code {
        .NothingLeft => spare
        _ => return Err(fault)
    }
}
```

`feruscad calls FaultCode` lists the codes, `.Refused` is one of the model's own, and `fault.reason` says more. A limit that is used up is no
fault: it ends the run, and no `match` sees it.

## Faces and edges

A step that works on a face or an edge gets it by its name or by what it is, never by a number. So the model still works at other sizes.

```fcad
//! A plate with a post, and a hole through the middle of the post

/// Along the plate
input width: Length = 60mm in 30mm..=200mm

fn build() -> Result<Design> {
    let plate = box(width, depth: 40mm, height: 5mm, center: (0mm, 0mm, 0mm))?.named("plate")?
    let post = cylinder(radius: 6mm, height: 12mm, at: (0mm, 0mm, 0mm))?.named("post")?
    let body = plate.join(post)?

    // by name: the plane that the post ends in
    let top = match body.named_surface("post".end())? {
        .Flat(plane) => plane
        _ => return Err(fault("a post ends in a plane"))
    }
    let hole = circle(radius: 2mm)?.extrude(-20mm, on: top)?.named("hole")?
    let part = body.cut(hole)?

    // by what it is: the only round wall that the material lies around
    let wall = part.find_face(faces().cylinder().with_radius(2mm))?
    ensure(wall.is_same(part.named_face("hole".side(0, of: 1))?), "the hole is gone")?
    // rims that stick out, one after the other
    let rims = part.edges(edges().round().convex())?
    ensure(rims.len() == 3, "a rim is missing")?
    design(parts: [part("post", part)?])
}
```

- `solid.named("post")` names a shape. Do it right after the shape is made: moves, joins and cuts keep the name on its faces. A name alone means
  all of them, `"post".start()` and `"post".end()` where the shape begins and ends, and `"plate".side(0, of: 4)` one wall. A box has four: front,
  right, back and left. A name never moves to another face. If its face is gone, the fault says what is left
- `faces()`, `edges()` and `corners()` start a description, and each call narrows it: `edges().round().with_radius(3mm)`. `not`, `or` and `any_of`
  combine descriptions, `beside` and `between` go by the faces next to it. A description holds no solid
- `find_face` and `find_edge` want exactly one. `find_faces` and `find_edges` give all of them to one step, and want at least one.
  `solid.faces(..)` and `solid.edges(..)` give a list for a loop, which can be empty. `first_face(faces().flat(), .Farthest(Z))` picks by an order
- A face has a `surface`, `area`, `center` and `outward`, an edge a `shape`, `length` and `angle`. `Surface` and `EdgeShape` are enums for a `match`
- A face belongs to the solid that it was found on. After a cut, find it again
- `cylinder`, `cone`, `sphere` and `torus` make a shape, and behind a description they narrow it

`feruscad calls FaceFinder` lists all conditions, `feruscad calls Solid` all questions to a solid, and `feruscad calls Surface` the cases.

## Rounds and chamfers

```fcad
//! A plate with a post, and nothing on it that scratches

/// Along the plate
input width: Length = 60mm in 40mm..=200mm

fn build() -> Result<Design> {
    let plate = box(width, depth: 40mm, height: 6mm, center: (0mm, 0mm, 3mm))?
    let post = cylinder(radius: 6mm, height: 20mm, at: (0mm, 0mm, 0mm))?.named("post")?
    let part = plate.join(post)?

    // the uprights of the plate, the foot of the post, and its rim
    let part = part.fillet(edges().straight().along(Z), radius: 5mm)?
    let part = part.fillet(edges().round().concave().with_radius(6mm), radius: 3mm)?
    let part = part.chamfer(edges().beside(faces().named("post")).beside(faces().flat().facing(Z)).convex(), size: 1mm)?
    design(parts: [part("post", part)?])
}
```

- `part.fillet(edges, radius)?` rounds edges as a ball would that rolls along both faces, and `part.chamfer(edges, size)?` cuts them flat. The
  edges are a description such as `edges().along(Z)`, one that was found, or those of `find_edges`. Outward edges lose material, and inward ones,
  such as the foot of a post, gain some
- An edge that goes on smoothly is one edge, such as the outline of a rounded box. Choose all edges that meet at a corner in one step, so that
  the ball rounds the corner too
- A size that does not fit is refused with the place and a size that works. `part.fillet_room(edges, most: 8mm)?` looks for the largest one
- `fillet_each([round_of(a, radius: 1mm), round_of(b, radius: 2mm)])` gives edges radii of their own, `fillet_varying(edge, stops: [radius_at(0, 1mm),
  radius_at(1, 3mm)])` changes the radius along an edge, and `chamfer_from(edges, faces: top, on: 1mm, across: .Angle(60deg))` cuts unevenly
- `part.without_faces(faces().cylinder().with_radius(5mm))?` takes rounds, holes, pockets and bosses away again, when all of their faces are chosen
- Round late, and drill after that where a rim has to stay sharp. The steps after a round have more faces to choose from

## Walls, plates and offsets

- `solid.shell(open: faces().flat().facing(Z), wall: 2mm)?` hollows a part out. The outside keeps its size, and the faces that you name stay open.
  `solid.hollow(wall: 2mm)?` leaves the space closed. `solid.shell_around(open: .., wall: 2mm)?` puts the wall outside and takes the part away
- `solid.offset(0.2mm)?` grows the whole part, as for the room around it, and shrinks it for a distance below zero.
  `solid.move_faces(faces().flat().facing(Z), distance: 5mm)?` moves some faces and keeps edges sharp, and `solid.thicken(face, thickness: 3mm)?` is
  a plate over them
- A wall that would be uneven is refused with its place. `any_shell`, `any_hollow`, `any_shell_around` and `any_offset` try the exact way and
  then a grid: `.solid` is the part, and `.way` says how far off it is
- Round edges behind the hollow, or take rounds larger than the wall. A smaller round leaves a sharp edge inside

## Sweeps, lofts and hulls

- `drawing.sweep(path)?` moves a drawing along a `Wire`, with its origin on the path. `wire_bent(corners, radius: 12mm)?` bends a path like a
  tube, and `wire_helix(radius: 8mm, pitch: 4mm, height: 20mm, around: Z)?` winds it. The y of the drawing points to `up` at the start, which is `Z`
  if it is not named. `frame`, `twist: 90deg`, `size: .To(0.5)` and `wall: .Inside(1.2mm)` do more on the way
- `sweep_between([drawing_at(0, square), drawing_at(1, round)], path)?` goes from one drawing to others
- `loft([section(square, on: GROUND), section(round, on: high)])?` is the solid through drawings on planes. `course: .Smooth(1mm)` bends its walls,
  and `end: tip` closes it in a point
- `drawing.extrude_shaped(20mm, taper: 5deg)?` leans the walls of a prism, or turns it with `twist`. `extrude_beveled` takes the edges off both ends,
  and `extrude_to(solid, into: 0.2mm)?` goes on until it meets another part
- `part.punch(drawing, on: plane, depth: 18mm, draft: 5deg)?` is a hole whose walls lean. `part.draft(faces, angle: 2deg, neutral: GROUND)?` tilts walls
  that are there, for a mold
- `hull(solids)?` is the smallest solid without dents around others, and `a.grown_by(tool)?` what a tool covers while it moves through `a`
- `pipe([pipe_arm(run, bore: 10mm), pipe_arm(branch, bore: 6mm)], wall: 1.5mm)?` has one open passage through all arms, and `rounded_pipe` rounds
  where they meet
- `part.halved(plane)?` gives both sides in `front` and `back`, and `wall.split_lap(..)?` cuts a wall so that a tongue joins it again

## Threads and springs

- `threaded_rod(diameter: 12mm, pitch: 1.75mm, length: 20mm, clearance: 0.4mm)?` stands on the origin. Cut `thread_cutter(..)` with the same sizes from
  a part for its nut, and both fit. `thread_ridge(radius: 20mm, pitch: 4mm, height: 8mm)?` is the ridge alone, for a cap or a jar
- `compression_spring(wire: 2mm, coil: 16mm, turns: 5, rise: .Length(40mm))?` gives a `Spring`, whose `solid()?` is the part. `free_length()` and
  `solid_length()` tell how far it can go. `extension_spring` has loops, and `torsion_spring` two legs

- `thread_flank_clearance(0.15mm)?` is the `clearance` that leaves this gap between the flanks of a metric thread, and
  `half_angle: 15deg` goes with trapezoidal ones
- `screw(.SocketHeadCap, .M4, 16mm)?`, `nut(.M4)`, `heat_set_insert(.M3)?`, `ball_bearing("608")?` and `nema_motor(.Nema17)` have the sizes of
  their standards. `check_fastener(..)?` asks whether a screw sits right, see [hardware.md](hardware.md)

## Changes of a finished part

- `part.drill(at: (0mm, 0mm, 5mm), way: -Z, radius: 2.1mm, head: .Countersink(4.2mm, 90deg))?` drills all the way through from where the drill
  enters, or as deep as `depth: 6mm`. `.Counterbore(radius: 4mm, depth: 3mm)` is the step for a cap screw
- `part.pocket(face, drawing, depth: 3mm)?` and `part.boss(face, drawing, height: 6mm)?` put the origin of the drawing into the middle of the face
- `part.push_faces(faces().flat().facing(-Z), distance: 2mm)?` moves faces, and rounds, chamfers and countersinks beside them follow.
  `part.move_feature(hole, by: (5mm, 0mm, 0mm))?`, `part.resize_feature(hole, radius: 2.5mm)?` and
  `part.change_edge(round, finish: .Chamfer(2mm))?` change what `find_feature` has found, also in a part from a file
- A feature belongs to the solid that it was found on, so find it again after each step
- `part.halved(plane)?` has a `front` and a `back`, and `part.split_by([tool])?` lists the pieces inside and outside of the tools.
  `part.resized(x: 80mm, in_proportion: true)?` is for a file in a wrong size, as holes stretch too. `drawing.roof(30deg)?` is a hip roof

## Holes, bosses and slots

`solid.features()` tells what a part has by its shape alone: holes, slots, pockets, bosses, posts, rounded edges and chamfers.

```fcad
//! A plate whose holes get a wider mouth, wherever they are

/// Along the plate
input width: Length = 60mm in 40mm..=200mm

fn build() -> Result<Design> {
    let plate = box(width, depth: 40mm, height: 8mm, center: (0mm, 0mm, 0mm))?
    let drill = cylinder(radius: 2.1mm, height: 10mm, at: (0mm, 0mm, -5mm))?
    let drilled = plate.cut_all([drill.moved((-15mm, 0mm, 0mm))?, drill.moved((15mm, 0mm, 0mm))?])?

    let holes = drilled.find_features(features().holes().through().with_radius(2.1mm))?
    let part = for hole in holes with part = drilled {
        match hole.kind() {
            .Hole(radius, mouth: .Open, ..) => {
                // from inside of the hole to a little outside of the face
                let mouth = hole.at()
                part.cut(cone(bottom: radius, top: radius + 2.5mm, height: 2.5mm, at: (mouth.x, mouth.y, mouth.z - 2mm))?)?
            }
            _ => return Err(fault("a hole has a mouth already"))
        }
    }
    design(parts: [part("plate", part)?])
}
```

- `find_feature`, `find_features` and `solid.features(..)` work like those of faces. `with_radius` takes a radius and not the diameter of a drill
- `hole.at()` is the middle of its mouth, `boss.at()` that of its foot. `axis()` is the way that a drill goes, or up the boss
- A function can take any type that `feruscad calls` shows, also one that only a case holds: `fn text_of(end: HoleEnd) -> Text`
- `feature.kind()` is an enum with all sizes, `feature.faces()` its walls and floor for a step that works on faces, and `feature.bore()` the whole
  hole or shaft with all its widths. `solid.flats_on(boss)` gives the flats of a shaft
- A hole goes through only when a drill could leave on the other side
- To make a hole for a screw, with room for its head, `drill` is the step, as in [changes of a finished part](#changes-of-a-finished-part)

## Drawings on faces

- `solid.skin_at(at: point, up: Z)?` is a place on a flat face, a cylinder, a cone, a ball, a ring or the side of a vase, from outside or in a hole.
  `solid.raised(drawing, on: skin, height: 0.6mm)?`, `engraved(.., depth: 0.6mm)` and `pierced(drawing, on: skin)` follow the face from there
- `solid.raised_along(drawing, from: plane, height)?` and `engraved_along` let a drawing fall onto a part of any shape, onto the
  first surface below the plane. The part is the `solid` of what they give, beside `longest_stretch` and `least_depth`
- `solid.inlaid(drawing, on: skin, depth: 2mm, fit: .Lip(width: 1mm, below: 0.8mm))?` lays a drawing into a face as a piece of a second material.
  It gives the `body` and the `inlay`, which go into one part as two bodies. `.Gap(0.15mm)` leaves room for a piece that goes in later, and without
  a `fit` only the bond of the materials holds it. `inlaid_along` lets the drawing fall
- `solid.gripped(on: skin, length: 16mm)?` cuts grooves for a hand around a knob, `.Diamond(30deg)`, `.Straight` or `.Diagonal(angle)`.
  `raised_texture(map, on: skin, span: .Around(12), height)?` and `engraved_texture` lay a picture of heights on a face. The map is a
  `height_map(rows)` of numbers from 0 to 1, or a picture. The part is the `solid` of what they give
- `path.on_skin(skin)?` and `outline.on_skin(skin)?` lay a line on a face as a `Wire`, for a `sweep` or a surface that starts there. A slanted
  line on a cylinder becomes a screw line, and may go around several times
- `skin.bend()` is the `bend` of a text that stays level around a cone, as in `font.draw(name, size: 6mm, bend: skin.bend())?`. Other faces have none
- `solid.unrolled_at(at, up)?` gives the edge of a face as a flat `outline()`, and its `skin()` lays a changed one back
- `solid.balance(1.24g/cm3)?` has the `mass()`, the `center()` and `inertia_around(axis)`, and `balance_of([a, b])?` takes two materials as one
- `STANDARD_NOZZLE.check_drawing(drawing)?` refuses strokes and gaps that a printer leaves out. `check_relief(0.6mm, .Upright)?`, `check_grip(grip)?`
  and `check_texture(texture, .Up)?` judge heights, grips and textures. `nozzle(line: 0.25mm, layer: 0.1mm)?` is another one

## Free surfaces, frames and longer parts

A bottle or a cover that bulges is a smooth surface first, and then a solid of it:

```fcad
//! A bottle that is round at the neck and a rounded rectangle at the foot

/// From the foot to the neck
input height: Length = 60mm in 40mm..=120mm

fn build() -> Result<Design> {
    let top = plane(at: (0mm, 0mm, height), facing: Z)?
    let foot = rounded_rectangle(width: 44mm, height: 32mm, radius: 10mm)?.on(GROUND)
    let neck = circle(radius: 9mm)?.on(top)
    let side = loft([foot, neck], start: .Along(Z), end: .Along(Z))?
    design(parts: [part("bottle", side.filled()?)?])
}
```

- `loft(outlines)?` goes through a list of `Wire`, closed or open. `start` and `end` say how it begins and ends: `.Along(Z)`, `.Leaning(10deg)`, or a tip
  as `.Point(tip)` or `.Round(tip)`. It is refused where it swells past its outlines by more than `bulge`, so a size in the model stays the size of the part
- `circle(radius: 6mm)?.swept_surface(path, size: .EasedTo(2))?` is the skin of an outline along a smooth path, with the `up`, `frame` and `twist` of `sweep`.
  `[drawing_at(0, foot), drawing_at(1, neck)].swept_surface(path)?` changes the outline on its way
- `surface_through(rows)?` goes through a grid of points, as in `for j in 0..4 { for i in 0..6 { (10mm * i, 10mm * j, height(i, j)) } }`.
  `surface_near(rows, within: 0.2mm)?` is for measured points, and `patch(ring, points: [top])?` closes a loop like a skin
- `side.filled()?` is the solid inside, `side.with_thickness(1.6mm, .Back)?` a wall and `side.down_to(GROUND)?` a block. A bend that is too tight for the wall is refused
- `surface.skin_at(along: 0.5, up: 0.5, height: 0mm)?` is a place on such a surface, and `surface.whole_skin(height: 0mm)?` one for all of it, with its `size()`.
  `wall.raised_free_texture(map, on: place, span, height)?` and `engraved_free_texture` lay a picture of heights there. `height` of the place is where
  the face lies in front of the surface: -1.6mm is the back of `.with_thickness(1.6mm, .Back)`. `skew()` of what they give tells how slanted the cells are
- A `Wire` comes from a drawing with `outline.on(plane)`, or from `wire(points)?`, `wire_bent(corners, radius: 12mm)?`, `wire_arc(from, through, to)?`, `wire_circle(radius, around: Z)?` and `wire_through(points)?`
- `frame(bars, trim: above)?` joins a list of `bar(from, to, radius: 2mm)` into one solid, with a ball at each point where they end. Bars have to end at
  the very same point to meet
- `solid.stretched(plane, by: 10mm)?` makes a part longer, and its holes and rounds keep their size. `solid.stretched_at(face, by: -4mm)?` moves one end

## Files of other programs

`input logo: File = "logo.svg"` names a file, which lies beside the model. A call says which format it has:

| File | Call | Then |
| --- | --- | --- |
| SVG, DXF | `file.read_svg()?`, `file.read_dxf(layer: "cut")?` | `.drawing()?`, or `.outlines()` one by one |
| STL, OBJ | `file.read_stl(unit: .Millimeter)?`, `file.read_obj(unit)?` | `.solid()?` for a file with one body, or `.parts()` one by one |
| 3MF, GLB | `file.read_3mf()?`, `file.read_glb()?` | the same |
| STEP | `file.read_step()?` | `.body("motor")?.solid()?`, or `.solids()?` for each body at each of its places |
| PNG as heights | `file.read_heights()?` | a map for a texture |

Do not open the STEP file of a motor or a bearing, since it has thousands of lines of numbers. `feruscad listing motor.step` gives its bodies with
their sizes, holes and shafts, and `feruscad listing motor.step plug` more about one. Model with those numbers in the places of the file, and leave
room: a printed pocket needs about 0.3 mm on every side.

STL and OBJ have no unit, so the model names it. A drawing says in `scale_source()` whether it has one, and in `skipped()` what was left
out, such as texts. A mesh that is open or passes through itself is refused, and nothing is repaired in silence.

- A part of a mesh file has a `name()`, and tells its `color()` and its `material()` where the file gives them.
  `triangle_count()` says how dense it is
- `file.parts()[0].repaired()?` makes a sound solid of a broken mesh. `.solid` is the part, and `.report` says what was changed: `.told` in words,
  `.holes` and `.dropped` one by one. It closes holes up to 10 mm wide. `close_holes: 30mm` allows wider ones, and `cut_at: plane` cuts the
  ragged bottom of a scan flat and keeps what lies in front of the plane
- `part.voxel_repaired(cell: 0.5mm)?` builds what that refuses anew from cells. It closes every hole without a word, so ask `part.faults()` first
- `solid.with_fewer_triangles(within: 0.05mm)?` makes a dense scan lighter. No point of its surface moves farther than that

Holes, faces and edges of a solid from a file are found like those of a part that the model makes, and `stretched` works on it too.

## Blends and lattices

Some shapes have no exact step. These work on a grid of cells:

- `solid.blend(other, radius: 2mm)?` joins two solids with a round seam. `beside: faces` keeps flat faces free
- `solid.infilled(lattice(.Gyroid, period: 8mm, wall: 1mm)?, wall: 1.2mm, cell: 0.4mm)?` puts a lattice into a closed wall, `latticed` leaves the
  wall away, and `struts` makes bars. A `wall` can change with the place: `graded_along(axis, from: 0mm, to: 20mm, first: 2mm, last: 1mm)`
- `voxel_shell` and `voxel_offset` always work on a grid, and `voxel_join`, `voxel_cut` and `voxel_common` are for solids that the exact steps refuse
- `implicit_sphere`, `implicit_box`, `capsule`, `sweep` and others are shapes given by distances. They join with `smooth_join(other, width: 2mm)?`
  and become a solid with `to_solid(cell: 0.4mm)?`. `feruscad calls Implicit` lists them
- A wall, bar or gap needs two cells, and a thinner one is refused. Half the cell takes 8 times the memory. The grid rounds sharp edges, so cut
  holes for screws afterwards. A check that is closer than the error of the grid gets no answer

## Gears

- `gear(teeth: 20, module: 2mm, backlash: 0.2mm, thickness: 6mm, bore: 5mm)?` stands on the ground around z. It is as many modules wide as it
  has teeth, up to the middle of the teeth. `gear.mate(teeth: 40)?` is a second one with teeth of the same size, and
  `gear.ring_around(teeth: 60, rim: 4mm)?` a ring around it. `.solid()` gives the solid
- `gear.mesh(other)?` puts the other one in its place and proves that both turn freely: `other.solid().moved(gear.mesh(other)?.place)?`. Its
  `center_distance` is that between the axes, and from a `contact` of 1.2 on the pair runs evenly
- `lean: .Helical(20deg, .Right)` runs more quietly, and `.Herringbone(20deg, .Right)` also pushes nothing sideways. A gear with few teeth is
  refused with the `shift` that saves its feet. `undercut: .Allowed` takes it as it is
- `gear.rack(teeth: 10, rim: 4mm)?`, `bevel_gears(..)?.drive()` and `worm_gears(..)?.drive()` are drives: `.first()` stays around z,
  `.second()` goes to `.place()`, `.follow()` tells how it moves, and `.assembly("lift")?` has both as parts.
  With `throated: true` the wheel of `worm_gears` wraps around its worm
- `planetary_gears(..)?` has a sun, planets and a ring that go together after printing, and `planetary_set(..)?.part("gear")?` prints them in
  one piece. `step_drive(steps: 6, distance: 50mm, pin: 6mm, gap: 0.4mm)?` turns a wheel by one step at a time and holds it in between

## Parts that go together

- `assembly("toy", parts: [tray, wheel])?.mated(mates, held: [tray])?` puts parts in their places, so nobody works out where a lid goes. What is in
  `held` stays. `.parts()?` gives the parts for a design, each in its new place
- A seat is where a part meets another one: `face.seat(of: tray)?` is the plane of a flat face or the axis of a round one. The face is found on the
  solid that the part is made of. Edges, planes, axes and points have seats too
- The seat before the dot stays, and the part of the other one goes to it: `pin.concentric(bore)?`, `top.coincident(under)?`,
  `top.distance(under, gap: 0.3mm)?`, `top.angle(side, angle: 90deg)?`
- `mated.freedom_of(wheel)?` counts the ways that a part can still move, of six. A wheel on its pin has one
- `mated.assembly().check_clearance(least: 0.15mm, touching: [pair(lid, box)])?` refuses parts that overlap or come too close
- `mated.assembly().check_play_clearance(least: 0.15mm, play: [play_of([wheel], sources: [Z.bearing_play(radial: 0.1mm)?])?])?` asks the same
  wherever the play of a bearing, the room in a bore or a load lets the parts go, and `keeps_clear_with_play` asks it of a design. See
  [displacement.md](displacement.md)
- A part stands for its name in all of these. Give a rough `place:` where several places would be right

A design also has to name how its parts meet, and `check` measures that in the finished object:

- `cup.clearance(lid, gap: .Sliding, pulled: Z * 2mm)?` asks for the gap where the two are closest. A lid that lies on its box has none, so
  `pulled` moves it first, far enough to clear its seat and short enough to stay in the gap
- The closest place cannot tell whether the lid sits in the middle. `around: Z` also measures the way that it has to each of the four sides, and
  `along: X` both ways along a direction. Every side has to keep the gap, and one without a wall to meet fails. On a slanted wall that way is longer
  than the gap, and it may be told longer by what it takes the two to get 0.02 mm deep into each other
- `lid.rests_on(cup)?` asks that the lid lies on the box, which no gap can tell. It may fall by 0.05 mm until the two meet, or by what `within`
  says. A shelf that hangs on a hook leans on its bracket to the side too: `shelf.rests_on(bracket, down: X)?`
- `block.press(pin)?` is for parts that go together with force. They overlap by what the printer needs, or by what `overlap: 0.05mm` says, and may
  be off by `within`, 0.02 mm unless you say otherwise. In a `round_hole: true`, it is the overlap after the hole has printed too small,
  so the model may have a gap there. The report says how large that is
- `let motor = reference("motor", solid)?` is a part that nobody prints. It goes into `parts:` and into every fit, and `motor.seats(bracket)?` asks
  that it meets what it stands on. See [reference-parts.md](reference-parts.md)
- A part that prints in place, such as a hinge, has several bodies. `hinge.body_at((-20mm, 0mm, 2mm))?` names the one that has this point in it, and
  goes where a part goes: `left.clearance(right, gap: 0.3mm)?`. Its answer ID carries the body points for `--except`, as in
  `clearance:hinge+hinge/-20,0,2+20,0,2`
- A `split` part comes apart into pieces, and `beam.piece(2)?` names the second one, `beam-2` in the files. `beam.pin(1)?` is its first loose pin. Both
  go where a part goes, also in a press fit: `clip.rests_on(beam.piece(2)?)?`. A number that is larger than the count fails in the report
- `tolerance_stack(clearance_stack("lid-gap", cup, lid, .AtLeast(0.1mm), tolerances: [part_tolerance("lid-size", lid, 0.05mm)])?)` is a requirement
  that the gap keeps over all [tolerances](tolerance.md). It holds only when that is proven

Parts that turn, slide and go together one after the other have a page of their own, [motion.md](motion.md). It has
`motion(0deg, 90deg)?`, `part.slides_free(Z)?` and `assembly_order(base: [box], steps)?`.

## Plates

A part goes where there is room, or with `plate: 2` where there is room on that plate. `print: turn(180deg, around: X)` lays it on another side.
`bed: "plate".end()` lays the flat face with that name on the bed, whichever way it looks, and still does when sizes change. Nothing of the part may
reach below the face, and each piece of a `split` part needs some of it. A name for a face alone is `bed: feature("rest")`. A part takes `print` or `bed`, not both.
Parts keep 5 mm between the boxes around them. Some can lie closer, such as frames whose arms reach beside each other:
`part("left", frame, plate: 2, spot: (-9mm, 20mm))?` puts the origin of the part, after its `print` turn, at that place, counted from the middle of
the bed. Nothing moves or turns it there, and other parts go around the box of it. The report measures the real gap between the shapes, and tells
when a part hangs over the bed. A spot needs a `plate`, and the pieces of a `split` part have none in common.

## How a part prints

- `part("lid", lid, print: turn(180deg, around: X), brim: .Width(5mm))?` turns it on the bed and asks for a brim. `supports:` and limits such as
  `most_overhang:` go there too. A `split` and a `part_of_bodies` take the same
- `relief: .ByPrinter` narrows the first layer by what the printer spreads it, `printer.first_layer_spread()`, and `.By(0.2mm)` by so much. Fits,
  contact and files are those of the narrower part, and a place without room for it is refused. The new faces of a painted body have the
  filament of its inside. Leave it out if the slicer does the same
- Pieces that print in one part need `pieces: 2` and a gap. `body_gap:` is the least one, a class such as `.Loose` or a length. Without it
  a sliding fit counts

When a part would print clearly better another way up, a note in the report names the `print:` for it. The model can ask too:

- `solid.print_directions(printer)?` compares ways to lay a part down. `.best` won, `.all` has every way, `.all[ways.present_at]` is how the part
  lies now, and `.why` says what decided. `.is_worth_a_turn` tells whether `best` is clearly better than that
- Each way has its `support`, `contact`, `height`, `lean` and more, and `lay` is the move for `print:`
- `loads: [Z]` names where the part is pulled, and `goals: [.AlongLayers, .LeastSupport]` what counts first

## Filaments

`filament(slot: 2, name: "blue", color: rgb(20, 40, 200))?` is what is loaded in a slot of the printer. A slot stands for one filament in all of a
design. `part("lid", solid, filament: blue)?` prints in it, and one without a filament in slot 1.
`part_of_bodies("sign", [body("plate", plate)?, body("letters", letters, blue)?], filament: white)?` prints several bodies as one object. A body
without a filament takes the one of its part.

Single faces can have a filament too. `solid.painted().with_color(white)?.with_face_color(faces().facing(Z), red)?` colors a shape, and
`painted_body("tile", shape, [white_filament, red_filament])?` prints it. Each color needs the one filament with the same color, and the color of the
whole shape is that of the inside. The slicer decides how deep the color of a face goes, so make letters a body of their own if that matters.
## Text and long parts

- `font.draw(text, size, align: .Center)?` gives a `Drawing` from an `input font: Font = "file.ttf"`. Let raised letters begin a little inside of
  the part, and engraved ones end a little outside of its face. `font.has("é")?` tells whether it has a letter for a character
- `split("rail", solid, seams: solid.seams(along: X, pieces: 3, joint)?)?` cuts a part that is longer than the bed. A `joint` is `.Pins()`,
  `.Dovetails(slide: Z)` or `.Flat`, and `printer.pieces_for(length, joint)` counts the pieces
- `split("rail", solid, seams, prints: [turn(90deg, around: X)])?` gives the first piece a turn of its own. `prints` goes by the numbers of the
  pieces, each turn counts in place of `print` or `bed`, and the pieces after the last one keep those. More turns than pieces are refused
- `solid.cut_all(tools)?` and `join_all(solids)?` take a list in one step, which is faster for many small ones

## Control

- `if a { x } else { y }` and `match` are values. A `match` has an arm for every case, or `_`. Arms
  on one line need a comma between them
- `for i in 0..7 { hole(i)? }` gives the list of its values. `for x in xs if x > 0mm { x }` leaves some out
- Nothing changes after it is made. A loop hands a value on with `with`: `for at in places with body = plate { body.cut(post(at)?)? }`
  gives the last `body`. A `let body = ..` in the loop that nothing there reads would leave the `body` outside as it is, so it is refused. A later `let` may use a name again
- `_` alone leaves a value out where it stands: it is no name, so nothing can read it, and no function, field or input can be called that. `_made` is a name like any other, which may be read or not, and
  nobody is told if it is not
- Two values go through a loop as one: `with both = start { let (count, at) = both .. }`. `(0, 0mm)` is a point, so a number beside a length
  needs its type: `let start: (Int, Length) = (0, 0mm)`
- A function cannot call itself, also not through another one
- `dbg(x)` prints a value with its line, and gives it back. The line is cut after 400 bytes and the value after 4000, with ` ..` at the end. A step that can fail still needs its `?`:
  `dbg(circle(radius: 4mm)?)`

## Rules in detail

Numbers

- From loose to tight: `||`, `&&`, comparisons, `+ -`, `* / %`, then `-` and `!` in front, then `.name`, calls, `[]` and `?`. So `-7.div(2)` is
  `-(7.div(2))`. `&&` and `||` look at their right side only where the left one does not decide
- The rest of `%` is never negative, and `div` goes with it: `(-7).div(2)` is -4 and `-7 % 2` is 1. `round` goes away from zero from the middle:
  `2.5.round()` is 3 and `(-2.5).round()` is -3
- `abs`, `min`, `max`, `clamp` and `sum` keep an `Int`. `sqrt`, `squared`, `cubed` and `hypot` give a `Number`. An `Int` goes to 2^53 on both sides, and
  one beyond it ends the run with `whole_too_large`. `_` may stand between its digits: `10_000`
- Division or remainder with a zero divisor, the root of a negative number and `tan(90deg)` end the run with `not_finite`. `clamp` ends it with `nothing_between` where `low` is
  above `high`
- Angles are kept in degrees, and `x rad` is `x * 180 / pi` of them
- A bare `0` also fits every quantity as the value of a bracket, a block, an `if` or an element of a list. After any step it is a plain number: `-0`,
  `0 + 0` and `max(0, 0)`
- A `List<Int>` fits a `List<Number>`. A named `Option`, tuple or `Result` of `Int` does not fit one of `Number`, so write its type where it is made
- The first element of a list, and the first branch of an `if` or `match`, says what the others are taken for. An `Int` that is all of it becomes a
  `Number` beside one, and a bare `None`, `[]` or `Err(..)` waits for the others. So `[1, 1.5]` and `[(1.5, 2), (1, 2)]` are right,
  `[(1, 2), (1.5, 2)]` is refused at `1.5`, and `[(1, None), (1, Some(2))]` at `None`
- `==` compares numbers, quantities, `Bool`, `Text`, and enums whose cases hold no values
- `dbg` and texts show a number with six places after its point at most, and calculate with all of them: `0.1 + 0.2` shows as `0.3`, but is not
  equal to it, and `0.0000001` shows as `0`. Print `x * 1000000` to see more
- `dbg` shows a bare `0` as what it stands for, such as `0mm3` where a `Volume` is wanted, and as `0` where nothing gives it a unit. A plain value
  that goes to an `Option` shows without `Some(..)`, as the place wraps it after that

Order and names

- Values outside of functions run once, before `build`, in the order of the file, and one that reads another runs after it. `let (a, b) = ..` stands
  only in a function
- Arguments run in the order of the parameters. The other value of `or` and the reasons of `ok_or` and `ensure` run only where they are needed
- A value and a function may have the same name, as a call always means the function. `printer` is taken
- A function of the model goes before a call of the language with the same name: with a `fn size` of your own, `bounds.size()` means yours
- The default and the range of an input may do arithmetic and call functions, and `dbg` is an error in them
- On the command line, the case of an enum goes with or without its dot, in letters of any size: `mouth=plain`
- `printer.hole(4mm)` is 4 mm and the hole allowance of the profile, which is 0.2 mm where nobody measured it

Ends and patterns

- `return x` stands at the end of a function, or of an `if`, a block or an arm that is itself such an end. An `if` without `else` that ends in
  `return x` may also stand before that end: `if a > 1 { return 2 }`, and what follows is for all others. Inside of a loop or of another `if` in the
  middle of a function only `return Err(..)` does so. In an arm, `return x` needs braces. It is no value: `let a = return Err(..)` is refused
- A place outside of a list, `sizes[9]`, is no fault: it ends the run with `bad_index`. `first()` and `last()` give an `Option`
- A line ends a statement, unless the next one begins with `.` or a sign that needs a left side. `(` and `[` at the start of a line begin a new
  statement
- Lines and arms of a `match` may also end in `;`
- A case that holds one value can leave out its name: `enum Way { By(Length) }`. The value is called `value` then, as in `.By(value: a)`
- A pattern holds whole numbers, texts, `true`, `false`, cases and names, and no quantity, tuple, range or condition
- What nothing reads is an error in the case of an enum as in the field of a record, where it can hold a failure, a fit or a requirement

## Limits

A run has a budget of steps, list elements, text length, triangles, memory and time. Only the time can be changed, with `--seconds`. A model that needs more stops with the code of the limit, such as
`too_many_steps`, `list_too_long` or `text_too_long`. A step that failed, and whose `Fault` the model holds, counts as one element of a list. There are 2,000,000 steps. Each round of a loop and each call takes one, also a call of
a function of the model. So a value that is the same in every round is worked out once, in a `let` above the loop. A second name for a large value,
or a list that holds it 300 times, takes no more memory than the value itself. The memory is looked at between the steps, so a run can stand
above its limit by what its last step makes. A type holds at most 100 values, counted all the way down, at most 32 levels deep. A tuple, a record
and a list count as one more than what they hold, an enum as one more than
its largest case holds. Functions call each other at most 50 deep, and brackets, blocks and calls lie in each other about 80 deep,
where a block counts twice. A `match` is refused when its cases are too many to look through. The clock, the network
and chance cannot be reached. A model reads only the files that its inputs name.

## Errors

Every error has a code, a place in the source, what was found, what was expected and a hint. Codes are words such as `unit_mismatch`, and those
of the geometry such as `crosses_itself` look the same. A check reports all errors of a file at once.

## How it is made

`text → tokens → syntax tree → checked program → design`. The syntax tree has names and no types. The checker turns it into functions of
Rust that are typed by what they return: a `Solid` in the language is a `Code<Solid>`, a length a `Code<Real>`, and a `Real` is always finite. So a value of the wrong kind has no way to be
written down once a program is checked, and the evaluator has no case for one. Calls of the SDK enter through a registry that reads the types of the language
off the Rust functions, so the two cannot disagree.
