# Guide for coding assistants

FerusCAD makes parts for a 3D printer. A part is one text file that ends in `.fcad`. The command `feruscad` checks it, builds it and
writes the files for the slicer. If the command is missing, [install it](start.md#install).

1. **Read [quick.md](quick.md) as a whole.** It has a complete model, the usual traps and the calls that most parts need. Write your
   first model right after it.
2. **Look up the rest, instead of reading the other pages.** Never guess a call:

   ```sh
   feruscad calls thread            # every call with this word in its name
   feruscad calls Drawing           # what makes a drawing, and what works on one
   feruscad explain missing_unit    # the code of an error, with a wrong and a right program
   ```

   Ask for a word. `feruscad calls` alone prints more than 1700 lines. It searches names and not tasks, so for a task look at the list at
   the top of [recipes.md](recipes.md), and copy one program from there.
3. **Go on in small steps.** Make the main body, `check` it, then add one feature after the other.
4. **Fix the model, never the check.** The hint of an error is mostly the line to write. `--except` goes on without an answer that you
   could not get. Use it only when the person agrees.

## Read every answer to its end

**`ok` and the exit code 0 do not mean that there are no warnings.** A warning is a line that starts with `holds` and has the word `warning`
in it. Save this as `ledge.fcad`:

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
```

This shows only the lines that matter:

```sh
feruscad check ledge.fcad | grep -E 'warning|^(dbg|part|error|fails|not_|refused|ok)'
```

```text
dbg ledge.fcad:14: body.find_features(features().holes().through())?.len() = 2
part ledge: size (60mm, 30mm, 40mm), from (-30mm, 0mm, 0mm), volume 19341.411mm3
holds foot:ledge: -7.0475deg (should be at least 10deg) warning: is how far it can lean before its own weight tips it over. ..
holds overhang:ledge: 1529.4314mm2 (should be at most 1mm2) warning: faces down within 40 degrees of level, ..
ok, ..
```

Both warnings go away when the ledge prints upside down, with `part("ledge", body, print: turn(180deg, around: X))?`. The exit code is 0
when all holds, 1 when the model is refused, and 2 for a wrong command or a file that cannot be read. `--json` prints everything as one
object. A warning there has the verdict `holds` too, and its `text` begins with `warning:`. After an export,
`out/ledge/report.json` has the same answers, and `is_warning` in each.

`dbg(value)` prints a value and gives it back. `volume()`, `bounds()` and `find_features(..)` measure a part from inside of the model, and
`ensure(what, "why not")?` keeps what the request says true at every size.

## Before you hand it over

- `feruscad check ledge.fcad --ends` passes: the part works with each size at both ends of its range
- The sizes, the volume and the number of holes are those that you worked out yourself from the request
- Every warning has an answer: another way up, `supports:`, a `brim:`, or a reason that you tell the person
- `feruscad export ledge.fcad` wrote the files after your last change, with the same sizes and the same `--printer` as in your last check
- You looked at `pictures/overview.png` in `out/ledge`. Each feature of the request is there, on the right side, and open where it should be
- Every export also writes a self-contained, offline `viewer.html` alongside `pictures/`. Show `viewer.html` inline when your interface supports HTML preview, or point the person to open `out/ledge/viewer.html` in any desktop or mobile browser so they can orbit, explode, and cross-section the 3D design interactively
- Tell the person which sizes you chose yourself, which side lies on the bed, and which file to open. Say what
  [no check can know](limits.md#what-no-check-tells-you), and that fits are guesses until
  [their printer is measured](start.md#measure-your-printer)
