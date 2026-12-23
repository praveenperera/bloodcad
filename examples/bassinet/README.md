# Doll bassinet

A basket with a rounded rim on two leg frames that plug into its floor, for a
256 mm print bed.

```sh
. scripts/env.sh && mkdir -p build
blood build bassinet.main --release -o build/bassinet
build/bassinet out/bassinet
build/bassinet out/narrow --rim-width 160
```

| Option | Allowed | Default |
| --- | --- | ---: |
| `--inside-length` | 160 to under 252.4 mm | 250.8 |
| `--rim-width` | 148 to under 216 mm | 170 |
| `--clearance` | 0.05 to 1 mm on each side of a tab | 0.25 |
| `--chord` | 0.00002 to 10 mm between a curve and its facets | 0.01 |

The program writes nothing unless both frames seat without overlap, the tabs
have the requested clearance, and both plates fit the bed.

| File | Contents |
| --- | --- |
| `print/basket.stl`, `print/frames.stl` | The two plates |
| `spare/frame.stl` | One frame |
| `assembly.stl` | The finished stand, to look at |
| `parts/*.stl`, `parts.json` | Each printed part by name, with its place on the plate and in the stand |

The parts are `basket`, `frame-left`, and `frame-right`. Names, origins, and
positions stay unchanged when a dimension changes, so a part can be replaced in place
in a slicer project. `bassinet-170.json` and `bassinet-160.json` are the
expected manifests for two rim widths, and the tests compare against them.

The basket leaves 0.8 mm to each end of the bed and the frames 2.2 mm to the
front and back, so a brim may not fit.

After both sizes have been built in `out/bassinet-160` and `out/bassinet-170`,
run `scripts/test-bassinet.sh` to repeat the exports. It compares all files
byte for byte and checks that the print and assembly positions of each part
stay the same across sizes. The program checks in `scripts/test.sh` include this test.
