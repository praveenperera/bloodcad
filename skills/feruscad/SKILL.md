---
name: feruscad
description: Design parts for 3D printing with FerusCAD (.fcad). Use when someone wants a printable part, a change to one, or checked 3MF or STL files for a slicer such as OrcaSlicer.
---

# FerusCAD

A `.fcad` file declares sizes, builds parts, and checks clearances and printability before writing files for a slicer.

1. Read `rust/docs/quick.md` once before writing a model. Copy patterns for lids, hinges, signs, or gears from `rust/docs/recipes.md`.
2. Look up calls and errors with `feruscad calls <word>` and `feruscad explain <code>` instead of guessing.
3. Run `feruscad check part.fcad` and `feruscad check part.fcad --ends` (both ends of each parameter range) as you go. Read every warning, even on exit code 0.
4. Before handing over, run `feruscad export part.fcad --out out/part`, answer every warning, and inspect `out/part/pictures/overview.png`.

Never print or send files to a printer unless asked, and never modify the user's OrcaSlicer projects. State the sizes you chose, which face sits on the bed, what checks miss (`rust/docs/limits.md`), and that fits are guesses until the user measures their printer.
