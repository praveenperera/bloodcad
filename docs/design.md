# Design

The Blood package `cad` is the library, and uses only the standard library. A
solid is a closed mesh of triangles. Lines, arcs and Bezier curves stay exact in
2D and become facets when a profile turns into a solid.

## Layout

Each area owns its files, and nobody else edits them. A new file of an area
starts with the area's name or with a name from its row.

| Area | Files in `cad/` |
| --- | --- |
| Core, shared | `error` `math` `affine` `plane` `surface` `tolerance` `solid` `faces` `mesh` `chosen` `bounds` `tree` `region` `clip` `boolean*` `primitive` `cad_tests` |
| Curves: profiles and sketches | `curve*` `path*` `profile*` `sketch*` `drawing*` |
| Solids: making and changing them | `sweep*` `edge*` `shell*` `draft*` `offset*` `thread*` `hull*` `frame*` `pattern*` `feature*` |
| Topology: selecting, measuring, repairing | `select*` `measure*` `fit*` `printing*` `repair*` `simplify*` `color*` |
| Files | `stl*` `obj*` `dxf*` `glb*` `import*`, and all of `files/` |
| Text, outlines of faces, detail on surfaces | `text*` `font*` `projection*` `detail*` |
| Implicit: fields, lattices, voxels | `implicit*` `lattice*` `voxel*` |
| Mechanisms | `placement*` `assembly*` `mate*` `gear*` `geneva*` `motion*` `joint*` `lap*` |

A change to a core file is small, only adds, and gets its own commit.

`files/` reads 3MF, SVG, and image files, and reads and writes STEP files. It is its own package because it
depends on `xml`, `zip`, and `image`, while `cad` builds with no external packages. Shared reader code
lives in `cad/import*`: the error types, limits, mesh-to-body splitting,
and outline pen. `Drawing.from_loops` sorts outlines into profiles.

`check/` reads STL files and shares no code with `cad`, so a bug in one does
not hide in the other. Both therefore have their own search for crossings, folds and walls without thickness, and so does the judge
in `stress/judge.blood`. Do not merge them. `stress/walls_tests.blood` holds them to the same answers. `stress/` stress-tests Booleans and drawings on random hard
cases and gears across many sizes.

`check facts` measures parts against the lines that [facts.md](facts.md) explains. `check/facts_lines.blood` turns all lines into the
type `Fact` before anything is measured, so the code that measures never sees text. A new kind of line needs its row in
`check/facts_kinds.blood`, from which the guide, the examples in the messages and the words that may follow come, its reader, and its
answer in `check/facts.blood`. `verify/ladder/lines.ts` holds the lines of `verify/ladder/lines/` to the right and the wrong versions of the
ladder: a wrong version for which every line holds is a gap in what lines can say. The 3MF reader in `check/threemf.blood` is its own for the same reason
as the STL reader.

`kit/` brings `cad`, `check`, `print`, `files`, and `view` behind one command, as [models.md](models.md) explains. Its only geometry
code is first-layer relief and splitting large parts; `cad` knows nothing about them. Everything
`export` writes comes from `written` in `kit/run.blood`, which is also where new output file types go.
`kit/pictures.blood` renders pictures with `view`.
`kit/hint.blood` names the command of the guide after a check that did not pass.

`guide/` prints the part of these documents, or the calls, fields and cases of the sources, that somebody asks for. The documents are its only
source, so advice about an error goes into [errors.md](errors.md), and a fault of the compiler into [blood.md](blood.md). It prints at most 6,000
bytes. `scripts/guide.sh` builds it from a copy outside of the workspace, so that it still answers while a design has errors. `verify/guide.ts` looks up every heading, public name, field and error, checks all links, and limits the pages that an agent reads
first. When a section gets too long to print, give its parts headings.

`project/` is the program behind `./bloodcad.sh` in a folder of someone's own designs. `scripts/bloodcad.sh` does only what has to
happen before Blood runs: it fetches the commit in `bloodcad.pin`, installs the compiler, builds this program and hands over
to it, with the lock of the folder as open file 9. Each design has a build cache of its own, since Blood compiles a design from the
beginning when another one in its cache or in `workspace.blood` changes. `check`, `view` and `measure` are built in the workspace
of BloodCAD for the same reason.

