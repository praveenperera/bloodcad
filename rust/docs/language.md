# The BloodCAD language

A part is one text file that ends in `.bcad`. It declares its sizes, builds solids with functions, and ends in a `Design`.
Everything is checked before anything runs, and nothing is compiled.

```sh
bloodcad check models/starter.bcad width=80mm                       # check, build, and look at what it has to hold
bloodcad check models/starter.bcad --ends                           # also with each size at both ends of its range
bloodcad export models/starter.bcad width=80mm --out out/starter    # the same, then write the files
bloodcad export models/starter.bcad --step starter.step               # also a STEP file of the finished object, for a CAD program
bloodcad calls Solid                                                # what makes a Solid and what works on one
bloodcad explain open_path                                          # what a code in an error means, with an example
bloodcad listing motor.step                                         # what is in a STEP file: bodies, sizes, holes, shafts
bloodcad fmt models/starter.bcad                                    # format in place
```

`check` and `export` take `--printer FILE` for the profile of a measured printer. A requirement that does not hold keeps files from being
written: change the model. Where the report says `not_supported`, nothing can tell yet, and `--except ID` goes on without that answer, as in
`--except clearance:lid+box`. An ID that no requirement has is an error. All commands take `--json`. The exit code is 0 if all is well, 1 if the model is
refused, and 2 if an argument is wrong or a file cannot be read or written.

Both name every part with its size, place and volume, and for a split part each piece and pin with its size and plate, the way it prints. In the JSON
`pieces` lists everything that prints.

The files go to `out/` and the name of the model, or to `--out FOLDER`. `check` says when files there are stale, so of another design
such as the model before its last change, and names those that somebody changed by hand. With `--json` it is `state` in `files_there`:
`nothing`, `of_this_design`, `stale`, `incomplete` where files are gone, `changed`, or `unknown` where nobody can tell, with `reason`
and `hint`. The lists `stale`, `missing` and `changed` name the files. A second export keeps each part at its place in the files, as
projects of OrcaSlicer know them by it. `--anew` lays them out as for the first time and removes the files of parts that are gone.
A file that somebody changed is never replaced: the export is refused then, also where `check` had only called the files stale, as
it does not know of files that no export has named. Only a changed picture just stays. Lines that begin with `left` name files of an earlier export that are still there.
After `--anew` such a file no longer fits the new ones, so do not open it together with them.

The models [starter](../models/starter.bcad), [nameplate](../models/nameplate.bcad), [channel](../models/channel.bcad) and
[bassinet](../models/bassinet.bcad) show most of it. The last one has curved skins and parts with a spot. A loft makes the
[funnel](../models/funnel.bcad), and the [screw](../models/screw.bcad) turns in its nut.

An export draws the design too. Look at `pictures/overview.png` in its folder first, and at `pictures/assembled.png`, which has the finished object from
six sides and cut open: a wall that is missing shows there and in no number. `note:` in the answer says what a picture found, or why there is none.
None of it stops an export, see [pictures.md](pictures.md).

## A whole model

