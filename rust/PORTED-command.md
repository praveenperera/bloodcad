# The command in Rust

What became of the command line of a Blood model (`kit/run`, `kit/input`, `kit/ends*`) and of a project (`project/`). One command
does the work of both, since a model needs no compiler and no project around it.

| Blood | Rust | State |
| --- | --- | --- |
| `MODEL list` | `feruscad list MODEL`, `cli/src/list.rs` | same content. A range and a default have their units, and a model with errors is refused with all of them |
| `check --json`: `outcome` of each check | `is_warning` of each answer, and `counts` | changed: a warning is an answer that holds. `counts` has each answer once, also those that the caller goes on without |
| `printer.json` of a project | `printer.json` beside the model, `cli/src/printer.rs` | changed: it goes with the model and not with the folder where the command runs, so a model gives the same part from everywhere. Every answer names it |
| bare numbers, as in `width=80` | refused, with `width=80mm` as the hint | changed on purpose: a number without a unit may be meant in another one |
| `--file VALUES.json` | the same, `cli/src/values.rs` | stricter: a name that is there twice and a second top field are errors, and the sizes of the file are judged also where the command line replaces them |
| `--ends`, one size at a time | `check --ends`, `cli/src/ends.rs` | same. A refusal of the model itself is told apart by the code of its fault, which only words of the model have, and not by its text |
| `--ends`, sizes together, `--builds N` | the same, `cli/src/ends/search.rs` | same rules: pairs of ends within 40 builds, the fewest ends to blame, and the count of all combinations. Only the limits of a run hold it, as in `check` |
| warnings of all ends, each once with its worst size | the same, `cli/src/ends/warnings.rs` | same |
| a text with a character that nobody sees | refused when an input is read, `lang/src/visible.rs` | same list, with the tags beyond U+E0000. Changed: blanks around a text stay, as it is taken as written. Messages show the code of such a character in its place, so that a terminal obeys none |
| `variants` in VALUES.json, `--variant` | the same, `cli/src/values.rs`, `cli/src/model.rs` | same. Changed: all files are ready before the first is written, so one variant that is refused leaves the files of all others as they were |
| `measure FILE [OTHER]`, `--features`, `--faces` | the same, `cli/src/measure.rs` | same questions, also for GLB and STEP. The numbers come from the exact kernel. What it cannot tell is `unknown`, also whether two parts overlap |
| `new NAME` | the same, `cli/src/new.rs` | changed: one file beside you, since a model needs no folder, no tests and no build around it |
| `calibrate [rod=MM]` | the same, `cli/src/calibrate.rs` with `models/calibration.fcad` | same files, checks and place, and like there no `printer.json` is read. Changed: `rod` needs its unit, and `--printer` can name a profile for the bed and the first layer |
| none | `init`, `cli/src/init.rs` with `cli/src/presets.rs` | new: a `printer.json` with the bed of a known printer, and the starter in a folder without a model |
| none | `demo`, `cli/src/demo.rs` with `models/tube-clamp.fcad` | new: a finished model with all files of its export |
| none | `look`, `cli/src/picture.rs` | new: one picture of a model that nobody has checked, cut open or with its parts apart |
| no limit of its own | `--seconds N` of `check`, `export`, `ready` and `look`, `cli/src/args.rs` | new: from 1 to 3600, for a build and again for its checks, and the hint about time names it |
| a trace of the program | exit code 3, `cli/src/crash.rs` | new: told as a mistake of feruscad, with its place and the files that were written |
| `guide WORDS` | the same, `cli/src/guide.rs` | same rules for topics, lengths and near names. Changed: the pages are in the program, each file of `rust/docs` by itself, words that nothing has are named, and an answer with something left out fails |
| `ready` of a project | `feruscad ready`, `cli/src/ready.rs` | same steps, without the lint and the tests of a project. Changed: nothing is written before all passes, and sizes that differ from the defaults are no trial, as the files name their design. The starter as it came still is one |
| `verify/orca/check.ts`: files | `cli/src/ready/orca.rs`, `same.rs`, `gcode.rs`, `cover.rs` | same comparison and the same rules for places without plastic. Changed: the container has only OrcaSlicer, and a body beyond 500 x 500 mm is refused, as nobody could tell |
| `verify/orca/check.ts`: its own samples | not yet | they test OrcaSlicer itself: settings and paint of a saved project, files of other programs, rafts and brims |
| which changed size broke the model | the same, `cli/src/blame.rs` | same. Changed: the words of an `ensure` are reason enough, and it gives up after a minute |
