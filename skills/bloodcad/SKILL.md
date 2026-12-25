---
name: bloodcad
description: Design parts for 3D printing with BloodCAD. Use when someone wants a printable part, a change to one, or a 3MF or STL file for a slicer such as OrcaSlicer.
metadata:
  internal: true
---

# BloodCAD

A design is a program with named sizes. It builds the parts, checks them, and writes files for OrcaSlicer.

1. **Start** a design from the folder of the project: `./bloodcad.sh new NAME`. Without a `bloodcad.sh` there, start the project in a folder of its own:
   `curl -fsSL https://raw.githubusercontent.com/praveenperera/bloodcad/master/scripts/bloodcad.sh | sh -s -- new NAME`
2. **Read** `bloodcad/docs/quick.md` before you write `NAME/main.blood`, but build with the commands here. Look up the rest instead of opening other pages: `./bloodcad.sh guide` with a task (`snap fit`), a call (`cad.fillet`) or an error message prints only the answer
3. **While you work**: `./bloodcad.sh check NAME`, `./bloodcad.sh check NAME --ends` for the ends of all ranges, and `./bloodcad.sh test NAME`
4. **Before a print**: `./bloodcad.sh ready NAME`. Only when it ends with `READY` are the files in `NAME/print/` checked. Answer every warning, and look at `pictures/overview.png`

Never print, or send anything to a printer, unless the person asks for it. Never open or change their OrcaSlicer projects.
Tell the person which sizes you chose, and that fits are guesses until they printed the plate of `./bloodcad.sh calibrate`.
