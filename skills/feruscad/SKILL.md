---
name: feruscad
description: Design parts for 3D printing with FerusCAD (.fcad). Use when someone wants a printable part, a change to one, a check of a .fcad model, or 3MF, STL or STEP files for a slicer or a CAD program.
---

# FerusCAD

A part is one text file that ends in `.fcad`. The `feruscad` command builds it, checks that it can be printed, and writes the files for a slicer.

## Install

Run `feruscad --version` first. If the command is missing, build it from source with stable Rust. That takes several minutes and up to 6 GB of memory, so ask the person before you do it:

```sh
cargo install --locked --git https://github.com/praveenperera/feruscad feruscad-cli
```

## Look things up, do not guess

The command carries its own manual. Ask it for the one thing that you need, and never guess the name of a call:

```sh
feruscad guide quick.md#a-whole-model   # a complete model. Read it before you write your first one
feruscad guide quick.md#traps           # what goes wrong most often
feruscad guide snap fit                 # a task in a few words, with a program to copy
feruscad calls thread                   # the calls with this word, and their arguments
feruscad calls Solid                    # what makes a Solid, and what works on one
feruscad explain missing_unit           # what the code of an error means, with a right program
feruscad list part.fcad                 # the sizes that a model takes
```

Do not run `feruscad calls` without a word, as it prints more than 1700 lines.

## The loop

1. **Start.** `feruscad init --printer bambu-p1s my-part` makes the folder `my-part` with a `printer.json` and a model to start from. `feruscad init --list` names the printers. Leave `--printer` out if you do not know which one it is, and ask. In a folder that has a profile, `feruscad new clip` adds `clip.fcad`.
2. **Write the main body, and check it.** Then add one feature after the other, and check after each:

   ```sh
   feruscad check part.fcad --json
   ```

   Read `problems` first: each has a `code`, a `span` and mostly a `hint` with the line to write. Then read `parts` with sizes and volumes, and the answers in `report` that do not hold or have `is_warning`.
3. **Look at it** between two changes. This writes one PNG file and runs no checks. Open the picture:

   ```sh
   feruscad look part.fcad --view iso --out look.png
   feruscad look part.fcad --view front --cut y=0 --out look.png          # cut open
   feruscad look part.fcad --explode 0.4 --hide lid --out look.png        # several parts
   ```

   Take numbers from `check --json`, not from the picture.
4. **Export** when all holds, and look at the result:

   ```sh
   feruscad check part.fcad --ends
   feruscad export part.fcad --out out/part
   ```

   `--ends` builds the part with each size at both ends of its range. Open `out/part/pictures/overview.png` and go through what the person asked for.

Exit codes: 0 all holds, 1 the model is refused, 2 a wrong argument or a file that cannot be read, 3 a fault of feruscad itself. **0 can still come with warnings.**

## A small model

```fcad
//! A plate with two screw holes

/// Along x
input width: Length = 60mm in 30mm..=200mm

fn build() -> Result<Design> {
    let plate = rounded_rectangle(width, height: 20mm, radius: 4mm)?.extrude(5mm)?
    let plate = for x in [-width / 4, width / 4] with plate = plate {
        plate.drill(at: (x, 0mm, 5mm), way: -Z, radius: printer.hole(4.3mm) / 2)?
    }
    design(parts: [part("plate", plate)?])
}
```

- Every size has its unit, and round shapes take a radius and no diameter
- `?` stands behind each step that can fail. A shape never changes: each step gives a new one
- `printer.hole(..)` and `printer.gap(.Sliding)` give room for a print. Use them in place of numbers of your own
- Model each part where it goes in the finished object, and turn it for the bed with `print:`

## Before you hand it over

- Fix the model and never the check. Use `--except ID` only when the person agrees
- Answer every warning: another way up, supports, or a reason that you tell the person
- Point them to `out/part/viewer.html`, which shows the part in any browser without a network. A link such as `viewer.html#view=front&cut=z:12&explode=0.4&hide=lid` opens it at the place that you mean
- Say which sizes you chose yourself, which side lies on the bed, and which file to open: `out/part/part.3mf` for OrcaSlicer, `plate-1.3mf` for others
- Say that fits are guesses until they print the plate of `feruscad calibrate`. A preset for a printer knows its bed and not its clearances
- No check knows whether a part is strong enough, or whether a hole is where they wanted it

Never print, or send anything to a printer, unless the person asks for it. Never change their OrcaSlicer projects.
