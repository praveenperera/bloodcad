# Doll bassinet

A basket with a rounded rim on two leg frames that plug into its floor, for a
256 mm print bed. A full model through `kit`, as [docs/models.md](../../docs/models.md)
describes: named sizes, a file for OrcaSlicer with two plates, checks and pictures.

```sh
. scripts/env.sh && mkdir -p build
blood build bassinet.main --release -o build/bassinet
build/bassinet export --out out/bassinet
build/bassinet export rim-width=160 fit=loose --out out/narrow
```

Open `out/bassinet/bassinet.3mf`. The basket is on plate 1 and both frames are on
plate 2.

| Dimension | Allowed | Default |
| --- | --- | ---: |
| `inside-length` | 160 to 252 mm | 250.8 |
| `rim-width` | 148 to 215 mm | 170 |
| `fit` | `press`, `snug`, `sliding`, `loose` | `sliding` |

What it shows beyond the starter:

| In `main.blood` | |
| --- | --- |
| `place` | Each part is modeled the way it prints and then moved to its place in the stand. The left frame is the right one, turned |
| `spot` and `plate` | The arms of each frame reach beside the feet of the other one, closer than the layout of `kit` can put them |
| `clearance` with `pull` | The frames lean, so the gap around a tab is measured after pulling a frame halfway out along its legs |
| `most_overhang` | The model says which overhangs it means to have, so a new one fails |

`bassinet-170.json` and `bassinet-160.json` are the `parts.json` files expected for two
rim widths. They hold a digest of every mesh, and the tests compare against them.
`scripts/test-bassinet.sh` exports both sizes again after `scripts/test.sh` wrote
them to `out/`, compares all files byte for byte and checks that the parts keep their
places across sizes.

The basket leaves 0.8 mm to each end of the bed and the frames 2.2 mm to the
front and back, so a brim may not fit.
