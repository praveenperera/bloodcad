# What of the kernel is ported

This table is for people who port the rest of the kernel, and for people who compare results of the two engines. It says
for each file of the Blood package `cad` which module of `crates/kernel/src` holds it, and in what it differs. Whoever ports
a function changes its row in the same commit.

Five areas have tables of their own: [choosing, measuring and features](PORTED-topology.md), [fields, lattices and free-form
surfaces](PORTED-fields.md), [files of other programs](PORTED-files.md), [surface detail](PORTED-detail.md), and
[assemblies, gears, joints and motion](PORTED-mechanisms.md).

- **Ported**: every function that something ported needs is there, with the same method, constants and order of steps.
  What is missing of such a file stands in its row
- **Changed**: ported, but different on purpose. The row says what and why
- **Not yet**: nothing decided against it, it only has no Rust code

## Comparing results

- Rust takes sine, cosine and all other functions of angles from the `libm` crate, so that a part is the same on every
  computer. Blood has formulas of its own. Results of Blood differ from those of Rust in the last digit for some inputs,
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
| `boolean` | `boolean.rs`, `boolean/seams.rs`, `boolean/which.rs`, `clip.rs` (`settle_joins`) | Changed: the two solids are told apart by a type instead of flags, and the budget is asked between tries and every 4096 triangles. A Boolean cleans a draft in place, and walks only around points beside new triangles instead of around all. `BOTH_WAYS` left out: a test compares the results with and without shortcuts from outside. `union_of_pieces` not yet |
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
| `drawing_mix` | `drawing/mix.rs`, `drawing/mix/*`, `path/tidy.rs`, `side.rs` | Ported |
| `drawing_offset` | `drawing/offset.rs` | Changed: a curve that is almost straight becomes lines in `as_arcs`, as short as the fit asks for. Blood takes arcs whose centers are out of reach, and refuses the drawing. So `offset` and `thin_parts` work there too |
| `drawing_sort` | `drawing/sort.rs` | Ported |
| `drawing_thin` | `drawing/thin.rs` | Ported |
| `drawing_widths` | `drawing/widths.rs` | Ported |
| `error` | `error.rs` | Changed, see above. `EdgeTooLarge` not yet, it comes with bevels |
| `exact` | `exact.rs` | Ported. A sign is an enum instead of a number |
| `faces` | `faces.rs` | Ported. `without_seams` not yet |
| `feature_join` | `boolean/many.rs`, `section.rs` | `join_all`, `cut_all` and `Solid.section`, which gives nothing in place of `Missed`. `boolean_steps`, `check_boolean`, `halved` and `split_by` not yet |
| `fit` | `nearest.rs`, `gap.rs` | Ported. `interference` is in `interference.rs`, see [PORTED-mechanisms.md](PORTED-mechanisms.md). Changed on purpose: the least distance goes down the search trees of both solids at once, and `gap_to` answers without an intersection where only the gap is wanted. The numbers are the same |
| `fold` | `fold.rs`, `fold/{place,sides,spot,wall}.rs`, `facet.rs` | Ported |
| `fold_near` | `boolean/thin.rs`, `in_file.rs` | Ported |
| `font`, `font_cff`, `font_kerning`, `font_outline` | `font.rs`, `font/*` | Ported |
| `import` | `solid/bodies.rs`, `mesh.rs`, `in_file.rs` | Ported, see [PORTED-files.md](PORTED-files.md). Changed: all bodies are taken apart in one pass, not one after the other |
| `math` | `vector.rs`, `trig.rs` | Changed: functions of angles come from `libm`, see above |
| `mesh` | `mesh.rs` | Ported |
| `motion_play`, `motion_search` | `slide.rs`, `slide/{contact,thin,touch}.rs` | Changed: only a straight slide against one other solid. Blood compares the two every 0.2 mm once they touch, and says that a part slides through a wall that is thinner than that. Here each such wall gets a look of its own. Turns, several neighbors and drives of several parts not yet. A slide has no turn, so what the search adds for one is left out, which changes no number |
| `path` | `path.rs`, `path/tidy.rs` | Changed: a curve gets into a path or loop only with all of its numbers within 1,000,000 mm, also the center of an arc. An arc through points that lie almost on one line is refused as straight. Blood makes such an arc, with its middle off by as much as its height, and then refuses it in `Loop.from_curves` |
| `path_corner` | `path/corner.rs` | Ported |
| `path_pen` | `path/pen.rs` | Ported. Left out: steps relative to the pen, such as `h_line`, `v_sagitta_arc`, `half_ellipse` and `tangent_arc`. They only add the place of the pen and call a form that is there |
| `path_shapes` | `path/shapes.rs`, `affine.rs` (`Affine2`) | Ported. `Curve.line` and `Curve.bezier` left out: write the enum. `Curve.arc_through`, `tangent_arc`, `offset` and `placed` not yet |
| `path_spline` | `path/spline.rs` | Ported |
| `plane` | `plane.rs` | Ported. `Plane::facing` of the SDK turns a drawing in another way: its y goes up, and its x to the right on a level plane. In Blood a drawing for a lid lies a quarter off the ground, and no check sees that |
| `primitive` | `primitive.rs` | Ported. An ellipsoid without an end is out of reach, and not too fine as in Blood. `box` is called `block`, since `box` is a reserved word |
| `printing` | `printing.rs`, `printing/{places,bed}.rs`, `solid/bodies.rs`, `nearest.rs` | Changed: angles and layers are types that only hold good values, so a search cannot refuse them. `print_problems`, `support_volume` and `overhanging_faces` not yet |
| `printing_air` | `printing/air.rs` | Ported |
| `printing_crossing` | `tangle/line.rs` | Ported |
| `printing_overhang` | `printing/{grid,places,sets}.rs` | Ported |
| `printing_reach` | `printing/{reach,bridges}.rs` | Ported |
| `printing_unaided` | `printing/unaided.rs` | Ported |
| `printing_walls` | `walls.rs`, `walls/across.rs`, `walls/floor.rs` | Ported. A `Taper` proves its angle once, so the measurements themselves cannot fail |
| `placement` | `placement.rs` | Ported |
| `profile` | `profile.rs` | Ported |
| `region` | `region.rs` | Ported |
| `sketch_sheet` | `sheet.rs` | Ported. `Sheet.wires`, `Solid.punch` and `Solid.sheet` not yet |
| `solid` | `solid.rs`, `solid/shells.rs` | Ported |
| `solid_seal` | `solid.rs` (`Rest`) | Changed: a plain mark instead of a digest. In Blood anyone can write into a solid, so it has to notice that. In Rust nobody can |
| `stl` | `file_mesh.rs`, `in_file.rs` | Binary STL with all its checks ported. Text STL, reading, part names and units not yet |
| `surface` | `surface.rs` | Ported. `is_unchanged` not yet |
| `sweep` | `sweep.rs`, `sweep/{revolve,walls}.rs` | Ported. `extrude_beveled` not yet. A folded sweep now says where |
| `sweep_loft` | `sweep/rings.rs` | Only the steps of a straight wall that `loft` uses. `loft_shaped` and smooth walls not yet |
| `sweep_proof` | `sound.rs` | Only what proves the result of a Boolean once more. What asks about any solid, or a part of one, not yet |
| `sweep_rings` | `sweep/rings.rs` | What `loft` needs is ported. `split_joined_sides`, `ring_cut`, `even_at_seam`, `shift_of_cut` and `facets_split` not yet, they come with `loft_shaped` |
| `tangle` | `tangle.rs`, `facet.rs` | Ported. `crossing_sides` not yet |
| `text`, `text_fill`, `text_heights` | `text.rs`, `text/*` | Ported. Text around a cone or along a path not yet |
| `tolerance` | `tolerance.rs` | Ported |
| `tree` | `tree.rs` | Changed: the row of boxes parts where its curve goes on to the next large cell, and not always in the middle. Boxes that lie apart come into different nodes, and a search finds the same |
| `widest_ball` | `ball.rs` | Ported |

