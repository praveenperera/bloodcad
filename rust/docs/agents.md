# Guide for coding assistants

FerusCAD makes parts for a 3D printer. A part is one text file that ends in `.fcad`. The command `feruscad` checks it, builds it and
writes the files for the slicer. If the command is missing, [install it](start.md#install).

1. **Read [quick.md](quick.md) as a whole.** It has a complete model, the usual traps and the calls that most parts need. Write your
   first model right after it.
2. **Look up the rest, instead of reading the other pages.** Never guess a call:

   ```sh
   feruscad guide round edges       # what the pages say about a task, with a program to copy
   feruscad calls thread            # every call with this word in its name, and then those that tell of it
   feruscad calls Drawing           # what makes a drawing, and what works on one
   feruscad explain missing_unit    # the code of an error, with a wrong and a right program
   ```

   Ask `guide` for a task, and `calls` for a word: alone it prints more than 1700 lines. The list at the top of
   [recipes.md](recipes.md) has the names of all short programs.
3. **Go on in small steps.** `feruscad new clip` writes a box with a lid to begin with, and `feruscad init --list` shows the printers that `init --printer` writes a profile for. Make the main body, `check` it, then add one feature after the other.
4. **Fix the model, never the check.** The hint of an error is mostly the line to write. `--except` goes on without an answer that you
   could not get. Use it only when the person agrees.

## Read every answer to its end

**The exit code 0 does not mean that there are no warnings.** A warning is a line that starts with `warns`, and the last line counts them.
Save this as `ledge.fcad`:

```fcad ledge.fcad
//! A ledge that is screwed to a wall

/// Along the wall
input width: Length = 60mm in 30mm..=200mm

fn build() -> Result<Design> {
    let wall = box(width, depth: 5mm, height: 40mm, center: (0mm, 2.5mm, 20mm))?
    // it begins 1 mm inside of the wall, so that both become one body
    let ledge = box(width, depth: 26mm, height: 5mm, center: (0mm, 17mm, 37.5mm))?
    let holes = for x in [-width / 3, width / 3] {
        cylinder_along(from: (x, -1mm, 15mm), to: (x, 6mm, 15mm), radius: printer.hole(4.3mm) / 2)?
    }
    let body = wall.join(ledge)?.cut_all(holes)?
    dbg(body.find_features(features().holes().through())?.len())
    design(parts: [part("ledge", body)?])
}

test "default ledge" {
    holds
    has part "ledge"
}
```

This shows only the lines that matter:

```sh
feruscad check ledge.fcad | grep -E '^(dbg|part|reference|warns|error|fails|not_|refused|ok)'
```

```text
dbg ledge.fcad:14: body.find_features(features().holes().through())?.len() = 2
part ledge: size (60mm, 30mm, 40mm), from (-30mm, 0mm, 0mm), volume 19341.411mm3, rough solid mass 24g
warns foot:ledge: -7.0475deg (should be at least 10deg) warning: is how far it can lean before its own weight tips it over. ..
warns overhang:ledge: 1529.4314mm2 (should be at most 1mm2) warning: faces down within 40 degrees of level, ..
ok, with 2 warnings, ..
```

Both warnings go away when the ledge prints upside down, with `part("ledge", body, print: turn(180deg, around: X))?`. The exit code is 0
when all holds, 1 when the model is refused, 2 for a wrong command or a file that cannot be read, and 3 for a mistake in feruscad itself.
`--json` prints everything as one object. There a warning has `is_warning`, and `counts` has their number. After an export,
`out/ledge/report.json` has the same answers.

`dbg(value)` prints a value and gives it back. `volume()`, `bounds()` and `find_features(..)` measure a part from inside of the model, and
`ensure(what, "why not")?` keeps what the request says true at every size. Where inputs alone decide it, write `require what, "why not"` beside them:
`feruscad list ledge.fcad` shows it, and sizes that break it are refused before anything is built.

## Look while you work

Numbers do not show a hole on the wrong side. This draws one PNG without a browser or an export, also while `check` still refuses the
design:

```sh
feruscad look ledge.fcad --view iso --cut x=0
```

`--view` takes `front`, `back`, `left`, `right`, `top`, `bottom`, `iso` or `sheet`, which has six views and is the default. `--explode 0.5`
moves parts apart and `--hide NAME` leaves one out. `--json` has the path in `picture`. It checks nothing, so the numbers are still those of `check`.

## Before you hand it over

- Add [model tests](language.md#tests-inside-a-model) for named sizes, assembled dimensions, gaps and expected refusals. Run them with
  `feruscad test ledge.fcad`
- `feruscad check ledge.fcad --ends` passes: the part works with each size at both ends of its range
- The sizes, the volume and the number of holes are those that you worked out yourself from the request
- Every warning has an answer: another way up, `supports:`, a `brim:`, or a reason that you tell the person
- `feruscad export ledge.fcad` wrote the files after your last change, with the same sizes as in your last check. The first line of both
  names the printer: a `printer.json` beside the model is used by itself
- `feruscad ready ledge.fcad` runs all checks in one step, and slices the file with OrcaSlicer if Docker is there. Only then it says `READY`
- You looked at `pictures/overview.png` in `out/ledge`. Each feature of the request is there, on the right side, and open where it should be
- Every export also writes a self-contained, offline `viewer.html` alongside `pictures/`. Show `viewer.html` inline when your interface supports HTML preview, or point the person to open `out/ledge/viewer.html` in any desktop or mobile browser so they can orbit, explode, and cross-section the 3D design interactively. [A link](pictures.md#links-into-the-viewer) such as `viewer.html#view=front&cut=z:12` opens it at the place that you talk about
- Tell the person which sizes you chose yourself, which side lies on the bed, and which file to open. Say what
  [no check can know](limits.md#what-no-check-tells-you), and that fits are guesses until
  [their printer is measured](start.md#measure-your-printer). `feruscad calibrate` writes the plate for that

## Search for a smaller design

Declare explicit bounds on the dimensions you want to vary and put hard requirements in the model,
such as `least_width`, a `clearance` fit, and `most_overhang`. Run
`feruscad optimize ledge.fcad --goal mass --orientations --evaluations 8 --json`. Use the `best` index to read the winning
entry in `evaluations`, then use `replay` to repeat its verification. Check the objective basis,
printer defaults, warnings, and stop reason before using the result. See [Optimize a design](command.md#optimize-a-design).
