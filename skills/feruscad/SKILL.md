---
name: feruscad
description: Design parts for 3D printing with FerusCAD (.fcad). Use when someone wants a printable part, a change to one, or checked 3MF, STL or STEP files for a slicer such as OrcaSlicer.
---

# FerusCAD

A part is one `.fcad` text file. The command `feruscad` checks it, builds it, draws it and writes files for a slicer. The whole manual is in the command, so look things up there and never guess a call.

If `feruscad --version` fails, tell the person that it has to be built once with stable Rust, which takes several minutes, and ask before you run:

```sh
cargo install --locked --git https://github.com/praveenperera/feruscad feruscad-cli
```

## Before the first model

Read these two answers, about 13 kB together. They are enough for most parts:

```sh
feruscad guide agents.md
feruscad guide quick.md#a-whole-model quick.md#traps quick.md#calls
```

## Look up the rest

```sh
feruscad guide round edges     # a task in a few words, with a program to copy
feruscad guide recipes.md      # the list of short programs: lids, hinges, screws, signs, gears
feruscad calls thread          # each call with this word in its name, with its arguments
feruscad calls Part            # what makes a type and what works on it
feruscad explain missing_unit  # an error code, with a wrong and a right program
```

Search for the call, not for `Solid`: that alone prints 35 kB. Without a word `feruscad calls` prints the whole library.

## The loop

1. Start. `feruscad init --printer bambu-p1s` writes `printer.json` with the bed of a known printer, and a box with a lid if the folder has no model. `feruscad init --list` shows the printers. `feruscad new clip` starts another model in `clip.fcad`
2. Make the main body, then add one feature after the other. After each step:

   ```sh
   feruscad check clip.fcad --json
   ```

   `problems` has what is wrong in the model with its line and a `hint`, which is mostly the line to write. In `report`, each of `answers` has a `verdict` and `is_warning`, and `counts` sums them up. Exit code 0 can still come with warnings, so read them
3. Look at the shape, also while `check` refuses it, and open the PNG that `picture` names:

   ```sh
   feruscad look clip.fcad --json                            # six views on one sheet
   feruscad look clip.fcad --view front --cut y=0 --json     # one view, cut open
   feruscad look clip.fcad --explode 0.5 --hide lid --json   # parts apart, and one left out
   ```

   A picture proves nothing. Take sizes and gaps from `check`
4. Finish:

   ```sh
   feruscad check clip.fcad --ends   # each size at both ends of its range
   feruscad export clip.fcad         # 3MF, STL, pictures and viewer.html in out/clip
   ```

   Then open `out/clip/pictures/overview.png`. Hand over `out/clip/viewer.html` too. A link such as `viewer.html#view=front&cut=z:12&hide=lid` opens it at the place that you talk about

Sizes go behind the file, with units: `feruscad check clip.fcad width=80mm`. Exit codes: 0 done, 1 the model is refused, 2 a wrong command or file, 3 a mistake in feruscad.

## Rules

- Fix the model, never the check. Use `--except` only when the person agrees
- Answer every warning: print the part another way up, add supports or a brim, or tell the person why it is fine
- Work out sizes, volume and the number of holes from the request yourself, and compare them with `check`
- Say which sizes you chose, which side lies on the bed, and what no check can tell: `feruscad guide limits.md`
- Fits are defaults until the person measures their printer with the plate of `feruscad calibrate`. Never write a fit into `printer.json` that nobody measured
- Never send anything to a printer unless asked, and never change the person's OrcaSlicer projects