`tests/` runs the checks. `tests/checks.blood` lists each one with its part, those that have to pass before it, and the cache of the
compiler that it keeps to itself, so a new check needs its line there and a function. `tests/plan.blood` runs up to four at a time.
`steps/` is what `tests/` and `project/` share: running programs and locks. Shell remains only for what runs before Blood or the program
is there. The check `starters` refuses any other script, so write a new tool or check in Blood.

Printer-dependent numbers have one owner, `kit/printer.blood`: the bed size, fit gaps, and allowances.
`Builder.build` receives it, and it tracks which values came from a profile so a report cannot present a default as
measured. A `Clearance` with a negative gap, or of class `Press`, is a press-fit pair. `.Gap(0.0)` is refused, as `rests_on` is for
parts that touch. Only such a pair may
share material, and `kit/contact.blood` measures penetration depth.

`Design.split` cuts twice. First it cuts with plain planes to find which pieces touch and where joints fit
(`kit/split_plan.blood`, and `kit/split_tail.blood` for dovetails). Second, each side of a seam is cut with a single tool that already includes the joints
(`kit/split_joint.blood`), so no Boolean terminates on an earlier joint. The `fill` check compares volumes against
the expected joint gaps. Its dovetails are separate from `cad.dovetail`, which builds a rail and slider as
standalone parts rather than cutting both halves out of an existing solid.

All files of the package share one namespace. Start the names of free helper
functions and constants with the area's word, or make them methods of a type
that the area owns. Two areas that both add `fn trim(...)` will not merge.

### STEP files

A STEP file describes each body by flat faces that share their edges (`files/step_faces.blood`), and `files/step_text.blood`
writes the lines. Triangles that touch, lie in one plane and have one color make a face, whatever feature they came from. An
edge drops the points that lie on it, and both of its faces drop the same ones, so no corner sits in the middle of a
neighbor's edge. Everything stays within 0.0000001 mm, the precision that the file states and most programs assume.

Each face is then proven: one outline, the holes inside it, the area of its triangles, no point that it passes twice, no two sides
closer than 0.00000025 mm, and at most 1,000 corners. A face that fails comes apart into pieces with a plain outline and no holes, a
piece that fails into its triangles, and a triangle that fails is the error `TooThin`. So is a wall
that thin beside a hollow, since Open CASCADE takes the hollow for a second body then. The result is a file that no reader has to
repair. Two of these rules exist for Open CASCADE. It breaks some faces that meet themselves at a corner, and it takes minutes for a
face with thousands of corners. It is also slow when neighbors are far apart in the list, so every face in it touches an earlier one.
Above 45 MB the file lists the corners of each face without its edges, which takes less than half the space.

Reading goes from text to records (`files/step_book.blood`), from records to an assembly of bodies with places and units
(`files/step_tree.blood`), and from a body to its corners, edges and faces with exact surfaces (`files/step_draw.blood`).
`cad/trimmed*.blood` makes a solid of those. Each edge becomes points once, and the faces on both sides use the same points, so
the solid closes whatever the shapes of the faces are. A round face is rolled out flat, cut open where it closes on itself, and
filled with triangles, which are split until none is farther from the surface than the tolerance. The exact surface goes into the solid
beside them, so a finder still sees a cylinder with its radius. A face that a turned or pulled curve leaves behind becomes a
spline surface without any loss (`cad/trimmed_swept.blood`). Both halves of an oval that is turned around its own middle leave the same
places behind with opposite sides, and few files say which is meant. Such a face has an open side: its seam decides, or else
the one choice that makes a solid, and with two the body is refused. A spline surface is first compared with the plain ones, and becomes the one that it
follows within 0.0002 mm. Any other is rolled out by its own two numbers, scaled so that a facet is about as wide as tall
(`cad/trimmed_sheet.blood`). An edge belongs to two faces, so a face that twists along a straight edge puts more points on it
before any face is filled. A body that cannot be made so is an entry with the reason, and never left out.

## Where input is checked

`V2`, `V3`, `Affine` and `Affine2` are plain numbers, so arithmetic with them
cannot fail. Every step that takes numbers into a shape checks them, once:

