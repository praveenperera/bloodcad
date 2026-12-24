# The command in Rust

What became of the command line of a Blood model (`kit/run`, `kit/input`, `kit/ends*`) and of a project (`project/`). One command
does the work of both, since a model needs no compiler and no project around it.

| Blood | Rust | State |
| --- | --- | --- |
| `MODEL list` | `bloodcad list MODEL`, `cli/src/list.rs` | same content. A range and a default have their units, and a model with errors is refused with all of them |
| `check --json`: `outcome` of each check | `is_warning` of each answer, and `counts` | changed: a warning is an answer that holds. `counts` has each answer once, also those that the caller goes on without |
| `printer.json` of a project | `printer.json` beside the model, `cli/src/printer.rs` | changed: it goes with the model and not with the folder where the command runs, so a model gives the same part from everywhere. Every answer names it |
| bare numbers, as in `width=80` | refused, with `width=80mm` as the hint | changed on purpose: a number without a unit may be meant in another one |
