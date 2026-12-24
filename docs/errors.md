# What an error means

A refused step or a failed check writes no file. Do not work around it by dropping the check. You need not read this page:
`./bloodcad.sh guide` prints the advice for one message, as in `./bloodcad.sh guide FeatureError.TooLarge`, and so does `scripts/guide.sh` in a clone
of this repository. Errors of the compiler are in [blood.md](blood.md).

## Shapes and drawings

| Message | What to do |
| --- | --- |
| `a step gave no shape: cad.ShapeError.X. It works with bit at its default` | That dimension takes part in it. Limit its range, or make the shape follow it. It is a hint: the wrong number may also be another one of the same step, such as a tolerance or a radius that you wrote in the code. If it is not clear which step it is, put `kit.step("name", try cad.fillet(...))?` around the likely ones: [models.md](models.md#steps-that-fail). A call with two kinds of errors needs [`catch`](models.md#steps-that-fail) instead |
| `All dimensions have their defaults, so the model is wrong`, `It fails with all dimensions at their defaults too` | The step fails for every size, and the message cannot pinpoint which step. Name the steps with `kit.step`, or remove features until it passes |
| `Degenerate` | A size is zero or negative, often a difference such as `width - 2.0 * wall` |
| `SelfCrossing`, `BadInset` | An outline crosses itself, or a radius or inset is larger than the shape allows |
| `TooFine` | One curve needs more than 10,000 points, or a solid more than 4,000,000 triangles. Give a coarser `Tolerance` |
| `CrossesAxis` | The profile of `revolve` reaches below x = 0, where x is the radius: [recipes.md](recipes.md#a-round-part) |
| `Mismatch`, `Folded` | The loft sections differ in their number of edges or holes, or are out of order. Use `Sheet.loft` to join drawings with different edges |
| `EdgeTooLarge` | The bevel of `extrude_beveled` does not fit the height, or is negative or too small to show |
| `TooManyPoints` | The drawing has more points than the message allows, often a grid with too many holes. Use fewer holes, or holes with fewer sides: [recipes.md](recipes.md#many-holes-at-once) |
| `DrawingError.Unclear` | Edges of a drawing lie almost on each other. Move or resize one by 0.01 mm or more |
| `Nothing` | A cut removed everything, or two shapes do not meet. Check positions |
| `Tangled`, `Touching`, `TouchingSurfaces`, `FoldedTriangles` | Two surfaces nearly or just touch. Move or resize one by 0.01 mm or more so they clearly overlap or clearly stay apart. If it comes from writing the result of `shell`, `hollow`, `shell_around`, or `offset` to a file, call `any_shell` or its counterpart instead |
| `DrawingError.Touching`, `DrawingError.Unclear` | Two outlines meet in one corner or nearly lie on each other at the place in the message. Move one by 0.01 mm or more, or use `cut_parts` instead of `cut` |

## Edges, walls, holes and sweeps

| Message | What to do |
| --- | --- |
| `InspectError.NotFound`, `InspectError.Several` | `find_feature` or another search fits nothing, or more than one. Print `in_words()` of all `features()`, and narrow the finder or take `nearest_feature`. If a slot was found before, see [what changed for slots](inspect.md#features-of-a-part) |
| `FeatureError.Unclear` | Several edges or faces meet at that point. Pick a point in the middle of the one you mean |
| `FeatureError.Backwards` | The axis of a hole leaves the part at `at`. Reverse it. From the top, a hole runs along `cad.Z_AXIS.reversed()` |
| `FeatureError.Buried` | The hole's `at` point lies inside the part, or the axis runs along the surface there. Put `at` on the surface where the drill enters. For a branched pipe, an open end lies inside another arm's wall; make that arm longer. For `extrude_to`, part of the drawing starts inside the material, or where the surface comes down to it |
| `FeatureError.Missed` | The part does not reach the plane, face or tool. For `extrude_to`, part of the drawing passes beside the solid |
| `FeatureError.Hidden` | Something from the side covers part of the path of `extrude_to`. Start above it, or stop there with a height |
| `FeatureError.NoEdgeRoom` | From `fillet`, `fillet_varying`, `fillet_each`, or `chamfer`: the size does not fit on the edges. `x`, `y` and `z` are a point on the edge that limits it, and `why` says what is in the way there. `largest` is what to write instead, and it was tried: `radius 2.4`, `.Even(0.4)` for a chamfer, `radius 3.2 in place of 5.0` for the edges of `fillet_each` that had 5 mm, or `every radius times 0.8`. The other edges can keep the size when that edge gets its own radius with `fillet_each`, or its own call. If an edge bends too tightly, a larger round of that corner in the drawing makes room too. If the edge seems to have room, the facets may just miss: try another tolerance as the last argument, such as `cad.Tolerance.new(0.003, 4.0)?`, or go back to the default if you gave one. On an inner edge between two solids that you joined, `blend` with those two solids may work instead of `union` and `fillet`: [fields.md](fields.md#smooth-joins). It does not help on outer edges. If that size is far less than you asked for, or none was found, round the outline before `extrude`, change the shape there, or leave that edge sharp. See [features.md](features.md#edges) |
| `FeatureError.TooLarge` | From all other calls that have a size, such as `shell`, `offset`, `drill`, `change_edge`, or a pipe with a round (`fillet`, `fillet_varying`, `fillet_each` and `chamfer` give `NoEdgeRoom` instead, except for a chamfer whose angle never meets the other face): the size, wall or move does not fit, or the part is too thin there. Make it smaller. From an edit of a finished part: the hole or boss would meet another face than before, or its round or chamfer has no room, see [inspect.md](inspect.md#change-a-finished-part). Make the size a dimension, and halve the way between one that works and one that fails, as in `check round=6`. Put `kit.step` around the call to see which one fails. For a branched pipe, start the arm in a wider one, make the arms longer, or use a smaller round. For a spring, make the wire lower or the coil wider |
| `FeatureError.NoExactWall` | From `shell`, `hollow`, `shell_around`, or `offset`: the wall may exist, but cannot be built from the old faces. The message names the call that builds it on a grid, with its size, such as `cad.any_shell_around(part, open, 2.4)`. Use that one. If the wall would close an opening, that call fails with `ImplicitError.TooThin`, and then only a thinner wall helps. For a very thin wall on a large part, the message says to make the wall thicker or to work on a piece. `why` says at which place the wall would be too thin or too thick (`Uneven`), where it would come out beside an open face (`Beyond`), or that its pieces do not join (`Apart`). See [features.md](features.md#walls) and [fields.md](fields.md#walls-that-the-exact-way-refuses) |
| `FeatureError.TurnsBack` | A path turns straight back on itself, `along` mm from its start. Move one of the points beside that place, or go around with an arc: two corners of 90 degrees, or `Wire.tangent_arc` |
| `FeatureError.TightBend` | A path bends tighter than its outline is wide. `along` says where, in mm from the start of the path. Bend it with the radius `least` or more, or make the outline narrower on the inside of the bend |
| `FeatureError.ShortPiece` | Two corners of a path are too close, or an outline, size, or twist stop is too close to a corner. Make the segment between them longer than `least`, move the stop, or give `Wire.bent` a smaller radius |
| `FeatureError.MeetsItself` | What follows the path runs into itself at `along` and `other`. Move these places apart, or make the outline smaller |
| `FeatureError.NoRoom`, `FeatureError.UnevenWall` | The outline is too narrow for the wall there, the wall closes a neck of it, or it changes too fast. Make the wall thinner, the outline larger or the change longer, and round sharp corners of the path |
| `FeatureError.CoilsTouch` | The spring coils are too close. Make the spring longer, or use fewer turns or thinner wire, until the pitch is `least` or more |
| `FeatureError.BadEdge` | These edges cannot be worked on together. Do the inner edges first, use one radius per corner, and see [features.md](features.md#edges). From an edit of a finished part, such as `move_feature`: a face beside it cannot follow, see [inspect.md](inspect.md#change-a-finished-part) |
| `FeatureError.Bulges` | A smooth loft or `sweep_between` swells, dips, or runs past its sections by `by` mm at the place it names. Add a section there, allow it with `bulge`, or for a sweep use `.Straight` or `.Eased` |
| `InsideOut` from `thicken` | The pieces of the plate do not fit together. Change its thickness a little, or thicken fewer faces at once |

## Surfaces, grids, frames and joints

| Message | What to do |
| --- | --- |
| `FreeformError.X` | A smooth surface folds, crosses itself or bends too tightly for its wall. The message names the place, and see [freeform.md](freeform.md#what-is-refused) |
| `DetailError.X` | A text, grip or texture does not fit on its face. See [surface-detail.md](surface-detail.md#what-is-refused) |
| `FrameError.X` | The message names the bar or the point by its number in the list, from 0. `PassesPoint` wants a bar in two pieces, `Apart` and `CutOff` a frame that hangs together or `apart: true`. See [features.md](features.md#frames-and-trusses) |
| `ImplicitError.Apart` | `blend` needs two solids that overlap or touch. Let them reach into each other |
| `ImplicitError.TooThin` | From `any_shell` and the calls like it, the hollow, an open face or what is left of a shrunk part is too narrow for the cells of the grid. Pass smaller ones, as in `cad.any_hollow(part, 7.0, cad.Tolerance.standard(), .Some(0.5))`, or a thinner wall |
| `ImplicitError.BadSampling` | The size of a cell is below 0.01 mm, above half of the wall for `any_shell` and the calls like it, or above a quarter of the radius for `blend` |
| `ImplicitError.Feature(X)` | The exact way failed with `FeatureError.X`, and a grid does not help. See the row of X. `Feature(NotFlat)` comes from `blend`: one of the faces that should stay free is curved. Name flat ones only |
| `ImplicitError.TooManySamples` | The grid gets too large. Pass larger cells, or work on a smaller piece. For `blend`, only cells near the seam count, but the box around it has a limit too. `any_shell` and the calls like it have already tried cells of half the wall, so make the wall thicker, or cut the part in pieces |
| `JointError.TooSmall`, `JointError.TooLarge` | The message names the size of the joint, and the least or most that works |
| `LapError.X` | A tongue along a wall does not fit there. The message names the place, and see [joints.md](joints.md#a-tongue-along-a-bent-wall) |
| `JointError.TooMuchStrain` | The snap fit would break. Make its beam longer or thinner, or let it grip less |
| `JointError.WrongForce` | A `snap_latch` that no finger opens, or that opens on its own. A longer arm takes less force, and a thicker one more. If the force is right for you, change `least_force` or `most_force` |
| `JointFault.FallsOut` | The pin of a hinge slides out again. Your own cut took the step, the end or the narrow hole of the last knuckle that holds it, or opened a knuckle to one side. See [joints.md](joints.md#box_hinge) |
| `JointFault.InPieces` | Your own cut left a half of the joint in two pieces, or your own part does not overlap it. What is loose holds nothing. Look at it with `solid.bodies()` |
| `JointFault.X` | The halves do not go together, move or hold, often because your own part is in the way. See [joints.md](joints.md#what-is-checked) |
| `SimplifyError.Unproven` | `with_fewer_triangles` could not prove that the surface stays within your allowed distance. Try another distance, or keep the solid as is |

## Checks

| Message | What to do |
| --- | --- |
| `FAIL bodies` | Solids that should be one do not overlap. Let them reach into each other |
| `FAIL body-gap`, `WARN first-layer` | Two bodies of a part that prints in one piece may stick together. The message gives both bodies, the gap, and the place. Move them apart there, or bevel their edges on the bed |
| `FAIL closed`, `FAIL crossing` | Surfaces touch along an edge, or a wall is thinner than the file can hold. The message gives the place |
| `FAIL contact` | The part stands on a point or an edge. Turn it with `print`. If it has to print that way, give it `supports: .Some(.Everywhere)` and `least_contact: 0.0` |
| `FAIL overlap`, `FAIL clearance` | Two parts interfere, or their gap does not match the required size. The message gives the place. Inspect it with `--zoom` |
| `FAIL side-gap` | The gap on one side is wrong, so the part does not sit in the middle. The message gives the side, the gap there and the place. Move the part by half the difference between two opposite sides: [models.md](models.md#fits) |
| `FAIL rests-on` | The part hangs in the air above the one it should lie on, or nothing is below it. The message gives how far it would drop. Move it down by that much, or make one of them longer: [models.md](models.md#fits) |
| `FAIL overlap ... body` | Two bodies of a part share material. Cut one out of the other, see [models.md](models.md#several-filaments) |
| `WARN body-width` | A wall, rib or stroke is hardly wider than a line of a 0.4 mm nozzle, so the slicer may leave it out without a message. Make it thicker, or the letters larger or bolder. For a thin wall that you want, set `least_width` to its width. When the narrow place belongs to something wider, the message says so, and by how much it sticks out: between two strokes of an engraving, a gap there may be fine. If it says that they could not be measured, the part may still be fine: look at thin walls and letters in the slicer |
| `FAIL movement` | Two parts meet while they move. The message has the angle or travel, the place and the depth. Move them apart there, or check the axis that you gave |
| `FAIL rest ... to climb` | The parts settle lower than modeled, and one hits an obstacle there. Reduce the gaps below it, lower what is in its way, or give it more room. The message reports how far each part sinks |
| `FAIL rest ... falls off` | Nothing is under a loose part. Name what keeps it with `holds` or `joins`, or the design lets it fall out |
| ``... are one because of a press fit or `joins`, and yet they move against each other`` | Give both parts the same moves. If they are meant to slip, name them with `touches` |
| `nothing is proven from ...` | Two parts slide along each other with almost no gap. Leave a gap, or name them with `touches` if they are modeled in contact |
| `FAIL movement ... They may touch in ..., but share more than that` | `touches` allows contact, not interference. Move or shorten what is in the way |
| `FAIL play ... until it meets` | Another part is in the way. The message has the distance, the part and the place. Make room there, name parts that go along in `with`, or those that come off first in `without` |
| `FAIL play ... and then it is free` | Nothing retains the part. Add a stop, or ask for `.Free` if it is meant to come out |
| `FAIL bed` | Turn the part with `print`, make it smaller, or cut it with `split`. A bed of another size goes into the printer profile |
| `WARN overhang` | A place that may need supports. What surely prints does not warn: a ledge up to 0.6 mm, or 1 mm where it is short, as in engraved letters, a level bridge up to 20 mm, and a level round hole up to 8 mm, also a countersunk one. A longer ledge of up to 1 mm mostly prints too. For all others, turn the part with `print`, slope the place by 45 degrees, or ask for `supports`: [recipes.md](recipes.md#is-this-overhang-fine) |
| `FAIL overhang-reach` | An overhang reaches farther from the walls that carry it than your `most_reach`. The message gives the place. Put a wall or a rib below it, slope it by 45 degrees, turn the part with `print`, or allow more if your printer can: [recipes.md](recipes.md#is-this-overhang-fine) |
| `WARN mid-air` | A point or an edge starts in the air, with nothing below it. Give it a flat or a slope that something holds, or supports: [recipes.md](recipes.md#what-to-do-about-mid-air) |
| `WARN foot` | The part may come loose or fall over while it prints. The message says whether it is too tall for its foot, or leans out: [recipes.md](recipes.md#a-tall-part-on-a-small-foot), [models.md](models.md#supports-and-a-brim) |
| `WARN plate-gap` | Two parts lie too close on a plate that you chose with `plate` or `spot`. Move one, or leave the places to the layout: [models.md](models.md#parts) |
| `FAIL fill`, `FAIL slide` | The pieces of a `split` part do not add up, or a dovetail cannot slide in, often because a joint meets a hole or an edge. Move the cut or the joints: [models.md](models.md#parts-larger-than-the-bed) |
| `WARN hollows` | A sealed cavity, often a cut that does not reach the outside. The message gives its size and place |

## Commands and tests

| Message | What to do |
| --- | --- |
| `the model needs this file, and it does not exist` | `folder` in `impl kit.Model` is relative to where the program runs, which is the folder of your designs. So it is `"bitstand"` there |
| `... is not handled here`, or `propagate it with expr? (adding fails { ... } to the signature)` | Add the error that it names, such as `cad.FeatureError`, after `fails` in both your function and `build` |
| `try wraps exactly one failure` | The call can fail in more than one way. Catch the errors by name, as in [models.md](models.md#steps-that-fail) |
| `the program root needs std.tasks.Tasks, which no layer provides` | Wrap what `main` does: `provide { std.tasks.PoolTasks } { ... }` |
| `this call needs kit.Builder` | Name your layer beside `std.tasks.PoolTasks`: `provide { std.tasks.PoolTasks, Build }` |
| `package models/.../package.blood: ... matched no files` | A folder with a `package.blood` but no other `.blood` file stops every build in the workspace, also of other models. Write its `main.blood`, or delete the folder |
| `source was superseded by a newer owner` | Two Blood commands used one cache at the same time, and the older one gave up. Nothing is wrong with your program: run it again. The commands of `bloodcad.sh` wait for each other instead. When you call `blood` yourself, run one at a time, or give each a cache of its own with `--db FOLDER` |
| `its files have or had ..., and this version lists ...` | You renamed, removed or moved a part. An OrcaSlicer project that loads these files again would mix them up. If no project uses them yet, add `--fresh`. Otherwise keep the names and the order, and put new parts last |
| `... changed while this ran` | Somebody saved the design, `printer.json` or the file of sizes during `ready`, so the tests and the files may come from different versions. Run it again |
| `The plate has nothing to slice` from OrcaSlicer's own command line | An STL file around the origin with `--arrange 0`: [orcaslicer.md](orcaslicer.md#from-the-command-line) |
| `check` ends at your time limit, or takes minutes | Threads, fields and movements are slow in a dev build. Build with `--release`, which checks them many times faster: [models.md](models.md#dev-or-release) |
| `returned error unknown (tag N)` in a test | A `?` in the test failed. [models.md](models.md#test) says how to see with what |
| `rejected type_mismatch: build` | `build` must take `chosen: kit.Chosen, printer: kit.Printer`, and its `fails` clause can only include errors listed by `blood show kit.Builder` |

## A fault with a place

To see it, mark the place: `./bloodcad.sh view part.stl --point 10,0,5 --zoom 10,0,5,8 -o out/place.png`.