| Type | Promise | Made by |
| --- | --- | --- |
| `Direction`, `Plane` | Length one, axes at right angles | `Direction.new`, `Plane.new`, `Plane.facing`, `Plane.named`, `Plane.at`, `Plane.moved` |
| `Tolerance` | A chord from 0.00002 to 10 mm, a turn from 0.1 to 90 degrees | `Tolerance.new` |
| `Loop` | Closed. It may still cross itself | `Path.close`, `Loop.polygon` and others |
| `Profile` | An outline with holes that neither cross nor touch at the standard tolerance | `Profile.new`, `Profile.with_holes`, `Profile.without_holes` |
| `Font` | Tables that lie within the file. A glyph is checked when a text uses it | `Font.parse`, `Fonts.load` |
| `Drawing` | At least one profile. Profiles neither cross nor touch | `Loop.drawing`, `Drawing.from_loops`, `Font.draw`, its Booleans and offsets |
| `Sheet` | A drawing on a plane | `Drawing.on`, `Wire.sheet`, `Solid.sheet` |
| `Wire` | At least one curve in space, each starting where the last one ends | `Wire.lines`, `Path.on` and others |
| `Skin` | A place on a flat or turned face | `Solid.skin_at` |
| `FreeSkin` | A place on a free surface, where its row and its column have a length | `FreeSurface.skin_at`, `FreeSurface.whole_skin` |
| `HeightMap` | A full grid of at least 2 x 2 numbers from 0 to 1 | `HeightMap.new`, `HeightMap.stretched`, `files.read_height_map` |
| `Mesh` | Finite points, and every corner has a point. It may be open or empty | `Mesh.new`, `Mesh.from_places` |
| `Solid` | Closed, within 1 km of the origin, every surface facing the right way, a volume above zero | `Mesh.to_solid`, sweeps, Booleans, `Solid.moved` |
| `ChosenEdges`, `ChosenFaces` | At least one, and bound to one solid | `Solid.choose_edges`, `Solid.choose_faces` |

Lofts, sweeps, details and `Mesh.to_solid` search for triangles that pass through each
other or fold back, with `Solid.self_crossing`, and fail with `Tangled`. Booleans have a faster search, `Solid.flaws`.
Neither is a proof.
[kernel.md](kernel.md) says what they miss. A new operation that can bend a
surface through itself has to call `Solid.self_crossing` before it returns.
Solids from fields do not: a triangle never leaves its cell, and the ones in a
cell are chosen apart. Their tests run that search instead.

A file reader returns a `Mesh`. `Mesh.to_solid`, `Mesh.to_solids`, and
`Mesh.repair` convert it into a `Solid`. The first makes one solid without changing
anything. `Mesh.repair` reports every change and fails if the holes it
closed leave the original volume too uncertain. `Mesh.to_solids` splits a file into separate bodies
(each with its cavities) and also refuses zero-thickness walls; it runs its own
intersection search because 32-bit files lose precision far from the origin. Only
`Mesh.voxel_repair` takes another route, building a new surface on a grid. Multiple
parts are a list of solids; no single solid holds unchecked parts, and
`fit` checks whether two solids overlap.

A selection carries a digest of the solid it came from. Operations read it
via `sides_on(solid)` or `triangles_on(solid)`, which refuse any other solid
with `WrongSolid`. Re-select after each change.

## Tolerances

Lengths are in millimeters and angles in degrees. The constants are in
`cad/tolerance.blood`:

| Name | Size | Meaning |
| --- | --- | --- |
| `REACH` | 1e6 | The farthest a coordinate may be from zero |
| `SPECK` | 2e-5 | Edges and triangle heights below this disappear in Booleans |
| `FINEST` | 2e-7 | The finest speck a Boolean falls back to when cleaning damages a thin wall |
| `LEVEL` | 1e-6 | How far a point may leave a flat face when it is merged away |
| `JOIN` | 1e-9 | Points of a sketch closer than this are one point |
| `HAIR` | 1e-6 | How far a Boolean moves one of the solids while it asks what lies where. Faces closer than this meet. Faces are also filled at the moved places, where no outline touches another |
| `WIDE_HAIR` | 2e-5 | How far it moves one at most when `HAIR` leaves something too thin for a file |
| `MOST_POINTS` | 10,000 | Points along one curve or path |
| `MOST_DRAWN` | 500,000 | Points of all outlines and holes of a drawing together |
| `MOST_TRIANGLES` | 4,000,000 | Triangles of one sweep |

