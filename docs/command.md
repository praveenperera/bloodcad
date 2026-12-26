# The command

Every command and what it is for. `feruscad check --help` lists the options of one.

```sh
feruscad demo                                                       # a finished example: a model, its checks, its files and its viewer
feruscad init --printer bambu-p1s                                   # printer.json, and a first model if the folder has none
feruscad list models/starter.fcad                                    # its sizes, with defaults, ranges and what they are for
feruscad check models/starter.fcad width=80mm                       # check, build, and look at what it has to hold
feruscad check models/starter.fcad --file sizes.json                # sizes from a file
feruscad check models/starter.fcad --ends                           # also with the sizes at the ends of their ranges
feruscad test blocks.fcad                                           # run the examples from the language guide
feruscad check models/starter.fcad --all-sizes --seconds 30         # check declared ranges within a shared time budget
feruscad export models/starter.fcad width=80mm --out out/starter    # the same, then write the files
feruscad optimize models/starter.fcad --goal mass --orientations    # find a lighter verified design within a budget
feruscad ready models/starter.fcad                                   # everything before a print, with OrcaSlicer. Only then the files
feruscad export models/starter.fcad --step starter.step               # also a STEP file of the finished object, for a CAD program
feruscad export models/starter.fcad --certificate starter.json        # also proofs of its gaps, which feruscad-check proves again
feruscad export models/starter.fcad --viewer-only                    # only viewer.html and report.json, for a quick look
feruscad look models/starter.fcad --view front --cut y=0            # a picture, for a look between two checks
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

## A finished example

`demo` writes [tube-clamp.fcad](../models/tube-clamp.fcad), a clamp of two halves, into a new folder for temporary files or into `--to FOLDER`.
It checks and exports the model as any other, with a STEP file beside it, and opens `viewer.html` in the browser. With `--no-open` or
`--json`, in a pipe, over SSH, in CI and without a screen it opens nothing. It runs again in the same folder, and never replaces a
`tube-clamp.fcad` that somebody changed.

The JSON has `ok`, `folder`, `model`, `viewer`, `opened`, `out`, `files`, `step`, `pieces`, `counts`, `build_ms`, `verify_ms` and `problems`.
If a check fails, as with a `printer.json` in the folder whose bed is too small, the answer is that of `export`.

## A folder for a printer

`init [FOLDER]` writes `printer.json`, and `starter.fcad`, a box with a lid, if the folder has no `.fcad` file. `--printer-only` leaves the
model out. Without a folder it is the one where you are, and one that is not there is made. `--printer` takes one of the printers that
`init --list` shows, and [printers.md](printers.md#start-from-a-known-printer) says what a preset knows and what it does not.

Nothing of yours is replaced. A `printer.json` that is there stays, unless `init` wrote it and nobody has changed it since: then
`--printer` puts another preset in its place.

The JSON has `ok`, `folder`, `printer`, `model`, `next` and `problems`. `state` of `printer` is `written`, `replaced` or `kept`, and that of
`model` is `written`, `kept` or `left_out`. `preset` is `null` when another profile stays than the one that you named. `unmeasured` lists the
values of the profile in use that are defaults, and `next` has the commands to go on with. `init --list --json` has `presets`, each with
`preset`, `name`, `bed_mm`, `nozzle_mm`, `first_layer_mm` and `note`.

## The printer

`printer.json` beside the model is the profile of a measured printer and is used by itself. `--printer FILE` names another one, which wins.
The first line of the answer names the printer in use, as does `printer` in the JSON: `chosen` is `by_caller`, `beside_model` or `defaults`,
beside `file` and `name`. `--bed-margin 15` keeps 15 mm free along each edge of the bed in place of the
[margin of the profile](printers.md#the-bed-margin-and-what-the-printer-can-do), and `bed_margin` in `printer` has the one in use. A profile that is there and cannot be read is an error, so a part never comes out for the defaults in silence.

`calibrate` writes the [plate that measures a printer](printers.md#print-the-calibration-plate) into `out/calibration`, with the checks,
the JSON and the exit codes of `export`. It takes `rod`, `--out`, `--anew`, `--seconds` and `--printer`. It looks for no `printer.json`, as it is
there to find one out.

## Sizes and variants

`list` shows each input, and below them the [rules between them](language.md#rules-between-inputs) that say which sizes go together.

`list --json` has `ok`, `file`, `about`, `inputs`, `rules` and `problems`. Each input has `name`, `doc`, `type`, `default`, `range` with both ends or
`null`, and `choices`. Each rule has its `text`, its `reason` or `null`, the names of the `inputs` that it reads, and its `span`. `inputs` and `rules` of
`check --json` and `export --json` are the same lists.

Sizes that break a rule are refused before anything is built, with the error `broken_rule` and exit code 1. In the JSON `broken_rules` has each of these
rules in the shape of `rules`, and `values` with the `name` and the `value` of all that it read. It is empty when none is broken.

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

## Holes and bosses of a model

`check --features` adds a list for each part: its holes with their diameter and depth, whether they go through, and a counterbore or a
countersink, then slots, pockets, bosses and posts, and the thinnest wall between two faces with its place. A dimension of a drawing is
compared with it at a glance. In the JSON `features` has the same as numbers, and it is `null` when nobody asked. The `shape` of a pocket
or a post has `kind`, which is `regular` with `sides` and `across_mm`, `rectangle` with `width_mm` and `length_mm`, or `other` with `sides`
and the size of the rectangle around it. `thinnest_wall` is `null` when no two faces lie across from each other. It is so too when the search
took more than 15 seconds, and then `wall_problem` says so, as `problem` does for the features. The list says what is there and judges
nothing. `measure --features` does it for a file, with rounds and chamfers too.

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
- Sizes that a rule between the inputs does not allow are not built at all: `ruled out by input rule with wall=10mm: require diameter > 2 * wall`. They
  count neither as built nor as sizes that hold, and the answer has their number. An end that a rule does not allow alone is still tried beside
  other ends. If the rules allow no end at all, the check fails, as nothing is known about the ends
- Everything else fails the check: a step that gives no shape, a requirement that does not hold or that nothing can tell, and a limit that
  is used up
- Of ends that go wrong together it names the fewest that it takes
- A warning of several builds is told once, with the sizes where it is farthest from its limit

In the JSON `ends` is `null` when nobody asked or the sizes as given do not hold, and else

```text
{"all_ruled_out": false,
 "evidence": "sampled",
 "alone": [{"sizes": [{"name": "width", "value": "300mm"}], "result": "holds", "evidence": "sampled", ..}],
 "together": {"builds": 14, "ruled_out": 3, "most_builds": 40, "combinations": 474, "pairs": 50, "pairs_tried": 48, "pairs_ruled_out": 2,
              "warned_again": 0, "sets": [..]},
 "warnings": [{"id": "body-width:wall", "times": 3, "of": 9, "first": {"sizes": "as given", ..}, "worst": {"sizes": "wall=0.2mm", ..}}]}
