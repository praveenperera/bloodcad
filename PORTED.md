# What of the kernel is ported

This table is for people who port the rest of the kernel, and for people who compare results of the two engines. It says
for each file of the Blood package `cad` which module of `crates/kernel/src` holds it, and in what it differs. Whoever ports
a function changes its row in the same commit.

Eight areas have tables of their own: [choosing, measuring and features](PORTED-topology.md), [rounds, shells, sweeps, springs
and threads](PORTED-curves.md), [fields, lattices and free-form surfaces](PORTED-fields.md), [files of other
programs](PORTED-files.md), [surface detail](PORTED-detail.md), [assemblies, gears, joints and
motion](PORTED-mechanisms.md), [pictures](PORTED-pictures.md), and [options of parts](PORTED-kit.md).

- **Ported**: every function that something ported needs is there, with the same method, constants and order of steps.
  What is missing of such a file stands in its row
- **Changed**: ported, but different on purpose. The row says what and why
- **Not yet**: nothing decided against it, it only has no Rust code

## Comparing results

- Rust takes sine, cosine and all other functions of angles from the `libm` crate, so that a part is the same on every
  computer. They are in the crate `trig`, for the kernel and the units alike, and `clippy.toml` refuses those of the standard
  library, whose last bit depends on the system. Blood has formulas of its own. Results of Blood differ from those of Rust in the last digit for some inputs,
  unless Blood is built with the same formulas. Compare bit by bit only with such a build
- The last digit can decide which triangles are looked at. In a cut into a rod of 2000 corners, Blood compares 44,813 pairs
  of triangles with its own formulas and 76,557 with those of `libm`. Rust compares 76,557

## Differences that go through all files

- Points, triangles, corners and faces are counted by types of their own instead of `u64`, and tables take only their own
  type. States that Blood tells apart by a flag or a number are enums
- `ShapeError` has a kind and, where there is one, a place. It also takes in the kinds of `DrawingError` that the kernel
  uses, so a function has one type of error for both
- Fields are private. Nothing outside of the kernel can change a mesh or a solid after it was checked
- Work asks a `Budget` whether it may go on (`budget.rs`). Blood has no such limit. Without a budget nothing changes.
  Every loop counts its steps whose length depends on the shape, unless it goes over the shape only once. What makes a solid
  counts the triangles before it makes room for them. A function that can fail by the budget alone returns `Limit`, so
  measurements such as `gap_to`, `self_crossing` and `bodies` can end too. `stress stops` says how soon long work ends
- Long work goes on several threads (`threads.rs`), with the same results on any number of them. Blood uses one

## Files with Rust code