- An operation with curves takes a `Tolerance` as its last parameter, or in its
  options, with `Tolerance.standard()` as the default: facets within 0.01 mm
  that turn by at most 8 degrees.
- The points of a curve lie on it, so an outer surface comes out a little small
  and a hole a little narrow.
- Surfaces that should match need the same tolerance and direction. Otherwise
  their facets differ and leave slivers.
- Use exact quarter turns through `sin_cos_degrees`, so that flush faces stay
  flush.
- Never compare for equality across a Boolean. Use a constant from the table.

## Errors

- Expected errors are typed `fails` rows. A failure is never an empty result, a
  default value or a comment.
- `ShapeError` belongs to the core. Every other area has an enum of its own in
  its own file, such as `StlError`, `SketchError` and `DrawingError`, with
  `std.Show` derived and one doc comment per kind.
- An operation or selection that leaves nothing fails with `ShapeError.Nothing`.
- A result that cannot be told from a wrong one is refused, or has a name of its
  own, such as `Fit.Unclear`.
- Test numbers for what must be true, as in `if !(x > 0.0) { fail ... }`. NaN
  fails every comparison, so this form refuses it too.

## Names of trait methods

No trait may define a method with the same name as a Blood system service operation, such as `read`, `write`, or `exists`.
Blood 0.0.19 treats a call like `std.sys.Fs.read(path)` as a potential call to that method and then type-checks far more of
the library, even in programs that never use the trait. When `kit.Model.sizes` was named `read`, a first build checked:

| Program | Named `read` | Named `sizes` |
| --- | --- | --- |
| `check` | 3937 items, 7.8 s of processor time | 48 items, 1.9 s |
| `label` | 2932 items, 7.2 s | 516 items, 3.4 s |
| `starter`, a model | 5494 items, 17.3 s | 1063 items, 5.8 s |

The check `trait_names` refuses such a name.

## What `dbg` prints

Every type marked `pub` in `cad`, `kit`, `check`, `print` and `files` has `std.Show`, so that `dbg` prints it. Derive it, or
write a short text by hand for a type that holds a mesh, the bytes of a file or a long list. `cad.first_few` shows the start
of a list and how many more there are. The check `shown_types` refuses a type without `std.Show`, and in `cad` and `files` one
that derives it although it holds a list.

In `cad`, whole shapes such as `Solid`, `Mesh` and `Field` have none, as they would print pages of numbers, and neither has a
type that holds one. `tests/show.blood` lists the shapes and finds what holds them.

A new error type of `cad` also goes into `Builder.build` in `kit/model.blood`
and `kit/attempt.blood`, so that a model may pass it on. The check `passed_errors` refuses one that is missing.

## Solids that are clean

A Boolean seals its result, and the next one looks only at what it changes. The seal is a digest of the points,
triangles and face numbers in `cad/solid_seal.blood`. So a function that changes any of them breaks it, and need not
remember to. A new part of `Solid` that a Boolean cleans also has to go into `Solid.seal`.