```

`result` is `holds`, `model_refuses`, `ruled_out` or `fails`, and beside it stands what a check has for its own build, from `problems` to `verify_ms`.
The range summary's `evidence` is `sampled` when it has completed samples and `none` when it has no result from the ends.
A hold, model refusal, or established check failure gives a sample at those sizes. An inconclusive or interrupted build carries
`none`. The build's `problems` and individual report answers give the details. Even trying every corner leaves sizes between those corners untested.
`sets` has all sizes low, all high, and each combination that goes wrong or warns about something new. `warned_again` counts those that only
repeat a warning. `ruled_out` counts the combinations that were looked at and that a rule does not allow, and `pairs_ruled_out` the pairs
among them. `all_ruled_out` is true when no end could be built. A warning has `times`, the builds with it, `of` as many as came to a
design, and `first` and `worst` with the answer there.

## Optimize a design

```sh
feruscad optimize models/starter.fcad --goal mass --orientations --evaluations 64 --seconds 30
feruscad optimize models/starter.fcad width=80mm --goal cost --density 1.24 --price-per-kg 25 --json
```

The baseline uses the model's defaults and its print orientation. Positional `name=value` overrides
fix those values throughout the search. Numeric bounds come from the model's explicit inclusive
ranges. Boolean and enum inputs supply finite choices. Text and file inputs keep their starting
values. Use `--orientations` to include six cardinal orientations, or `--orientation y-up` to
evaluate only that orientation. A cardinal orientation replaces each part's general print turn.
Named bed faces remain mandatory and split pieces keep any individual print turns.

| Goal | Score in the command |
| --- | --- |
| `volume` | Total facet volume of the printed pieces, in mm³ |
| `mass` | Rough solid mass in grams, using `--density` in g/cm³ for all filament slots |
| `cost` | Rough solid mass times `--price-per-kg`, in the currency of that price |
| `height` | Height of the tallest piece, in mm |
| `print-time` | Height of the tallest piece as a proxy, in mm |

Each candidate goes through full verification. Every check must hold and the command accepts
no exceptions. Printer defaults are visible in the report. A named `--strength NAME` requirement
remains unsupported and blocks feasibility. The command uses geometry metrics. SDK callers can
provide a slicer hook to check the verified geometry and supply sliced mass and time.

The search counts the baseline against `--evaluations` (default 64). The `--seconds` limit (default 30)
covers input checking and candidate evaluation. The report compares the baseline with the best
feasible design found and gives a command to reproduce it with the same source, file inputs and
printer profile. Exit code 1 means there was no feasible, scored candidate or the model was refused.

The `feruscad-optimization` JSON result has zero-based `baseline` and `best` indices into `evaluations`
(or `null`), exact overrides, objective basis and unit, all check verdicts, and `replay` as an argument
array. `stop_reason` is `exhausted` for a fully evaluated finite domain, `converged` when the grid and
local steps finish at their sampling resolution, `evaluation_limit` or `time_budget` for a cutoff, or
`no_feasible_found` when the planned search finishes without a feasible score. A cutoff can also
leave `best` empty. An enclosing SDK budget can also stop an SDK search with `interrupted`.

## All sizes at once

`check --all-sizes` (also `--ranges`) walks the product of the declared input domains.
It checks each integer, boolean and enum choice in combination with the other inputs.
It divides continuous ranges into boxes, bounds supported scalar `ensure` conditions, and checks the geometry
at the corners and midpoint of each sampled box. File inputs use their declared defaults.

The command reports four kinds of regions:

| Region | What the evidence covers |
| --- | --- |
| Proven | Every assignment in a finite case passed the build and its checks |
| Sampled | Corner and midpoint checks passed across a continuous box |
| Failed | At least one concrete assignment failed, with its values and the diagnostics or requirement failures |
| Open | A budget, unsupported bound, or indeterminate check left the region unresolved |

A failing `ensure` or a broken input rule is a counterexample in this mode. Each continuous region can also carry scalar guard verdicts.
A guard can be proven or refuted throughout a box even when the box needs concrete geometry checks.
The default budget is 256 builds, 4096 visited regions and six continuous splits along a path. `--builds N` sets the build budget.
`--seconds N` gives the whole search a shared time limit. Size assignments, sizes files, check exceptions and export-folder
options belong to the single-size and end checks. Use those checks for feature lists and certificates too.

With `--json`, `ranges` holds `all_proven`, `builds`, and the `proven`, `sampled`, `failed` and `open` lists.
Each entry has `region`, `samples` (successful concrete checks) and `guards` with a source line, condition and verdict.
Integer bounds and quantities are exact input strings. Continuous bounds are inclusive above and use `includes_low` below.
Failed entries include `counterexamples`, and open entries give a `reason`. Concrete checks that could not reach a verdict are
recorded under `undecided`. `ranges` is null when compilation fails.

Exit code 0 means every region is proven or sampled. Exit code 1 means a region failed or is open.
`all_proven` is true only when every region is proven.

## What a check answers

Both name every part with its size, place and volume, and for a split part each piece and pin with its size and plate, the way it prints. In
the JSON `pieces` lists everything that prints.

Behind the volume of each part stands its **rough solid mass**, and a line for `all parts` has both for the whole design:

```text
all parts: solid volume 33.8cm3, rough solid mass 41.9g (100% solid, PLA 1.24g/cm3 assumed). It is no sliced print mass, ..
```

That is what the shapes would weigh if they were full of plastic. Walls, infill, supports and a brim decide what a print weighs, so take that
number from a slicer or from `ready`. The density comes from the plastic in the name of the filament, as PETG in `"White PETG"`: PLA, PETG,
PCTG, ABS, ASA, HIPS, TPU, PC, PA or nylon, PP and PVA. Where a part has no filament or its name tells no plastic, PLA stands in and the line says
`assumed`. Fibers, wood or metal in a filament are not counted. A limit that has to hold is `mass_at_most(part, limit, density)?`, with
a density of your own. In the JSON each of `parts` has `rough_solid_mass_g`, and `solid` has `volume_mm3`, `rough_solid_mass_g`, `plastics`,
`is_assumed` and `meaning`, or is `null` without a design.

A line that begins with `warns` flags something to look at before the print. The last line can say `ok, with 2 warnings, ..` and
still exit 0. JSON marks warnings with `is_warning`. The `report.counts` fields are `holds`, `warnings` (holds with a warning),
`skipped`, `excepted` and `open`. Each answer counts once.

Every answer in `check`, `check --json` and exported `report.json` version 2 names its evidence. In JSON, `evidence` is one of
`proof` for an analytic or certified result, `exhaustive` for every discrete case, `bounded` for a conservative bound, `sampled`
for finite probes or `none` for inconclusive, unsupported or skipped checks. A `holds` verdict is about the check's stated model
and tolerances. A sampled hold applies to the sampled evidence. An explicit waiver appears as `skipped`, with `none` evidence.
For clearance with play, `play_evidence` also gives the gap, displacement and pose data for that verdict.
The notes flag printer defaults that have not been measured.

An answer about a tolerance stack also has `tolerance_stack`, in the JSON as in `report.json`, with the proven range, the share of
each tolerance and the combination that fails. [Tolerances](tolerance.md#in-reportjson) lists its fields.

An open answer keeps files from being written: change the model. Where the report says `not_supported`, nothing can tell
yet, and `--except ID` goes on without that answer, as in `--except clearance:lid+box`. An ID that no requirement has is an error.

## A picture without a browser

`look` builds a model and draws it as one PNG. It checks nothing, so it also shows a design that `check` refuses, which helps to see why.
Sizes, `--file`, `--variant`, `--printer` and `--seconds` are those of `check`.

| Option | What it does |
| --- | --- |
| `--view NAME` | `front`, `back`, `left`, `right`, `top`, `bottom`, `iso` or `sheet`. A `sheet` is the default and has six views |
| `--cut AXIS=MM` | Cuts all parts open, as in `z=12`, `Z=12MM` or `x=-3.5`. The half before the viewer goes away, and the cut faces are hatched |
| `--explode RATIO` | Moves the parts apart: 0 leaves them in place, and 1 is as far as they go |
| `--hide PART` | Leaves a part out. Write it again for each part. The others keep their places and colors |
| `--out FILE.png` | Without it, the picture is `out/NAME-look.png`. It replaces a file that is there |

A cut goes through the parts as the picture shows them, so with `--explode` it is a place among the moved parts. A view that looks along the
cut, such as `--view front --cut z=5`, shows how high the rest is and not the cut face, and `notes` says so.

The JSON has `ok`, `file`, `printer`, `picture` with the path, `width`, `height`, `view`, `cut` with `axis` and `at_mm` or `null`,
`explode`, `parts`, `hidden`, `notes`, `problems` and `log`. Each part has `name`, `low_mm` and `high_mm` where the picture shows it. `notes` has what
the heading of the picture says is wrong. An unknown part, a cut that misses, and hiding every part end with 2.
A model with no drawable geometry ends with 1. If building the model gives no design, the command ends with 1 and the answer of `check`.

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

## Run the tests in a model

```sh
feruscad test blocks.fcad
feruscad test blocks.fcad --filter wide --printer printer.json --seconds 30 --json
```

`test` checks one model file and runs its [declared tests](language.md#tests-inside-a-model) in source order. `--filter` selects
names containing the given text, with the same case. The printer is chosen as for `check`. The command writes no export files.

Every selected case has one budget from reading its inputs through its final assertions. The default is 120 seconds per case.
Set `--seconds` to a whole number from 1 to 3600. Unclear, unsupported and budget-ended cases are reported as `not_clear`.

The command exits 0 when every selected case passes, 1 when a case fails or is unclear, and 2 for an invalid model or command,
unreadable model or printer file, or empty selection. With `--json`, `counts` contains `pass`, `fail` and `not_clear`.
Each entry in `tests` gives the name, description, line, expectation, status and findings. Source errors are in `problems`.

## The time of a build

A build may take 120 s, and its checks as long again. `--seconds N` of `check`, `export`, `ready` and `look` changes that, up to 3600. The limits of
memory and steps stay.

## The files of an export

The files go to `out/` and the name of the model, or to `--out FOLDER`. `check` says when files there are stale, so of another design such
as the model before its last change, and names those that somebody changed by hand. With `--json` it is `state` in `files_there`: `nothing`,
`of_this_design`, `stale`, `incomplete` where files are gone, `changed`, or `unknown` where nobody can tell, with `reason` and `hint`. The
lists `stale`, `missing` and `changed` name the files. A second export keeps each part at its place in the files, as projects of OrcaSlicer
know them by it. `--layout repack` [packs all parts again](printers.md#lay-the-plates-out-again) and still keeps
each one's place in the list, with `layout` and `moved` in `export` of the JSON. `--layout regenerate`, or `--anew` for short, lays them out as for the
first time and removes the files of parts that are gone.

An export never replaces a file that somebody changed. It is refused, also where `check` had only called the files stale, as that does not
know of files that no export has named. There are two exceptions: a changed picture just stays, and `--layout repack` takes over the settings
of a changed project and keeps yours as a copy beside the new one.

Lines that begin with `left` name files of an earlier export that are still there, and `left` in `export` of the JSON has them too. `repack`
removes the files of plates that are no longer needed, and `regenerate` all files that are no longer made, but neither removes one that
somebody changed. Such a file has the parts as they lay before, so do not use it together with the new ones. After `--layout regenerate` or
`--anew` its part numbers do not fit either.

`--viewer-only` checks the model as always and then writes only `viewer.html` and `report.json`, without files for a slicer and without
pictures. It does not look at the places of parts from before, and it cannot be used with `--layout`, `--anew`, `--step` or `--certificate`. `is_preview` in `report.json`
is true then, and `check` calls older files in the folder stale until the next export, or changed where somebody changed them. More is in
[motion.md](motion.md#a-quick-look).

## Proofs beside a check or an export

`check` and `export` take `--certificate FILE.json`, and write [proofs for the gaps and contacts](certificates.md) that `feruscad-check
certificate` proves again. The answer names each claim that is refuted or unsupported, with the reason, and how many there are of each. That
changes nothing about whether the design holds or about the exit code, which is 2 only when no certificate could be made or written. The
certificate must have its own path. For example, `export --out out --certificate out/cert.json` can replace an earlier
certificate there. Choosing an export file such as `out/parts.json` stops the export before it writes any files. The
search has as much time as the checks. It is for one build, so a file with variants needs one `--variant`.

In the JSON `certificate` is `null` when nobody asked or there is no design, and else has `file`, `certified`, `refuted`, `unsupported`,
`claims` with `outcome`, `reason` and `text`, and `certify_ms`, or `problem` when it failed.

## What changed since the last export

An export into a folder that has a `report.json` compares the new files with it and says how the design grew or shrank:

```text
changes since the last export:
  parts: 4 -> 6 (+2)
  volume: 19.8 -> 41.2cm3 (+108%)
  rough solid mass: 24.6 -> 51.1g. That is 100% solid, and no sliced print mass
  wall-plate: 52 x 84 x 12 -> 78 x 108 x 14mm (+93% footprint area)
  added: pin, cover