```bcad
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
| A value | `let lip = 4mm` |
| A function | `fn post(radius: Length) -> Result<Solid> { cylinder(radius, height: 8mm) }` |
| A record | `struct Hole { at: Point2, radius: Length }` |
| A choice of cases | `enum Mouth { Plain, Countersink(radius: Length, angle: Angle) }` |

The order of the items does not matter. `fn build() -> Result<Design>` is where a run starts. Inputs and `printer` can be read
everywhere. Every input has a text, a default and, where its type has an order, a range that holds both ends. They are plain values that
read no other input and no `printer`, also not through a function. For a `Text` the range counts characters. A `Font` or a `File` names a file, seen
from the folder of the model. A path that the caller gives goes from where the command runs. The digest of a design covers what the file holds.

## Values and types

- `2.5mm`, `30deg`, `2kg`, `1.24g/cm3`. A unit stands right behind its number. Plain numbers are `Int` (`3`) or `Number` (`0.5`)
- Quantities: `Length`, `Area`, `Volume`, `Angle`, `Mass`, `Time`, `Temperature`, `Force`, `Pressure`, `Density`, `Torque`. A product or
  a power of them is a type too, as in `Length^4`. Arithmetic keeps track: `2mm * 3mm` is an `Area`, `6mm / 3mm` a `Number`
- An `Angle` is no number. `turn.radians()` makes one, and `sin(turn)` takes the angle itself
- `Int` fits where a `Number` is expected. `/` always gives a `Number`, so `i / 7` is exact. `a.div(b)` and `a % b` stay whole. A list fits where its elements do
- A bare `0` fits every quantity, since zero of any unit is the same. As a factor it is a plain number like any
  other: `0 * 5mm` is a `Length`. A name for it fits none: `let x = 0` is an `Int`
- `(x, y)` is a `Point2` and `(x, y, z)` a `Point3`, both of lengths. Points add, subtract and scale, and have `.x`, `.y`, `.z`
- `Bool`, `Text` with `"pin-{i}"` for values inside, `List<T>` as `[a, b]`, `Option<T>` with `Some(x)` and `None`
- Geometry is opaque, and its state is its type: `Path` (open), `Loop` (closed), `Drawing`, `Solid`, `Design`. Only a `Loop` or a
  `Drawing` can be extruded

Types are written at the borders of functions and on inputs. Inside, they follow from the values.

## Calls

`f(x, more)` and `x.f(more)` are the same call. Arguments have names, as in `box(width: 20mm, depth: 10mm, height: 5mm, center: (0mm, 0mm, 0mm))`. A name can be left out for

- the value before the dot, or the first argument of a function of your own
- a variable that is named like the parameter: `circle(radius)`
- a value that only one parameter of the call could take: `drawing.extrude(5mm)`. An `Option<Length>` takes a length too, a `Number` a whole number,
  a `Drawing` a `Loop`, and a bare `0` can be any quantity
- the values of a few calls whose words say the order, as in `cut(plate, hole)`, `distance_to(a, b)` or `rgb(255, 80, 0)`

So two lengths cannot be swapped without a word: in another order, the values give the same call, or an error that says which names to write. The
sizes and places of shapes always need theirs, as in `circle(radius: 4mm)`: a bare `4mm` could be meant as the diameter. `bloodcad calls circle`
shows the names. Arguments of type `Option<T>` may be left out, and take a plain `T`. Records and cases are made the same way:
`Hole(at: (0mm, 0mm), radius: 2mm)`, `.Countersink(radius: 3mm, angle: 90deg)`.

## Drawings and solids

- `rectangle`, `circle`, `rounded_rectangle`, `regular(sides: 6, across: 7mm)?`, `polygon(points)?` and `path(from)?.line(to)?..close()?` give a `Loop`. All but the last two lie around
  the origin, or around a point as in `circle(radius: 2mm, at: (9mm, 0mm))?`. Loops and drawings join and cut each other,
  and `outline.with_holes(loops)?` takes many holes at once
- `drawing.extrude(5mm)?` goes up from the ground. `on: plane` puts the drawing elsewhere: `GROUND` faces up, `FRONT` faces -Y with the y of the drawing
  upward, and `SIDE` faces X. `FRONT.moved((0mm, 10mm, 0mm))?` is farther back, and `plane(at, facing)?` is any other. The y of a
  drawing goes up on every plane that is not level, and `.with_x(X)?` turns it there
- `half.revolve(around: Z, on: FRONT)?` makes a turned part from half of its section, with the distance from the axis as x and the height as y
- `cylinder` and `cone` stand upright at a point. `cylinder_along(from: a, to: b, radius: 2mm)?` lies or leans, as for a hole from the side
- `at + Z * 5mm` is the point 5 mm above another, and `axis.at(5mm)` one along an axis. `way.angle_to(other)` is the angle between two directions
- `solid.moved((0mm, 0mm, 5mm))?` shifts, `solid.moved(turn(30deg, around: Z))?` turns, and `mirror(through: plane)` mirrors

## Steps that can fail

A call that can fail gives a `Result`. `?` takes the value out, or ends the function with the `Fault`. Leaving a `Result` unused is an error,
also when it has a name that nothing reads or lies in a list or record. The same holds for a parameter
that takes a `Result` and never looks at it, and for a field that no place of the model reads while it reads others beside it. That goes by
the type: where the field is read from one value, nothing is said about another value of the same type whose field nobody reads. A name that
begins with `_` says that a failure does not matter.

To count is not to look. `len`, `is_empty`, `is_some` and `is_none` are refused for a list or an `Option` whose values can hold a failure, a fit
or a requirement. Write `?` behind the steps first, as in `for one in all { one? }`, and count what that gives. In a `match`, a `_` that could take a failure is refused unless an arm before it names that
failure: `Err(_) => ..` says that it is meant.

What the checker does promise: every name, field and parameter that can hold a failure is read somewhere, by more than a count. What it
does not see is one element of a list. `all[1]?` looks at `all`, and says nothing of a failed `all[0]`. Write `?` behind each step while the list is
made, or go through it with `for one in all { one? }`.

The same rules hold for a fit and a requirement, and for a list or a record with one in it: only a design that has it is checked for it. What the
checker cannot see, such as one element of a list that is left out, ends the run with `lost_requirement`. So the design that `build` returns
has every fit and requirement that the model made about its parts, each with all that it asks for: a loose limit does not stand for a strict one.
A design that the model tried and replaced does not count, so what it asked for goes into the new one or is given up. A name with `_` in front
gives up all fits and requirements in its value, however deep they lie, as a `let`, a parameter, a field or in a pattern. A `_` alone for all other
cases of a `match` gives up nothing. A fit or a requirement about a part that is not in the design, as in a search over sizes, may stay behind.

A function that returns `Result<T>` may end in a `T` or in a `Result<T>`. `ensure(wall < width / 4, "the walls leave no room")?` refuses sizes
that do not go together, and `return Err(fault("why"))` ends a function anywhere. A value that may be missing, an
`Option`, becomes one that can fail with `value.ok_or("why it has to be there")?`, or another value with `value.or(other)`. To go on after a
fault, `match` it:

```text
match body.cut(room) {
    Ok(rest) => rest
    Err(fault) => match fault.code {
        .NothingLeft => spare
        _ => return Err(fault)
    }
}
```

`bloodcad calls FaultCode` lists the codes, `.Refused` is one of the model's own, and `fault.reason` says more. A limit that is used up is no
fault: it ends the run, and no `match` sees it.

## Faces and edges

A step that works on a face or an edge gets it by its name or by what it is, never by a number. So the model still works at other sizes.

```bcad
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

