# The command

Every command and what it is for. `feruscad check --help` lists the options of one.

```sh
feruscad demo                                                       # a finished pipe clamp with its files, in the 3D viewer
feruscad init --printer bambu-p1s                                   # printer.json from a preset, and a model to start from
feruscad list models/starter.fcad                                    # its sizes, with defaults, ranges and what they are for
feruscad check models/starter.fcad width=80mm                       # check, build, and look at what it has to hold
feruscad check models/starter.fcad --file sizes.json                # sizes from a file
feruscad check models/starter.fcad --ends                           # also with the sizes at the ends of their ranges
feruscad export models/starter.fcad width=80mm --out out/starter    # the same, then write the files
feruscad look models/starter.fcad --view front --cut z=5             # a picture of it as one PNG file, without the checks
feruscad ready models/starter.fcad                                   # everything before a print, with OrcaSlicer. Only then the files
feruscad export models/starter.fcad --step starter.step               # also a STEP file of the finished object, for a CAD program
feruscad calls Solid                                                # what makes a Solid and what works on one
feruscad explain open_path                                          # what a code in an error means, with an example
feruscad listing motor.step                                         # what is in a STEP file: bodies, sizes, holes, shafts
feruscad measure out/starter/parts/lid.stl                           # size, volume, thinnest wall and narrowest gap of a file
feruscad new cable-clip                                             # cable-clip.fcad, a box with a lid to start from
feruscad calibrate rod=4.98mm                                       # the plate that measures your printer, for a printer.json
feruscad guide round edges                                          # the section of these pages about a task, a call or an error
feruscad fmt models/starter.fcad                                    # format in place
feruscad notices                                                    # whose work is in the program, with its licences
```

## The first commands

`demo` writes a [pipe clamp](../models/clamp.fcad) of two parts, checks it, and exports it as 3MF, STL and STEP with its pictures and
`viewer.html`. Its files go into a new folder among the temporary files of the system, or into `--to FOLDER`. The viewer opens in the browser
when somebody sits at a terminal with a screen. `--no-open`, `--json`, a variable `CI` and a connection by SSH keep it closed. A
`clamp.fcad` that somebody changed is never replaced. In the JSON `file` is the model, `folder` has the `files`, and beside them stand
`step`, `viewer`, `opened`, `parts`, `counts`, `total_ms`, `notes` and `problems`. When something does not hold, such as on a bed that is
too small, the answer is that of `export`.

