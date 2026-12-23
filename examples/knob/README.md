# Knob

A knob with a diamond grip, a raised name around its foot and a hole for a shaft
of 6 mm with a flat side.

```sh
. scripts/env.sh && mkdir -p build
blood build knob.main --release -o build/knob
build/knob "VOLUME" 7
```

The first argument is the name and the second the size of the font in mm. Start
the program in the folder of the repository, where it finds its font. It writes
`knob.stl`, which stands on the bed with the hole down.

`cad.Nozzle` checks the letters and the grip for a line of 0.4 mm in layers of
0.2 mm, and `check` looks for damage in the mesh. A file is only written when all
of that passes. Nothing made with it has been printed yet.

[surface-detail.md](../../docs/surface-detail.md) describes the steps.