`budget.rs`, `ids.rs`, `side.rs` and `threads.rs` have no file of their own in Blood. `package.blood` only
describes the package, which `Cargo.toml` does here.

## Files without Rust code

None of these is started. They stand by what they are for.

| For | Blood files |
| --- | --- |
| Curves and paths | `curve_function`, `curve_space`, `path_noisy`, `path_text` |
| Sketches with rules, lofts and leaning walls | `loft_bulge`, `sketch`, `sketch_draft`, `sketch_loft`, `sketch_nest`, `sketch_round`, `sketch_shadow`, `sketch_walls`, `sketch_wire` |
| Sweeps | `sweep_bends`, `sweep_extrude`, `sweep_frames`, `sweep_laws`, `sweep_match`, `sweep_path`, `sweep_pipe`, `sweep_spring`, `sweep_stations`, `sweep_until`, `sweep_wall` |
| Rounded and beveled edges | `edge`, `edge_blend`, `edge_build`, `edge_corner`, `edge_miter`, `edge_refusal`, `edge_remake`, `edge_roll`, `edge_room`, `edge_tool`, `edge_walk`, `round_faces`, `unround` |
| Shells, offsets and drafts | `any_shell`, `draft`, `offset`, `offset_even`, `offset_layer`, `offset_proof`, `offset_slab`, `offset_solve`, `offset_strip`, `offset_tip`, `shell`, `wall_error`, `wall_reach` |
| Features of a part | `drag`, `feature`, `feature_drill`, `feature_edges`, `feature_edit`, `feature_error`, `feature_find`, `feature_pick`, `feature_pockets`, `feature_remove`, `feature_roof`, `frame`, `hull`, `lap`, `pattern`, `stretch`, `thread` |
| Surface detail | `detail_free`, `detail_places`. The rest is in [PORTED-detail.md](PORTED-detail.md) |
| Free surfaces | `freeform`, `freeform_controls`, `freeform_error`, `freeform_fold`, `freeform_loft`, `freeform_loft_guide`, `freeform_loft_ring`, `freeform_near`, `freeform_patch`, `freeform_plate`, `freeform_sheet`, `freeform_solid`, `freeform_sweep`, `freeform_web` |
| Exact bodies of CAD programs | `trimmed`, `trimmed_curve`, `trimmed_roll`, `trimmed_sew`, `trimmed_sheet`, `trimmed_spline`, `trimmed_swept` |
| Gears | `gear`, `gear_bevel`, `gear_drive`, `gear_in_place`, `gear_planetary`, `gear_profile`, `gear_rack`, `gear_ring`, `gear_root`, `gear_solid`, `gear_wall`, `gear_worm`, `geneva` |
| Joints | `joint`, `joint_ball`, `joint_bayonet`, `joint_box_hinge`, `joint_hinge`, `joint_hinge_pin`, `joint_latch`, `joint_latch_change`, `joint_lid`, `joint_pocket`, `joint_slide`, `joint_snap`, `joint_tongue` |
| Motion | `motion`, `motion_drop`, `motion_looks`, `motion_path`, `motion_rest` |
| Measuring and printing | `printing_direction` |
| Repair, and surfaces found in files | `heal`, `heal_edge`, `repair`, `repair_cut`, `repair_doubt`, `repair_flaps`, `repair_holes`, `shapes`, `shapes_faces`, `shapes_family`, `shapes_fit`, `shapes_grow`, `shapes_net`, `shapes_proof`, `shapes_rolled`, `shapes_scatter`, `shapes_snap`, `simplify`, `simplify_ground`, `simplify_proof`, `simplify_thin` |
| Files, colors and messages | `color`, `dxf`, `glb`, `glb_scene`, `import_outline`, `obj`, `show` |

## A fault of Blood that Rust does not have

`Sheet.extrude`, `extrude_by` and `revolve` of Blood can return bodies that cross each other. It takes a drawing with two
profiles that are closer together than the tolerance, such as a disk in a ring with a gap of 0.003 mm. The check of the
drawing uses more facets until the profiles stay apart, but each profile is then swept with facets of its own, and turned in
steps of its own. Here all profiles get the facets that the check found, and turn in the same steps. Drawings with one
profile, and with several that lie farther apart, give the same prisms as before. A turn of several profiles can have more
steps for those near the axis.
