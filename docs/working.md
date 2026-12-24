# How to work on a part

## Before you write

1. **Write down the sizes first.** Each number in the request becomes a dimension
   with a range. Choose what is missing, and tell the person what you chose. Decide
   where the origin is.
2. **Choose which side lies on the bed.** Parts split most easily between layers. Orient the
   part so the load runs along the layers: a hook prints lying on its side, not
   standing. Weigh that against the supports that orientation needs. If the request does not
   decide it, tell the person which side you chose and why.
3. **Look up calls, do not guess them.** This prints a call with all its options, or the calls and sections about a task. It compiles
   nothing, so it also works while a design has errors:

   ```sh
   ./bloodcad.sh guide cad.shell cad.Loop.polysides
   ./bloodcad.sh guide snap fit
   ```

## While you build

4. **Build in small steps.** Get the main body through `check`, then add one feature
   at a time so any refusal points directly to the feature that caused it.
5. **Compare the numbers.** `check` prints the size, volume, and thinnest wall of
   each part. Work out all three by hand, at least roughly. A volume that is off by the
   size of a hole means the hole is missing. A 90 mm circle may report as 89.9956 mm
   and sit 0.002 mm off center because its flat facets miss the outermost points. Flat sides or grooves around a part make
   the outer size smaller than the starting circle.

   A test at the end of `main.blood` locks in what matters. `made.solid("stand")?` returns a whole part to measure, and
   `kit.faults` lists what is wrong with a set of sizes when testing values that should be refused:

   ```blood
   test "no wall is thinner than the space around a hole" {
       provide { std.tasks.PoolTasks, Build } {
           let stand = kit.make<Sizes>(["space=1.2"])?.parts()[0].clone()
           assert stand.wall is .Some(wall) && (wall.size - 1.2).abs() < 0.02
           assert dbg(kit.faults<Sizes>(["bits=13"])).len() == 1
       }
   }
   ```

   ```sh
   ./bloodcad.sh test bitstand
   ```

   When a test fails, this runs it once more in a dev build, the only one in which `dbg` prints. `check` makes such a build
   by itself when the design has a `dbg(...)`.

   [models.md](models.md#test) says how to test more sizes, and how to see the error behind `returned error unknown`.

   To compare the finished files with the request in numbers, write each fact of the request as one line of text.
   `build/check facts bitstand/print facts.txt` measures them all at once, without a program of your own: [facts.md](facts.md).

## Look at it, and try other sizes

6. **Look at the pictures.** `ready` writes them, here into `bitstand/print/pictures/`. `overview.png` has everything in one: the finished
   object and each part, from above, from below and cut open. Look at that one, and check each requested feature: is it there, on the right side, the right way up, and open where it should be?
   The default cut goes through the middle and may run along a wall; if so, render one
   through the feature:

   ```sh
   ./bloodcad.sh view bitstand/print/parts/stand.stl --cut z=10 -o out/stand.png
   ```

7. **Try the ends of the ranges.** `./bloodcad.sh check bitstand --ends` checks every dimension at its smallest and its largest
   value, alone and in pairs, in a single command. `ready` does it too, unless you add `--no-ends` to save time. Do not run `check` for each of them, and do not write a test for it.
   For each `FAIL`, repair the model, make the range smaller, or refuse the size with `kit.bad_combination`.
   Three or more sizes that matter together need a [file with variants](models.md#the-ends-of-the-ranges).
   The facts of a request belong to the sizes of the request, so `--ends` does not measure them:
   [facts.md](facts.md#facts-and-other-sizes).
8. **Answer the warnings** that `ready` prints. An overhang warning names a place that may need supports.
   Does it print without, or can the part lie another way? See
   [the usual cases](recipes.md#is-this-overhang-fine). If a part needs supports, give it
   `supports: .Some(.Everywhere)`, and if it is tall on a small foot, `brim: .Some(.Width(5.0))`. The 3MF file then turns
   them on for that part, so the person has nothing to set:
   [models.md](models.md#supports-and-a-brim). A project that they saved in OrcaSlicer before keeps its own settings, also after a
   reload. Tell them to switch supports or the brim on there, or to open the new file as a new project.

## What OrcaSlicer says

9. **Read what OrcaSlicer says.** `ready` opens and slices the file in the real one, in Docker and without a window. Its first
   run on a computer downloads about 500 MB, so do not skip it because of that. Without Docker, `--no-slicer` leaves
   this step out, and the files stay in `out/bitstand/`: tell the person that nobody has sliced them.
   Three lines of it need care:

   - `FAIL … is left out by filament 1`: the slicer prints nothing where the part has material. The cause is
     nearly always a wall, rib or stroke that is too thin, or a sheet of a single layer. Supports do not help. Make it thicker.
   - `note … has a sliver narrower than a line, which is not printed, in a single layer`: the tip of a sloped or round face that
     ends between two layers. The layers above and below have it, so nobody will see it.
   - `FAIL supports`, `… would print in the air`: every layer gets printed, but a part of it in the air.
     Turn the part with `print`, give the place a slope of 45 degrees, or ask for supports with
     `supports: .Some(.Everywhere)`. A note then says how much plastic they take. If you are sure that it prints well
     without them, state that with the farthest that it may hang out, in mm: `supports: .Some(.Off), most_reach: .Some(5.0)`.
     When this step passes, a part may still need supports, so go by `overhang` and `mid-air` from step 8 too.

## What costs the most tries

- A cutting tool must stick out past the solid, and solids you join must
  overlap. Faces that only touch leave skins or separate bodies.
- Model each part where it goes in the finished object. The `print` option turns it for the
  printer. The files in `parts/` are oriented for printing, while those in `assembled/` stay where you
  modeled them.
- To draw a part from the side, use a plane. Sketch x and y follow the letters of its
  name, but `.Xz` grows toward -y. `.Front` is not the front of the part: `./bloodcad.sh guide cad.PlaneName`.

```blood
/// A door wedge from the side, 30 mm wide around y = 0
fn wedge() -> cad.Solid fails { cad.ShapeError } {
    let side = cad.Loop.polygon([cad.v2(0.0, 0.0), cad.v2(90.0, 0.0), cad.v2(90.0, 20.0), cad.v2(0.0, 2.0)])?
    side.drawing()?.on(cad.Plane.named(.Xz, -15.0)?).extrude(30.0)?
}
```

- `solid.bounds()` has the corners `low` and `high`, and `size()`. There is no `min` or `max`.
- A plain `?` propagates any error type listed after `fails`, in both your function and `build`. The compiler tells you
  which one is missing:

```blood
/// A hanger with a keyhole for the head of a screw
fn hanger() -> cad.Solid fails { cad.ShapeError, cad.DrawingError } {
    let plate = cad.Loop.rounded_rectangle(30.0, 50.0, 4.0)?.drawing()?
    let head = cad.Loop.circle(4.5)?.drawing()?
    let slot = cad.Loop.rectangle(4.5, 12.0)?.drawing()?
    let keyhole = head.join(slot.moved(cad.Affine2.shift(0.0, 6.0))?)?
    plate.cut(keyhole)?.extrude(3.0)?
}

/// An open box with rounded upright edges and walls of 1.6 mm
fn soft_box() -> cad.Solid fails { kit.Error, cad.ShapeError, cad.FeatureError } {
    let block = cad.box(60.0, 40.0, 30.0)?
    // a point in the middle of each edge picks the whole edge
    let upright = [cad.v3(0.0, 0.0, 15.0), cad.v3(60.0, 0.0, 15.0), cad.v3(0.0, 40.0, 15.0), cad.v3(60.0, 40.0, 15.0)]
    let soft = cad.fillet(block, block.edges_at(upright)?, 8.0)?
    cad.shell(soft, soft.faces_at([cad.v3(30.0, 20.0, 30.0)])?, 1.6) catch {
        // names the step in the message. All other errors go on as they are
        cad.FeatureError.TooLarge => fail kit.no_shape("walls", "they leave no room inside")
        _ => ?
    }
}
```

- Put many holes (such as a grille) into one drawing and cut it once. A loop of cuts gets slow:
  [recipes.md](recipes.md#many-holes-at-once).
- For letters, logos, and parts from a file, `sizes` requests the file with `d.file(path)` and `build` receives
  its bytes. `models/nameplate/` is a complete model that puts any text on a plate, raised, engraved, or in a second filament:
  [models.md](models.md#files-that-a-model-needs).