| Blood file | Rust module | State |
| --- | --- | --- |
| `affine` | `affine.rs` | Ported |
| `boolean` | `boolean.rs`, `boolean/seams.rs`, `boolean/which.rs`, `clip.rs` (`settle_joins`) | Changed: the two solids are told apart by a type instead of flags, and the budget is asked between tries and every 4096 triangles. A Boolean cleans a draft in place, and walks only around points beside new triangles instead of around all. A wall or floor thinner than 0.00002 mm that a Boolean would leave opens, as no file can hold it. Blood keeps such a floor. `BOTH_WAYS` left out: a test compares the results with and without shortcuts from outside. `union_of_pieces` not yet |
| `boolean_clean` | `boolean/clean.rs`, `boolean/clean/{merge,crumbs,untangle}.rs` | Ported |
| `boolean_cross` | `boolean/cross.rs` | Ported |
| `boolean_flatten` | `boolean/clean/{flatten,outline}.rs` | Ported |
| `boolean_near` | `boolean/cutout.rs`, `boolean/assembly.rs` | Ported |
| `bounds` | `bounds.rs` | Ported |
| `clip` | `clip.rs` | Ported |
| `clip_ears` | `clip/ears.rs` | Ported |
| `clip_holes` | `clip/holes.rs` | Ported |
| `curve` | `curve.rs`, `curve/nearest.rs` | Ported |
| `curve_bounds` | `bounds.rs` (`Bounds2`) | Ported. `outside_point` not yet, nothing uses it so far |
| `curve_meet` | `curve/meet.rs` | Ported |
| `drawing` | `drawing.rs`, `drawing/gather.rs`, `path/corner.rs` | Ported. `fillet` and `chamfer` are one step, `cut_corners` |
| `drawing_error` | `error.rs` | Changed: part of `ShapeError`, see above. |
| `drawing_mix` | `drawing/mix.rs`, `drawing/mix/*`, `path/tidy.rs`, `side.rs` | Changed: what rounding leaves between any two drawings of a list is dropped, as after one step after the other. Blood keeps such a strip, up to 0.000035 mm wide, when neither is the first of the list. `join_all` of one and `cut_all` by none give the drawing back |
| `drawing_offset` | `drawing/offset.rs` | Changed: a curve that is almost straight becomes lines in `as_arcs`, as short as the fit asks for. Blood takes arcs whose centers are out of reach, and refuses the drawing. So `offset` and `thin_parts` work there too |
| `drawing_sort` | `drawing/sort.rs` | Ported |
| `drawing_thin` | `drawing/thin.rs` | Ported |
| `drawing_widths` | `drawing/widths.rs` | Ported |
| `error` | `error.rs` | Changed, see above. `EdgeTooLarge` is `TooLarge` of `SweepError` |
| `exact` | `exact.rs` | Ported. A sign is an enum instead of a number. What is smaller than 2^-305 counts as zero there, where Blood loses the last bits of a product and can get the sign wrong |
| `faces` | `faces.rs` | Ported. `without_seams` not yet |
| `feature_join` | `boolean/many.rs`, `section.rs` | `join_all`, `cut_all` and `Solid.section`, which gives nothing in place of `Missed`. The rest is in [PORTED-topology.md](PORTED-topology.md) |
| `fit` | `nearest.rs`, `gap.rs` | Ported. `interference` is in `interference.rs`, see [PORTED-mechanisms.md](PORTED-mechanisms.md). Changed on purpose: the least distance goes down the search trees of both solids at once, and `gap_to` answers without an intersection where only the gap is wanted. The numbers are the same |
| `fold` | `fold.rs`, `fold/{place,sides,spot,wall}.rs`, `facet.rs` | Ported |
| `fold_near` | `boolean/thin.rs`, `in_file.rs` | Ported |
| `font`, `font_cff`, `font_kerning`, `font_outline` | `font.rs`, `font/*` | Ported |
| `import` | `solid/bodies.rs`, `mesh.rs`, `in_file.rs` | Ported, see [PORTED-files.md](PORTED-files.md). Changed: all bodies are taken apart in one pass, not one after the other |
| `math` | `vector.rs`, the crate `trig` | Changed: functions of angles come from `libm`, see above |
| `mesh` | `mesh.rs` | Ported |
| `motion_play`, `motion_search` | `slide.rs`, `slide/{contact,thin,touch}.rs` | Changed: only a straight slide against one other solid. Blood compares the two every 0.2 mm once they touch, and says that a part slides through a wall that is thinner than that. Here each such wall gets a look of its own. Turns, several neighbors and drives of several parts not yet. A slide has no turn, so what the search adds for one is left out, which changes no number |
| `path` | `path.rs`, `path/tidy.rs` | Changed: a curve gets into a path or loop only with all of its numbers within 1,000,000 mm, also the center of an arc. An arc through points that lie almost on one line is refused as straight. Blood makes such an arc, with its middle off by as much as its height, and then refuses it in `Loop.from_curves` |
| `path_corner` | `path/corner.rs` | Ported |
| `path_pen` | `path/pen.rs` | Ported. Left out: steps relative to the pen, such as `h_line`, `v_sagitta_arc`, `half_ellipse` and `tangent_arc`. They only add the place of the pen and call a form that is there |
| `path_shapes` | `path/shapes.rs`, `affine.rs` (`Affine2`) | Ported. `Curve.line` and `Curve.bezier` left out: write the enum. `Curve.arc_through`, `tangent_arc`, `offset` and `placed` not yet. New: `Loop::regular`, which stands on a flat side and measures from flat to flat |
| `path_spline` | `path/spline.rs` | Ported |
| `plane` | `plane.rs` | Ported. `Plane::facing` of the SDK turns a drawing in another way: its y goes up, and its x to the right on a level plane. In Blood a drawing for a lid lies a quarter off the ground, and no check sees that |
| `primitive` | `primitive.rs` | Ported. An ellipsoid without an end is out of reach, and not too fine as in Blood. `box` is called `block`, since `box` is a reserved word |
| `printing` | `printing.rs`, `printing/{places,bed,grid}.rs`, `solid/bodies.rs`, `nearest.rs` | Changed: angles and layers are types that only hold good values, so a search cannot refuse them. `support_volume` takes a piece of a face with one level below it whole, which is exact there. `print_problems` and `overhanging_faces` not yet |
| `printing_air` | `printing/air.rs` | Ported |
| `printing_crossing` | `tangle/line.rs` | Ported |
| `printing_direction` | `printing/directions.rs`, `printing/directions/{better,choice,sides,steadiness,words}.rs` | Changed: the present way is kept beside the list, so it is never missing. The turn on the bed is part of `BedFit`. A part with no body on the bed has a margin of minus infinity and leans by -90 degrees, where Blood says plus infinity. Numbers without sense are refused as `BadNumber`. New: `better_print_direction` answers in a small part of the time whether another way is clearly better, from an estimate of the support |
| `printing_overhang` | `printing/{grid,places,sets}.rs` | Ported |
| `printing_reach` | `printing/{reach,bridges}.rs` | Ported |
| `printing_unaided` | `printing/unaided.rs` | Ported |
| `printing_walls` | `walls.rs`, `walls/across.rs`, `walls/floor.rs` | Ported. A `Taper` proves its angle once, so the measurements themselves cannot fail |
| `placement` | `placement.rs` | Ported |
| `profile` | `profile.rs` | Ported |
| `region` | `region.rs` | Ported |
| `sketch_sheet` | `sheet.rs`, `sheet/{punch,drafted}.rs` | Ported, `Sheet.wires` and `Solid.sheet` in `sheet/wires.rs` |
| `solid` | `solid.rs`, `solid/shells.rs` | Ported |
| `solid_seal` | `solid.rs` (`Rest`) | Changed: a plain mark instead of a digest. In Blood anyone can write into a solid, so it has to notice that. In Rust nobody can |
| `stl` | `file_mesh.rs`, `in_file.rs` | Binary STL with all its checks ported. Text STL, reading, part names and units not yet |
| `surface` | `surface.rs` | Ported. `is_unchanged` not yet |
| `sweep` | `sweep.rs`, `sweep/{revolve,prism,walls}.rs` | Ported. A folded sweep now says where |
| `sweep_loft` | `sweep/{shaped,smooth}.rs` | Ported, see [PORTED-curves.md](PORTED-curves.md) |
| `sweep_proof` | `sound.rs` | Ported. `Solid.is_sound` left out: whoever makes a solid proves it, and the proof says where it fails |
| `sweep_rings` | `sweep/rings.rs`, `sweep/rings/meeting.rs` | Ported |
| `tangle` | `tangle.rs`, `facet.rs` | Ported. `crossing_sides` not yet |
| `text`, `text_fill`, `text_heights` | `text.rs`, `text/*` | Ported. A text follows a line or a circle (`bend`), as in Blood |
| `tolerance` | `tolerance.rs` | Ported |
| `tree` | `tree.rs` | Changed: the row of boxes parts where its curve goes on to the next large cell, and not always in the middle. Boxes that lie apart come into different nodes, and a search finds the same |
| `widest_ball` | `ball.rs`, `ball/over.rs` | Ported. New: `ball_over` proves that no ball is wider than a limit. The check of a press fit asks it, as twelve places on each triangle miss half of the depth below a part that lies askew |