`bloodcad calls FaceFinder` lists all conditions, `bloodcad calls Solid` all questions to a solid, and `bloodcad calls Surface` the cases.

## Rounds and chamfers

```bcad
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
    let part = part.chamfer(edges().beside(faces().named("post")).beside(faces().facing(Z)).convex(), size: 1mm)?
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

- `solid.shell(open: faces().facing(Z), wall: 2mm)?` hollows a part out. The outside keeps its size, and the faces that you name stay open.
  `solid.hollow(wall: 2mm)?` leaves the space closed. `solid.shell_around(open: .., wall: 2mm)?` puts the wall outside and takes the part away
- `solid.offset(0.2mm)?` grows the whole part, as for the room around it, and shrinks it for a distance below zero.
  `solid.move_faces(faces().facing(Z), distance: 5mm)?` moves some faces and keeps edges sharp, and `solid.thicken(face, thickness: 3mm)?` is
  a plate over them
- A wall that would be uneven is refused with its place. `any_shell`, `any_hollow`, `any_shell_around` and `any_offset` try the exact way and
  then a grid: `.solid` is the part, and `.way` says how far off it is
- Round edges behind the hollow, or take rounds larger than the wall. A smaller round leaves a sharp edge inside

## Lofts and leaning walls

- `solid_loft([(foot, GROUND), (neck, top)])?` is the solid through drawings on planes, a list of pairs. `course: .Smooth(0.5mm)` runs smooth
  walls through all of them, which may leave the range of the drawings by that much, and `end_point: (0mm, 0mm, 60mm)` closes it in a tip. All
  drawings need as many areas and holes, as in the [funnel](../models/funnel.bcad). For a bottle, whose walls start in a direction, take the `loft` of outlines below
- `drawing.extrude_shaped(20mm, taper: 5deg)?` leans every wall into the material. `twist: 90deg` turns it over the whole height,
  `end_scale: 0.5` is the size of its end, reached slowly at both ends with `is_eased: true`, and `back: 5mm` goes on behind the plane
- `solid.punch(drawing, on: top, depth: 8mm, draft: 5deg)?` cuts a drawing in from a plane, against the side that it faces. The hole gets narrower
  on the way down, or wider for an angle below zero, and goes all the way through without a `depth`
- `solid.draft(faces().at_angle(Z, 90deg), neutral: GROUND, angle: 3deg)?` tilts faces that are there, for a mold that opens the way that the
  plane faces. Each turns around the line where it meets the plane
- A wall that would close the shape or the hole before its end is refused

## Sweeps, pipes and springs

- `bar.sweep(along: path)?` moves a drawing along a `Wire`, with its origin on the path. `wall: .Inside(1mm)` leaves a tube inside the outline and
  `.Outside(1mm)` one around it. A drawing has one area here. A bend that is too tight is refused, with its place and a radius that works
- `wire_bent(corners, radius: 12mm)?` puts an arc at every corner, as a tube is bent. `wire_helix(radius: 20mm, pitch: 5mm, height: 30mm, around: Z)?`
  climbs around an axis, to the other side with `hand: .Left`. `wire(points)?` has sharp corners, `wire_through(points)?` is smooth, and there are
  `wire_arc`, `wire_tangent_arc`, `wire_circle` and `wire_bezier`. `path.on(plane)` lays a drawn path into space, and `joined_wires([a, b])?`
  makes one of several. `wire.at(0.5)?` and `wire.direction(0.5)?` tell a place on it, and `wire.reversed()` runs back
- `up: Y` says where the y of the drawing points at the start, which is `Z` without it. `frame` says how it turns from there: `.Steady` for pipes and
  handles, `.Upright(Z)` for ramps and rails that must not tip, `.Bending` or `.Toward(wire)`
- `twist: .Total(90deg)`, `.Eased(90deg)` or `.TurnEvery(80mm)` turns it on top of that, and `size: .To(0.5)`, `.EasedTo(0.5)`, `.WidthTo(wire)`,
  `.ReachTo(wire)` or `.Guides(right: a, left: b)` lets it grow. Both take stops: `twist: .Stops([twist_at(0, 0deg), twist_at(1, 90deg)])` and
  `size: .Stops([size_at(part: 0, x: 1, y: 1), size_at(part: 1, x: 2, y: 1)])`, or `.EvenStops(..)` for an even rate between them
- `sweep_between([drawing_at(0, square), drawing_at(1, round)], along: path, change: .Eased)?` goes from drawing to drawing on its way, with the same
  options. `.Straight` leaves a crease at each stop, and `.Smooth(0.1mm)` is what it does without a `change`
- `pipe([pipe_arm(run, bore: 10mm), pipe_arm(branch, bore: 6mm)], wall: 1.5mm)?` has one passage through all arms, and `rounded_pipe` also rounds
  the crotches by a `radius`. An arm starts inside of another one, or ends with it
- `compression_spring(wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Length(40mm))?.solid` stands on the ground. The coil is measured from the middle
  of the wire to the middle of the wire. `wire` may be a `.Strip(width: 3mm, height: 2mm)`, `rise` a `.Pitch(6mm)`, `shape` a `.Cone(10mm)` or a
  `.Barrel(20mm)`, and `ends` one of `.ClosedGround`, `.Closed`, `.OpenGround` and `.Open`
- `extension_spring(wire: 2mm, coil: 14mm, turns: 6)?` has a hook at each end. `upper: .Loop(across: 10mm)` is another one, and `.Off` none.
  `torsion_spring(wire: .Round(2mm), coil: 20mm, turns: 4.25, lower_leg: 15mm, upper_leg: 15mm)?` has two legs. Both leave a `gap` of 0.4 mm between
  their coils, as printed coils that touch fuse
- A spring also has its `free_length`, `solid_length`, `pitch` and `path`. Coils that would touch are refused

## Screws and nuts

- `threaded_rod(diameter: 12mm, pitch: 1.75mm, length: 20mm, clearance: 0.4mm)?` stands on the origin, and
  `part.cut(thread_cutter(diameter: 12mm, pitch: 1.75mm, length: 10mm, clearance: 0.4mm)?)?` makes the hole for it. Give both the same `clearance`,
  as each takes half of it. The model [screw](../models/screw.bcad) has a head and a nut
- Both ends slope, so that a nut finds its way, and `lead_in: false` leaves them flat. `hand: .Left` turns the other way, and `depth`, `crest` and
  `root` change the ridge
- `thread_ridge(radius: 20mm, pitch: 4mm, height: 6mm)?` is only the ridge, for a cap or a jar. Join it to a wall of that radius, or cut it with
  `inward: true`
- Threads print best upright, with a pitch of 1.5 mm or more

## Changes of a finished part

- `part.drill(at: (0mm, 0mm, 5mm), way: -Z, radius: 2.1mm, head: .Countersink(4.2mm, 90deg))?` drills all the way through from where the drill
  enters, or as deep as `depth: 6mm`. `.Counterbore(radius: 4mm, depth: 3mm)` is the step for a cap screw
- `part.pocket(face, drawing, depth: 3mm)?` and `part.boss(face, drawing, height: 6mm)?` put the origin of the drawing into the middle of the face
- `part.push_faces(faces().facing(-Z), distance: 2mm)?` moves faces, and rounds, chamfers and countersinks beside them follow.
  `part.move_feature(hole, by: (5mm, 0mm, 0mm))?`, `part.resize_feature(hole, radius: 2.5mm)?` and
  `part.change_edge(round, finish: .Chamfer(2mm))?` change what `find_feature` has found, also in a part from a file
- A feature belongs to the solid that it was found on, so find it again after each step
- `part.halved(plane)?` has a `front` and a `back`, and `part.split_by([tool])?` lists the pieces inside and outside of the tools.
  `part.resized(x: 80mm, in_proportion: true)?` is for a file in a wrong size, as holes stretch too. `drawing.roof(30deg)?` is a hip roof

## Holes, bosses and slots

`solid.features()` tells what a part has by its shape alone: holes, slots, pockets, bosses, posts, rounded edges and chamfers.

```bcad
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
- A function can take any type that `bloodcad calls` shows, also one that only a case holds: `fn text_of(end: HoleEnd) -> Text`
- `feature.kind()` is an enum with all sizes, `feature.faces()` its walls and floor for a step that works on faces, and `feature.bore()` the whole
  hole or shaft with all its widths. `solid.flats_on(boss)` gives the flats of a shaft