`init [FOLDER]` makes a folder ready for parts, or this one. It writes a [`printer.json`](printers.md#presets) for `--printer PRESET`, and
`starter.fcad` when the folder has no model. `--printer-only` leaves the model out, and `--list` names the presets and writes nothing. Files
that are there stay as they are, and the answer says so. In the JSON each of `files` has `file` and `state`, which is `written` or `kept`.
`printer` has what the profile says now, with the names of the values that nobody has measured in `unmeasured`, and `model` is the one to
check first. `init --list --json` has `presets`, each with `preset`, `printer`, `bed_mm`, `nozzle_mm`, `first_layer_height_mm` and `note`.

## The printer

`printer.json` beside the model is the profile of a measured printer and is used by itself. `--printer FILE` names another one, which wins.
The first line of the answer names the printer in use, as does `printer` in the JSON: `chosen` is `by_caller`, `beside_model` or `defaults`,
beside `file` and `name`. A profile that is there and cannot be read is an error, so a part never comes out for the defaults in silence.

`calibrate` writes the [plate that measures a printer](printers.md#print-the-calibration-plate) into `out/calibration`, with the checks,
the JSON and the exit codes of `export`. It takes `rod`, `--out`, `--anew`, `--seconds` and `--printer`. It looks for no `printer.json`, as it is
there to find one out.

## Sizes and variants

`list --json` has `ok`, `file`, `about`, `inputs` and `problems`. Each input has `name`, `doc`, `type`, `default`, `range` with both ends or
`null`, and `choices`. `inputs` of `check --json` is the same list.

`--file VALUES.json` reads sizes from a file, as in `{"sizes": {"width": "80mm", "holes": 3, "post": false}}`. It is read as strictly as the
command line: a name that the model lacks, a name that is there twice, a missing or wrong unit and a value outside of its range are errors,
also where the command line has the same size. What stands on the command line wins. The answer names the file, in the JSON as
`values_file`.

One file can hold several sets of sizes. `sizes` goes for all of them:

```json
{
  "sizes": {"wall": "2mm"},
  "variants": {
    "small": {"width": "60mm"},
    "large": {"width": "120mm"}
  }
}
```

`check` and `export` then do each of them, and `--variant small` only this one. The files of a variant go into a folder of its name, as in
`out/starter/small`. They are written together or not at all, so a variant that is refused holds the others back. `--ends` needs one
`--variant`. In the JSON the answer of each stands in `variants`, in the shape that a single model has and with its name in `variant`,
beside `ok`, `file`, `values_file` and `problems`.

## Which size breaks a model

When a step gives no shape and sizes differ from their defaults, the command tries each of them at its default, and says with which one the
model works. In the JSON `blame` has `cause`, which is `one_size`, `together`, `the_model` or `unknown`, `sizes` and `text`. It is `null`
when there is nothing to blame.

## The ends of the ranges

`check --ends` builds the model with each size at both ends of its range, or in each of its choices, while the others stay as given. Then it
puts ends together. All combinations would be too many, so it goes for all pairs of ends, which share their builds, within 40 builds or
`--builds N`. The answer says how many of the pairs and of all combinations were built, and `--builds 0` moves only one size at a time.

- An `ensure` or a `fault` of the model that ends a build there is an answer and no failure: `the model refuses it with crank=30mm: ..`. The
  model knows that these sizes do not go together. The sizes as given have to hold
- Everything else fails the check: a step that gives no shape, a requirement that does not hold or that nothing can tell, and a limit that
  is used up
- Of ends that go wrong together it names the fewest that it takes
- A warning of several builds is told once, with the sizes where it is farthest from its limit

In the JSON `ends` is `null` when nobody asked or the sizes as given do not hold, and else

```text
{"alone": [{"sizes": [{"name": "width", "value": "300mm"}], "result": "holds", ..}],
 "together": {"builds": 14, "most_builds": 40, "combinations": 474, "pairs": 50, "pairs_tried": 50, "warned_again": 0, "sets": [..]},
 "warnings": [{"id": "body-width:wall", "times": 3, "of": 9, "first": {"sizes": "as given", ..}, "worst": {"sizes": "wall=0.2mm", ..}}]}
```

`result` is `holds`, `model_refuses` or `fails`, and beside it stands what a check has for its own build, from `problems` to `verify_ms`.
`sets` has all sizes low, all high, and each combination that goes wrong or warns about something new. `warned_again` counts those that only
repeat a warning. A warning has `times`, the builds with it, `of` as many as came to a design, and `first` and `worst` with the answer
there.

## What a check answers

Both name every part with its size, place and volume, and for a split part each piece and pin with its size and plate, the way it prints. In
the JSON `pieces` lists everything that prints.

A line that begins with `warns` holds, and somebody should look at it before the print. The last line then says so too, as in
`ok, with 2 warnings, ..`, and the exit code stays 0. In `report` of the JSON such an answer has `is_warning`, and `counts` says how many answers there are of
each kind: `holds`, `warnings`, `excepted` and `open`. Each answer counts once.

A requirement that does not hold keeps files from being written: change the model. Where the report says `not_supported`, nothing can tell
yet, and `--except ID` goes on without that answer, as in `--except clearance:lid+box`. An ID that no requirement has is an error.

## Exit codes and JSON

All commands take `--json` and then print one object on one line, also when an argument is wrong. That one has `ok` and `problems`. The
exit codes are the same with and without it:

| Code | Meaning |
| --- | --- |
| 0 | all is well |
| 1 | the model, its sizes or its design are refused |
| 2 | an argument is wrong, a name is unknown, or a file cannot be read or written |
| 3 | feruscad itself failed |

Exit code 3 is a mistake in feruscad and says nothing about the model. The answer begins with `error[internal]`, and has the place in
feruscad and the files that were written before it, or that there are none. In the JSON `crashed` is `true`, `files` are what the command
worked on, and `place`, `problems` and `written` say the rest. A folder where an export failed like this takes the next export as after one
that was killed.

## The time of a build

A build may take 120 s, and its checks as long again. `--seconds N` of `check`, `look`, `export` and `ready` changes that, up to 3600. The limits of
memory and steps stay.

## The files of an export

The files go to `out/` and the name of the model, or to `--out FOLDER`. `check` says when files there are stale, so of another design such
as the model before its last change, and names those that somebody changed by hand. With `--json` it is `state` in `files_there`: `nothing`,
`of_this_design`, `stale`, `incomplete` where files are gone, `changed`, or `unknown` where nobody can tell, with `reason` and `hint`. The
lists `stale`, `missing` and `changed` name the files. A second export keeps each part at its place in the files, as projects of OrcaSlicer
know them by it. `--anew` lays them out as for the first time and removes the files of parts that are gone. A file that somebody changed is
never replaced: the export is refused then, also where `check` had only called the files stale, as it does not know of files that no export
has named. Only a changed picture just stays. Lines that begin with `left` name files of an earlier export that are still there. After
`--anew` such a file no longer fits the new ones, so do not open it together with them.

## A quick look

`look` builds a model and draws the finished object as one PNG file, for a look between two changes. It runs no checks, so it also shows a
design that they refuse. An export draws [all pictures](pictures.md) and `viewer.html`.

| Option | What it does |
| --- | --- |
| `--view` | `front`, `back`, `left`, `right`, `top`, `bottom`, `iso` from a corner, or `sheet` with six views, which is the default |
| `--cut z=12` | cuts it open at a place in mm along `x`, `y` or `z`. What is nearer to the viewer goes away |
| `--explode 0.4` | pulls the parts away from each other, from 0 to 1. A cut goes through them where they are then |
| `--hide lid` | leaves a part out. Give it again for each other one |
| `--out FILE` | the PNG file, which is replaced if it is there. Without it, `out/` and the name of the model with `-look.png` |

It takes sizes, `--file`, `--variant`, `--printer` and `--seconds` as `check` does. A cut that runs along the line of sight is only a line
from there, as `--view front --cut z=12`, so the picture then has the view straight at the cut too.

In the JSON `picture` is the path, with `width` and `height` in pixels. `view`, `cut` with `axis` and `at_mm`, and `explode` are what you
asked for. `views` names each view in the picture, `parts` and `hidden` the parts, and `notes` says what looks wrong, such as two parts in
the same place. When the model itself is wrong, the answer is that of `check`, with 1. A part that is not there and a cut that misses all
parts end with 2.

## Before a print

`ready` does everything before a print and writes the files only if all of it passes: the checks, the files of the parts as another program
reads them, the ends of the ranges as `check --ends` does, and OrcaSlicer. That opens the file and slices every plate in a container of
Docker without a network. The first time downloads about 500 MB. It has settings of its own for the bed of the printer in use, and never
sees your projects or settings.

- Every part has to keep its name, size, place, filament, paint and supports, and with walls and infill everywhere no place of it may stay
  without plastic
- A part that would print in the air fails, unless the model says itself how it prints: `supports: .Everywhere`, or `.Off` with a
  `most_reach` or a `most_overhang`. `.Off` alone settles nothing
- Each plate comes with its grams and its time, for `--walls N` walls and 15% infill at slow speeds, so your own slicer says less
- `--no-ends` and `--no-slicer` leave a step out, and the answer says so. Only a file that OrcaSlicer sliced is ever called ready
- Without Docker, or when OrcaSlicer ends without a result, the answer is that slicing was not done, with exit code 2. When something is
  wrong with the model too, that counts, with 1

In the JSON `ready` is `null` for the other commands, and when the checks do not get that far. `verdict` is `ready`, `not_ready`,
`not_sliced`, or `still_the_starter` for a model of `feruscad new` that nobody changed. `project` is the file to open in the folder of the
export. `slicer` has `state`, which is `done`, `refused`, `not_done` or `left_out`, with `reason`, `walls`, `plates` with `grams`, `layers`,
`seconds` and `support_mm3`, `problems`, `in_the_air` and `notes`. `faults` and `notes` are about the files of the parts, `unread` says why
nobody could look at them, and `changed` names files that somebody changed while it ran.

## Measuring a file

`measure FILE` reads STL, 3MF, OBJ, GLB or STEP and gives each part with its box, volume, thinnest wall, sharpest edge and narrowest gap,
and `measure A B` how far two parts are apart or how much of them overlaps. `--features` lists holes, slots, pockets, bosses, rounds and
chamfers, and `--faces` the faces. Take parts that go together from the folder `assembled` of an export. An STL or an OBJ has no unit, and
is taken in mm. What cannot be measured is `unknown` with a reason, never zero. So is the distance when two files have more than two parts.

## Looking something up

`guide` finds what these pages, the list of calls and the explanations say about some words. Loose words are one topic, and each name,
section or quoted text is one of its own. An answer has at most 6000 bytes, and all of a command 12000. What had no room is named, in the
JSON in `left_out`. A topic without an answer names the nearest ones and exits with 2. In the JSON each of `topics` has `topic`, `found`,
`unknown_words`, `codes`, `advice`, `sections`, `calls` and `more_calls`, and `text` of a section is `null` where only its name fits.

Every page of `rust/docs` is in it as soon as it lies there. The words of a title find its section, and the name of a call those that use it.
So a page for models needs titles in the words of the task, and examples marked `bcad`: those with examples in Rust alone come later.

`calls WORD` lists the calls with the word in their name, and behind them those whose text has it, in the JSON in `calls` and `mentions`. With
the name of a type it lists what makes it and what works on it.

`notices` prints whose work is in the program, with the licences, as the repository had it when the program was built. A program that
was built without the file says so and exits with 2. With `--json`, the text is in `notices`. The
licences of the libraries in the program lie beside it in the archive of a release, in the files that `libraries` names.