```

It is there to be seen and holds nothing back. There is no limit for the number of parts, the mass or the growth, so whether a change is
worth it stays with you.

- A change to a reference part changes the design digest. It adds no volume or mass to the print and does not appear in the list of resized pieces
- Parts are those that print, by their names in the files. A split part counts with each piece and each loose pin, so its volume differs a little
  from that of `all parts`. A part with a new name is one that was added and one that was removed
- A part is named when a side of its box changed by 0.1 mm or its volume by 1%. The box is that of the part the way it prints, and the footprint is
  its area on the bed
- The same design says `no change`. Where only something else is different, such as the place of a hole, the line says that
- The first export of a folder has nothing to compare with, and neither has one whose `report.json` is gone. One that cannot be read, as
  a newer version wrote it, gives a `note` and the export goes on. One that somebody changed by hand is never replaced, as any other file

In the JSON it is `delta` in `export`, or `null`: `is_same_design`, `design`, `parts`, `volume_mm3` and `rough_solid_mass_g` with `before` and
`after`, the names in `added` and `removed`, `resized` with `name`, `size_mm`, `volume_mm3` and `footprint_percent`, and the lines above in
`text`. It is not in `report.json`, since the same design gives the same bytes whatever the folder had before. In Rust `Export::delta` has it, and
`diff_reports` compares the reports of any two folders.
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

Every page of `docs` is in it as soon as it lies there. An exact title comes first. A call name finds the sections that use it.
So a page for models needs titles in the words of the task, and examples marked `fcad`: those with examples in Rust alone come later.

`calls WORD` lists the calls with the word in their name, and behind them those whose text has it, in the JSON in `calls` and `mentions`. With
the name of a type it lists what makes it and what works on it.

`notices` prints whose work is in the program, with the licences, as the repository had it when the program was built. A program that
was built without the file says so and exits with 2. With `--json`, the text is in `notices`. The
licences of the libraries in the program lie beside it in the archive of a release, in the files that `libraries` names.

## Certify motion clearance

Add `--certify-motion` to `feruscad check` to require independently checkable proofs of motion
clearance. With `--json`, each certified entry in `motion_certificates` includes the proof.
See [motion clearance certificates](motion-certificates.md) for model syntax and coverage.