`blood run tests.main -- both-ways` runs every Boolean of the feature code a second time with nothing left out, and stops where
the results differ. Run it after a change to `cad/boolean*.blood`: [kernel.md](kernel.md#booleans).

## Adding an operation

1. Put it in a file of your area. Functions that make a solid are free
   functions, such as `extrude`. Those that read or change one shape are methods.
2. Take checked types where they exist, and put optional inputs in a struct with
   defaults, such as `RoundOptions`. If brepjs has another name for it, say so
   in the doc comment.
3. Build new solids from points and corners through `Solid.from_triangles`, or
   out of existing operations. Both check that the result is closed. Say which
   [face](#names-that-survive-an-edit) each triangle belongs to.
4. Give the operation a limit where it could run away, as `TooFine` does. An
   error about a count says how many there are and how many work, as
   `TooManyPoints` does.
5. Test it in `cad/<file>_tests.blood`.

`cad/primitive.blood` is a short example.

## Tests

- Test files end in `_tests.blood` and sit beside the code. `cad_tests.blood`
  has the shared helpers `near`, `cube`, `centered` and `sound`.
- Compare with an exact value where one exists, and otherwise with a brepjs
  measurement and a stated tolerance.
- Test one refusal for each way that a step can fail, by its kind.
- Keep every failure that was fixed as a case with a name or a seed.
- `blood run tests.main` runs everything, and `blood run tests.main -- only NAME` one check and what it needs. The bassinet
  shows changes in the kernel, because its part lists hold a digest of every file.
- All tests in Blood run as a release, in three parts that GitHub runs at once. A part fails if one of its tests did not run,
  and `tests_complete` if a test is in none of them. A release keeps
  the checks for overflow, indexes and asserts, but not the names in the trace of a crash: run the test again with
  `blood test PACKAGE -k 'TEXT'` to see them. `Tasks.Deterministic` only works without `--release`, so a test that needs
  it goes into `check`.

## Proofs

`proofs/` proves a few statements about the geometry in Lean and tries the steps of `print.save` in TLA+. Tests tie both to the code.
It is optional and has a command and a [page](../proofs/README.md) of its own. Nothing else needs it.

## Names that survive an edit

Every triangle of a `Solid` knows the number of the model face it came from, and
the solid knows the exact surface behind each number:

| Call | Answer |
| --- | --- |
| `solid.face_numbers()` | A `FaceNumber` for each triangle |
| `solid.surface(number)` | `Flat`, `Cylinder`, `Cone`, `Sphere`, `Torus` or `Turned` with its place, size and the side of the material, `Free` for other shapes, or `Unknown` for triangles from a file |
| `solid.face_count()` | How many numbers were given out, with those of vanished faces |

**Who hands out numbers.** Sweeps and primitives do:

| Shape | `START_FACE` | `END_FACE` | `FaceNumber.wall(n)` |
| --- | --- | --- | --- |
| `extrude`, `loft` | First profile | Last profile | Edge `n`, outline first, then holes. A loft goes on with the next gap |
| `revolve` | First profile of a part turn | Last profile of a part turn | Edge `n`, without edges on the axis |
| `box` | Bottom | Top | Front, right, back, left |
| `cylinder`, `cone` | Base | Top | 0 is the round side |
| `sphere`, `torus` | Unused | Unused | 0 is all of it |

`Loop.circle` and `Loop.ellipse` count as one edge. Several bodies made at once, as
from a sheet or a text, get their numbers one body after the other. A `Sheet.loft` between
outlines with the same edges numbers them like `loft`. `extrude_shaped`, other sheets,
`loft_shaped`, sweeps along a path, `hull`, `roof` and `thread_ridge` find their
faces by angle, as for a file.

**What an edit does.** Numbers never shift, so a list of names kept beside a
solid stays right:

- `Solid.moved` keeps numbers and moves the surfaces. A ball that is stretched
  in one direction becomes `Free`
- In a Boolean the first solid keeps its numbers. Face `f` of the second becomes
  `f.behind(first)`. In a cut its surface turns inside out, so a drill leaves a
  hollow cylinder
- A face that is split keeps one number for all pieces, and a face that vanishes
  leaves its number unused. A lookup has to expect several pieces or none
- `fillet`, `chamfer`, `shell`, `hollow`, `drill`, `boss` and the other features
  are Booleans with the part first, so the faces that they leave alone keep their
  numbers. `move_faces`, `draft` and `remove_faces` keep them too, with the surface
  at its new place, and so do `stretch` and `stretch_face`. When one exact surface has pieces on
  both sides of a stretch, the piece that moved gets a number of its own. `offset`, `thicken` and `shell_around` make new faces

**Colors use the same numbers.** `Painted` has one color for each. When only a part
of a face gets a color, that part gets a number behind all others and keeps the
exact surface. Topology still finds one face there, because both parts are flush. Only
a `Free` face counts as two then.

**Flush faces stay apart.** A union of two blocks side by side has two faces on
top, with a line between them that costs a few more triangles. To treat them as
one face, call `solid.with_flush_faces_joined()`. It gives faces that touch and
share one surface the lowest of their numbers. The triangles stay the same, and
the next Boolean drops the line. `Surface.is_flush_with` compares two surfaces.

**Files know no faces.** `Mesh.to_solid` puts neighbors that meet at 15 degrees
or less into one face, and `Solid.with_faces_by_angle` does so for another
angle. Only flat faces get a surface, and the others are `Unknown`. `Solid.topology` looks for
cylinders, cones, balls and rings in those, and takes the known surfaces of all others. `cad/shapes*.blood` does the search.
It starts from a few neighboring facets, follows the surface through them as far as the corners lie on it, and claims it
only when enough facets prove it. The slack is the rounding of the file, which `rounding_of` reads from its numbers when the
mesh becomes a solid. It is at least half a `SPECK`, since the points of a built part lie that far off their surfaces. Each `Unknown` face keeps it as `within`, so moving the part changes nothing. A flat face that can be a
facet of a coarse circle is `Unknown` too, with `flat` set, and `skin_at` runs the search for it.

**An edit of a feature moves corners.** `Topology.dragged` (`cad/drag.blood`) gives each face a move. Each corner goes to where the moved faces
around it meet again, and flat faces get new triangles. Rounds and chamfers count as strips that follow the two faces beside
them. Taking faces away has three ways, in this order: `Solid.capped` (`cad/heal*.blood`) closes each rim in the faces around
it, `Topology.sharpened` (`cad/unround.blood`) lets the two faces beside a strip grow until they meet, and `closed_across`
closes the holes that cross a groove too and drills them again. Only drilling is a Boolean, which a hole in a round wall needs too, so all
other faces keep their triangles and numbers.

**In a new operation**, pass the numbers with the triangles:
`Solid.from_triangles(points, corners, .Some(Faces { of, surfaces }))`. `Soup`
collects them: call `soup.begin(surface)` before the triangles of each face.
Without them the faces are found by angle.

A selection carries a digest and ends with the next change. To find a face again after a change, give it a
[name](#names-for-features).

## Names for features

A number says "wall 3". It stays right while one solid is edited, but not when the program runs again with other
sizes: one more hole shifts the numbers behind it, and `Loop.rounded_rectangle` has 8 sides, or 4 when its radius
is 0. A name says "the top of the boss" and gives that face or an error, never another face. [inspect.md](inspect.md#names)
shows how to use them, and [recipes.md](recipes.md#a-part-that-finds-its-faces-at-every-size) has a whole part.

### What gets a name

A feature, which is the solid of one step before it is joined to others or cut out of them:

| Call | Names |
| --- | --- |
| `solid.named("boss")` | All faces of the solid. On a sweep of one outline or a primitive that nothing has changed but moves, also its parts: `start()`, `end()` and `side(n, of)`. A drawing with several outlines makes several bodies, and none of these parts |
| `solid.with_new_faces_named("foot", before)` | The faces that steps such as `fillet`, `shell` or `drill` added to `before`. Refused with `NotAnEdit` when the solid does not begin with the faces of `before`. |
| `solid.with_faces_named("seat", chosen)` | Chosen faces. For places that no step made on its own |

`side(n, of)` says how many sides the outline has. When a size changes that count, the answer is `OtherSides` and not a
neighbor. A side that no outline of that count has, such as `side(8, 8)`, is `BadSide`. The parts `start`, `end` and `side`
belong to one step. A feature that was put together before it got its name has none, and asking for one fails with `NoParts`.

An empty name is refused with `Empty`, and a name that the solid has already with `Taken`, since a second feature under one name
can only be a mistake there. Two solids with one name may be joined all the same: copies from a pattern share theirs.

Names add up. A face can have several, such as `bore` and `left hinge`, and a finder asks for both:
`face_finder().named(feature("bore")).named(feature("left hinge"))`.

### How names travel

They are in the `Faces` of the solid, as rows with a name, a part and a face number. So they go
wherever the numbers go, and no operation needs a second version for named solids. That struct has no defaults: an operation
that builds a `Faces` has to say what becomes of the names, and `Faces.with_triangles` is the way for most.

| Step | Names |
| --- | --- |
| Moves, turns, mirrors | Stay. `start` stays the start, also upside down |
| Booleans, `drill`, `pocket`, `boss`, `fillet`, `chamfer`, `shell`, `hollow` | Those of both solids. In a cut, the names of the tool go to the walls that it leaves, so a blind hole has the end or start of its drill as its floor |
| `move_faces`, `draft` | Stay. Faces that come to lie in one plane become one, and their names cover a part of it |
| `remove_faces` | Stay. The face around an opening covers it, with its names |
| `stretch`, `stretch_face` | Stay on both sides, and the walls along the gap get longer |
| `shell_around` | The inside of the wall has the names of the faces that lay there, as after a cut. The outside is new |
| `offset`, `thicken` | All are gone. The surface is put together from pieces of a layer over many faces, and nothing tells which one a triangle belongs to |
| Patterns, `mirror_join` | Every copy has them all. Name the copies apart before joining them, or ask for all |
| `with_fewer_triangles` | Stay. A flat face that it takes for a part of a curve has no exact surface after that. A named part of a joined face that is narrower than the allowed distance can go unnoticed |
| `split_lap` | Every piece has those of the wall. The sides of the tongue and of its room are new |
| `extrude_to` | None, as after `extrude`. The end does not take the names of the surface that it follows |
| Splitting into halves or bodies | Every piece knows all names, and those of the faces that it lacks are gone |
| `with_faces_by_angle` | All are gone, as it makes new faces |
| Files, fields, `hull` | None |

### What an answer is

Take `named_surface` to place and measure, `choose_named` to change or color, and `named_face` when the
face has to be whole:

| What became of the face | `named_surface(name)` | `choose_named(name)` | `named_face(name)` |
| --- | --- | --- | --- |
| It is there, smaller or larger | Its exact surface | Its triangles | The face |
| A slot splits it | Its exact surface | All pieces | `Several` |
| Copies share the name | `Several`, unless all lie on one surface | All copies | `Several` |
| It is flush with a neighbor and forms one face with it | Its exact surface | Its own triangles. `Joined` when the line between both is gone, as after `with_flush_faces_joined` | `Joined` |
| Nothing is left of it | `Gone` | `Gone` | `Gone` |
| Nobody gave the name | `Unknown` | `Unknown` | `Unknown` |
| Only triangles tell where it is, as for a free shape | `NotExact` | Its triangles | The face |

`with_flush_faces_joined`, `move_faces` and `draft` drop lines between flush faces, so nothing tells any longer
which part of the joined face had the name. When a later step takes something off that face, the part with the name may be
what went away, and `named_surface` answers `Joined` as well. A tag, a color or a new name on some triangles of the joined face
splits it, and the pieces then count together. Give names after such a step, or ask for the surface before the cut.

`named_edges(a, b)` gives the edges where two named faces meet, and fails with `Apart` when both are there and do not
meet. That is the only name of an edge. All kinds are in `cad.FaceNameError`, each with the name that was asked for.

A blind hole shows why `Gone` matters. When the plate gets thinner than the hole is deep, the hole has no floor, and the model
stops. A search for "the flat face that looks up near this point" would give the top of the plate.

### What it costs

Nothing measurable. A plate with 1,000 named bores, cut in one step, took 0.98 of the time of the same plate
without names, and unnamed solids took the same time as before, both within the 2 % run-to-run variation.

### In a model

`build` names each feature as it creates it and queries by name wherever it needs a face. `kit` reports a `FaceNameError` like
any failed step, including which dimension to revert. `PartOptions.bed` takes a face name and places that face on the
bed instead of requiring a manual rotation.

### Tags are names

`Painted.with_tag` adds a name to chosen faces, and `faces_tagged` finds any name. Only a tag can gain
additional faces later, since brepjs allows it.

### What names do not promise

The same name on a different feature refers to a different face: names follow the program, not the
shape. Outline sides are indexed, so an outline that keeps the same edge count but starts at a different corner shifts them.
Name such a side with `with_faces_named` and a finder on the simple solid before joining anything else to it.
