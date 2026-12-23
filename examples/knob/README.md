# Knob

A knob with a diamond grip, a raised name around its foot, and a hole for a
6 mm shaft with a flat side.

```sh
. scripts/env.sh && mkdir -p build
blood build knob.main --release -o build/knob
build/knob "VOLUME" 7
```

The first argument is the name and the second is the font size in mm. Run
the program from the repository root so it can find its font. It writes
`knob.stl`, oriented on the bed with the shaft hole facing down.

`cad.Nozzle` checks the letters and grip for a 0.45 mm line width and
0.2 mm layers, and `check` inspects the mesh for defects. A file is written only if every
check passes. Nothing made with it has been printed yet.

[surface-detail.md](../../docs/surface-detail.md) describes the steps.
