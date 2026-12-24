# Comparing two exports

`bloodcad-compare FIRST SECOND ...` compares two folders of the same models, such as one from each engine, or two single
`.stl`, `.3mf` or `.step` files. It only reads finished files, with the readers and the judge of `crates/check`, so
neither engine is asked about its own results.

```sh
cargo run --release -p bloodcad-compare -- FIRST SECOND \
  --surface 0.01 --spacing 0.5 --bounds 0.001 --volume 0.05 --area 0.1 \
  --pose 0.001 --settings same --faces any --bytes any
```

There are no usual limits. Each one has to be given, or `any` to measure without a verdict. The last line names what was
not judged. `--json` prints every finding with both values, the difference, the limit and the verdict.

| Finding | Judged by |
| --- | --- |
| the same parts and bodies by name, every file can be read, both surfaces sound | always |
| as many solids, hollows and tunnels | always |
| largest distance between the surfaces, each way, with its place | `--surface`, measured every `--spacing` mm and at every corner |
| box, volume, area | `--bounds`, `--volume`, `--area` |
| 3MF: where a part lies on its plate. Its shape is compared after that move | `--pose` |
| 3MF: names, filaments, supports, plates, the kind of each body, materials, all marks of OrcaSlicer | `--settings` |
| 3MF: painted areas by filament | `--area` |
| STEP: products, places in assemblies, solids, faces by kind of surface, colors, unit | `--faces` |
| bytes, and which files there are | `--bytes` |

The exit status is 0 when all that was judged holds, 1 when something does not or could not be decided, and 2 when nothing
was compared.

What it cannot see:

- A distance is measured at places, so the largest one between them can be up to the spacing more. All corners of both
  surfaces are among the places
- The faces of a STEP file are counted by their kind. Their geometry is not compared, only the box around their corners
- Whether parts of one folder overlap each other is a question for `bloodcad-check parts`
- Pictures and reports are compared by their bytes only