- A hole goes through only when a drill could leave on the other side

## Drawings on faces

- `solid.skin_at(at: point, up: Z)?` is a place on a flat face, a cylinder, a cone, a ball, a ring or the side of a vase, from outside or in a hole.
  `solid.raised(drawing, on: skin, height: 0.6mm)?`, `engraved(.., depth: 0.6mm)` and `pierced(drawing, on: skin)` follow the face from there
- `solid.raised_along(drawing, from: plane, height)?` and `engraved_along` let a drawing fall onto a part of any shape. The part is the `solid` of
  what they give, beside `longest_stretch` and `least_depth`
- `solid.inlaid(drawing, on: skin, depth: 2mm, fit: .Lip(width: 1mm, below: 0.8mm))?` lays a drawing into a face as a piece of a second material.
  It gives the `body` and the `inlay`, which go into one part as two bodies. `.Gap(0.15mm)` leaves room for a piece that goes in later, and without
  a `fit` only the bond of the materials holds it. `inlaid_along` lets the drawing fall
- `solid.gripped(on: skin, length: 16mm)?` cuts grooves for a hand around a knob, `.Diamond(30deg)`, `.Straight` or `.Diagonal(angle)`.
  `raised_texture(map, on: skin, span: .Around(12), height)?` and `engraved_texture` lay a picture of heights on a face. The map is a
  `height_map(rows)` of numbers from 0 to 1, or a picture. The part is the `solid` of what they give