`budget.rs`, `ids.rs`, `side.rs` and `threads.rs` have no file of their own in Blood. `package.blood` only
describes the package, which `Cargo.toml` does here.

## Files without Rust code

Other files that are ported stand in the tables of [curves](PORTED-curves.md), [surface detail](PORTED-detail.md),
[fields and free surfaces](PORTED-fields.md), [files](PORTED-files.md), [mechanisms](PORTED-mechanisms.md) and
[measuring and features](PORTED-topology.md). `feature_find` and `feature_pockets` are in `features/find.rs` and
`features/pockets.rs`, `feature_error` is an error of each area, `round_faces` is in `surface/beside.rs` and `edge.rs`, and
`show` is `Display` here.

These files have no Rust code yet. They stand by what they are for.

| For | Blood files |
| --- | --- |
| Joints | `joint`, `joint_ball`, `joint_bayonet`, `joint_box_hinge`, `joint_hinge`, `joint_hinge_pin`, `joint_latch`, `joint_latch_change`, `joint_lid`, `joint_pocket`, `joint_slide`, `joint_snap`, `joint_tongue` |

## What a part is told

These files of the package `kit` say how a part prints and what it is made of. Their Rust code is in `crates/feruscad/src`.

| Blood file | Rust module | State |
| --- | --- | --- |
| `bed` | `part/bed.rs` | Changed: the bodies are looked through one by one and are not joined for it, so a name that is another face in another body is refused. The fault points at the lowest place. For a split part each piece is checked as in Blood, and the turn comes from the whole, so all pieces turn alike |
| `filament` (a body without one) | `part.rs` (`Body::new`, `Part::with_filament`) | Changed: a filament for a part whose bodies all have their own is taken and does nothing. Blood refuses it |
| `filament` (`Body.painted`), `print/project` (`Body.painted`) | `part/paint.rs`, `print/paint.rs` | Changed: colors and filaments are compared where the body is made and not when it goes into a part, and a body that shows one color is a plain one. Under a relief, a filament whose faces are all gone goes with them, as there |
| `split` (`prints`) | `part.rs` (`Part::with_prints`), `split/prints.rs` | Changed: more turns than pieces are refused. Blood leaves the rest out without a word |