- `solid.unrolled_at(at, up)?` gives the edge of a face as a flat `outline()`, and its `skin()` lays a changed one back
- `solid.balance(1.24g/cm3)?` has the `mass()`, the `center()` and `inertia_around(axis)`, and `balance_of([a, b])?` takes two materials as one
- `STANDARD_NOZZLE.check_drawing(drawing)?` refuses strokes and gaps that a printer leaves out. `check_relief(0.6mm, .Upright)?`, `check_grip(grip)?`
  and `check_texture(texture, .Up)?` judge heights, grips and textures. `nozzle(line: 0.25mm, layer: 0.1mm)?` is another one

## Free surfaces, frames and longer parts

A bottle or a cover that bulges is a smooth surface first, and then a solid of it:

```bcad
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
- `surface_through(rows)?` goes through a grid of points, as in `for j in 0..4 { for i in 0..6 { (10mm * i, 10mm * j, height(i, j)) } }`.
  `surface_near(rows, within: 0.2mm)?` is for measured points, and `patch(ring, points: [top])?` closes a loop like a skin
- `side.filled()?` is the solid inside, `side.with_thickness(1.6mm, .Back)?` a wall and `side.down_to(GROUND)?` a block. A bend that is too tight for the wall is refused
- A `Wire` comes from a drawing with `outline.on(plane)`, or from `wire(points)?`, `wire_arc(from, through, to)?`, `wire_circle(radius, around: Z)?` and `wire_through(points)?`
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

Do not open the STEP file of a motor or a bearing, since it has thousands of lines of numbers. `bloodcad listing motor.step` gives its bodies with
their sizes, holes and shafts, and `bloodcad listing motor.step plug` more about one. Model with those numbers in the places of the file, and leave
room: a printed pocket needs about 0.3 mm on every side.

STL and OBJ have no unit, so the model names it. A drawing says in `scale_source()` whether it has one, and in `skipped()` what was left
out, such as texts. A mesh that is open or passes through itself is refused, and nothing is repaired in silence.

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
  and become a solid with `to_solid(cell: 0.4mm)?`. `bloodcad calls Implicit` lists them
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
  `.second()` goes to `.place()`, `.follow()` tells how it moves, and `.assembly("lift")?` has both as parts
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
- A part stands for its name in all of these. Give a rough `place:` where several places would be right

## Plates

A part goes where there is room, or with `plate: 2` where there is room on that plate. `print: turn(180deg, around: X)` lays it on another side.
Parts keep 5 mm between the boxes around them. Some can lie closer, such as frames whose arms reach beside each other:
`part("left", frame, plate: 2, spot: (-9mm, 20mm))?` puts the origin of the part, after its `print` turn, at that place, counted from the middle of
the bed. Nothing moves or turns it there, and other parts go around the box of it. The report measures the real gap between the shapes, and tells
when a part hangs over the bed. A spot needs a `plate`, and the pieces of a `split` part have none in common.

## Text and long parts

- `font.draw(text, size, align: .Center)?` gives a `Drawing` from an `input font: Font = "file.ttf"`. Let raised letters begin a little inside of
  the part, and engraved ones end a little outside of its face
- `split("rail", solid, seams: solid.seams(along: X, pieces: 3, joint)?)?` cuts a part that is longer than the bed. A `joint` is `.Pins()`,
  `.Dovetails(slide: Z)` or `.Flat`, and `printer.pieces_for(length, joint)` counts the pieces
- `solid.cut_all(tools)?` and `join_all(solids)?` take a list in one step, which is faster for many small ones

## Control

- `if a { x } else { y }` and `match` are values. A `match` has an arm for every case, or `_`. Arms
  on one line need a comma between them
- `for i in 0..7 { hole(i)? }` gives the list of its values. `for x in xs if x > 0mm { x }` leaves some out
- Nothing changes after it is made. A loop hands a value on with `with`: `for at in places with body = plate { body.cut(post(at)?)? }`
  gives the last `body`. A later `let` may use a name again
- Two values go through a loop as one: `with both = start { let (count, at) = both .. }`. `(0, 0mm)` is a point, so a number beside a length
  needs its type: `let start: (Int, Length) = (0, 0mm)`
- A function cannot call itself, also not through another one
- `dbg(x)` prints a value with its line, and gives it back. A long value is cut and ends in ` ..`. A step that can fail still needs its `?`:
  `dbg(circle(radius: 4mm)?)`

## Limits

A run has a budget of steps, list elements, text length, triangles, memory and time. A model that needs more stops with the code of the limit. A number
that grows past what a computer can hold stops it too. A type holds at most 100 values, counted all the way down
through tuples and records, with a list as one more than what one element has, and a `match` is refused
when its cases are too many to look through. The clock, the network
and chance cannot be reached. A model reads only the files that its inputs name.

## Errors

Every error has a code, a place in the source, what was found, what was expected and a hint. Codes are words such as `unit_mismatch`, and those
of the geometry such as `crosses_itself` look the same. A check reports all errors of a file at once.

## How it is made

`text → tokens → syntax tree → checked program → design`. The syntax tree has names and no types. The checker turns it into functions of
Rust that are typed by what they return: a `Solid` in the language is a `Code<Solid>`, a length a `Code<Real>`, and a `Real` is always finite. So a value of the wrong kind has no way to be
written down once a program is checked, and the evaluator has no case for one. Calls of the SDK enter through a registry that reads the types of the language
off the Rust functions, so the two cannot disagree.