## How two parts fit

What a design asks about two of its parts is in the package `kit`, and here in `require.rs` and `checks/fits.rs` of the crate `feruscad`.

| Blood | Rust | State |
| --- | --- | --- |
| `kit/sides`, `Sides` of `kit/design` | `Sides`, `PartFit::on_sides`, `checks/fits/sides.rs` | Changed: a side that nothing is proven about is `not_clear` instead of failed. Both do not pass. A part that is cut into pieces has a `side-gap` that is `not_supported` |
| `PartName.body_at`, `Design.misnamed` of `kit/movement` | `FitSide`, `Part::body_at` in `require/side.rs`, `checks/fits/bodies.rs` | Changed: the point is looked up where it is written, and again by the design. A press fit takes only parts, so one between bodies cannot be written down. When rounding in a file moves the point out of the body, the answer is `not_clear`. An answer has the names of the parts, and tells the bodies in its text |
| `Split.pieces`, `Split.pins` of `kit/split` | `PartItem`, `Part::piece` and `Part::pin` in `item.rs` | Changed: a piece has a number that counts from 1, as in its name, and not a name in a list, since the cut waits for the printer of the design. A number that is too large fails in the report, with the count. A fit with all of a split part is `not_supported` |
| `Fit.Gap` below zero, of `kit/printer` | `PartFit::press_by`, `checks/fits/pressed.rs` | Changed: a class and an overlap are two calls, so a clearance has no number below zero. An overlap that is not larger than what it may be off is refused, as Blood passes parts 0.01 mm apart when it asks for an overlap of 0.01 mm. In a round hole the overlap is the one after printing, also when the model has a small gap, which Blood refuses unless the gap is larger than what it may be off. A model without any gap there is a press fit in both. That no place is deeper than the limit is proven, where Blood may find only half of the depth below a part that leans. When what two parts share cannot be computed, the answer is `not_clear`, where Blood takes them for 0 mm |
| `hole` with `.Press` of `kit/design` and `kit/split_joint` | `PartFit::press` with `in_round_hole`, `PinTool::presses` in `split/pins.rs` | Changed: the answer also says what the allowance leaves in the model, such as a gap. A hole that prints too wide takes a deeper overlap in the model, which Blood refuses for a printer that needs none |
| `Slots.with` of `kit/filament` | `Design::new` | Same: a slot that stands for two filaments is refused with both parts, names and colors |
| `Design.rests_on`, `RestOptions` of `kit/rests_on` | `PartFit::rests_on_with`, `RestOptions`, `checks/fits/rest.rs` | Same. A way that is not proven is `not_clear` instead of failed |

## A fault of Blood that Rust does not have

`Sheet.extrude`, `extrude_by` and `revolve` of Blood can return bodies that cross each other. It takes a drawing with two
profiles that are closer together than the tolerance, such as a disk in a ring with a gap of 0.003 mm. The check of the
drawing uses more facets until the profiles stay apart, but each profile is then swept with facets of its own, and turned in
steps of its own. Here all profiles get the facets that the check found, and turn in the same steps. Drawings with one
profile, and with several that lie farther apart, give the same prisms as before. A turn of several profiles can have more
steps for those near the axis.
