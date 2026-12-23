# Printers, fits and allowances

No printer reproduces modeled dimensions exactly. Holes come out undersized, the first layer spreads, and a clearance that lets
a lid slide on one printer jams it on another. A model therefore asks for a fit type, and a small JSON profile for
your printer converts it into millimeters:

```sh
build/mybox export --printer myprinter.json --out out/mybox
```

Without `--printer`, default values are used. **Nobody has measured them on your printer**, and every report says so. Print the
calibration plate first whenever a fit matters.

## Fits

| Fit | What it is for | Default gap |
| --- | --- | --- |
| `press` | Goes together with force and stays | 0 mm |
| `snug` | Goes together by hand and holds by friction | 0.1 mm |
| `sliding` | Moves freely with little play, such as a lid or a drawer | 0.2 mm |
| `loose` | Drops in or turns with room to spare | 0.3 mm |

The gap is on **one side**, between two walls that face each other. A square peg of 10 mm slides in a hole of 10.4 mm.
A gap below zero is an overlap, which a press fit may need.

| Allowance | What it does | Default |
| --- | --- | --- |
| Hole allowance | Added to the **diameter** of an upright round hole, for `printer.hole(8.0)` in a model | 0.2 mm |
| First layer relief | How much narrower the first layer gets on each side, for parts that ask for `relief` | 0.15 mm |
| First layer height | How high that step is | 0.2 mm |
| Bed | The space to print in: width, depth and height | 256 x 256 x 256 mm |

Nothing is applied unless the model calls for it. [models.md](models.md) shows the calls.

## Print the calibration plate

`models/calibration` is an 88 x 66 mm plate, a key, and seven small feet. Every number stamped on it is in hundredths of a
millimeter. Measure a drill bit or metal rod between 3 and 8 mm thick with a caliper and pass its diameter:

```sh
./bloodcad.sh calibrate rod=4.98
```

That works in a folder of your own designs, which [agents.md](agents.md#start) sets up. In a clone of this repository:

```sh
. scripts/env.sh
mkdir -p build
blood build calibration.main --release -o build/calibration
build/calibration export rod=4.98 --out out/calibration
```

Open `out/calibration/calibration.3mf` and slice it with the printer, nozzle, material and profile that you want to
measure:

1. **Set the slicer's own corrections to 0**: "Elephant foot compensation", "X-Y hole compensation" and "X-Y contour
   compensation" in OrcaSlicer. Many profiles come with some of them on, and they would hide what you measure.
2. Leave the parts as they lie, without scaling, supports or brim.
3. Let everything cool before you try it. Pull off strings, but do not sand or cut.

## Read it

Insert parts from the numbered side of the gauge. Its slots and holes flare at the bed side so first-layer
spread does not interfere.

| Value | How to find it |
| --- | --- |
| `press` | Try the end of the key in the square slots from widest to tightest: the tightest slot that accepts it with force and holds it when shaken |
| `snug` | The tightest slot that accepts it by hand and holds it when turned upside down |
| `sliding` | The tightest slot it slides through with a light push |
| `loose` | The first slot with noticeable play |
| `hole_allowance_mm` | The smallest round hole the rod passes through without force |
| `relief_mm` | Find the tightest slot that accepts the numbered end of `foot-0` by hand, then test each foot's bed-side end in it. Take the smallest number whose bed end fits too (it may be 0) |

`snug` must be at least 0.03 mm (and `sliding` and `loose` at least as large) because clearance checks allow 0.02 mm of facet tolerance.
Use 0.03 if you measure tighter.

Divide each reading by 100. A slot marked "15" is 0.15 mm wider than the key on each side, and a hole marked "15" is
0.15 mm larger in diameter than the rod. The hole
allowance only brings a hole up to its nominal diameter; the fit gap is added on top of it.

If the tightest slot is still too loose or the widest too tight, check your printer first. Over- or under-extrusion
(flow) shifts every reading.

## Write the profile

A profile is a JSON file. In a folder of your own designs, call it `printer.json`, and `./bloodcad.sh` uses it for each of them.
It also needs one when only the bed has another size, since plates, checks and the test in OrcaSlicer go by it:

```json
{
  "format": "kit-printer",
  "version": 1,
  "name": "workshop printer, 0.4 mm nozzle, PLA",
  "bed_mm": { "width": 220, "depth": 220, "height": 250 },
  "fits_mm": { "press": -0.05, "snug": 0.05, "sliding": 0.15, "loose": 0.25 },
  "hole_allowance_mm": 0.15,
  "first_layer": { "relief_mm": 0.1, "height_mm": 0.2 }
}
```

The values above are an example, not a recommendation. Only `format` and `version` are required; omitted fields keep their
defaults and are flagged as defaults in reports. Unknown keys are refused, as is a `snug` gap wider
than `sliding`.

Create a separate profile for each printer, nozzle, and material; PETG, for example, behaves differently from PLA. An own
`--printer petg.json` goes before `printer.json`.

If your slicer already narrows the first layer or widens holes, apply the compensation in only one place—either the slicer or the
model, not both. Profiles store values measured with the slicer's compensations turned off.

## Where the defaults come from

They are round numbers within published ranges. Published sources disagree because printers differ, which is why
measuring your own printer matters.

- **Fits.** The [Creative Computing Institute](https://wiki.cci.arts.ac.uk/books/digital-fabrication-lab/page/design-the-clearance-and-tolerance-yC5)
  recommends, on each side, 0 to 0.05 mm for press fits, 0.15 to 0.2 mm for sliding ones and 0.2 mm or more for free
  ones on a Bambu Lab H2D Pro. For an Ultimaker S7, it is 0.2, 0.3 and 0.4 mm.
  [Prusa](https://help.prusa3d.com/article/modeling-with-3d-printing-in-mind_164135) asks for at least 0.3 mm between
  moving parts. We found no published value for `snug` and put it halfway between its neighbors.
- **Holes.** A [study of fits in PLA](https://doi.org/10.3390/pr11102810) made a 35 mm hole fit on a Creality
  Ender-3 Pro with an expansion of 0.13 mm on each side, so 0.26 mm across. An owner of a Bambu Lab H2D
  [measured](https://forum.bambulab.com/t/x-y-hole-compensation-undersized-round-holes-and-outer-diameters/169100) holes
  that were about 0.23 mm too small. Why holes shrink, and how to gauge them with drill shanks, is explained at
  [HydraRaptor](https://hydraraptor.blogspot.com/2011/02/polyholes.html).
- **First layer.** The profiles that come with [OrcaSlicer 2.3.1](https://github.com/OrcaSlicer/OrcaSlicer/tree/v2.3.1/resources/profiles)
  narrow it by 0.15 mm for most Bambu Lab printers with 0.2 mm layers, 0.075 mm for the A1, 0.2 mm for the Prusa MK4S,
  and not at all for common Creality and Voron printers.

The calibration plate itself has not been printed yet. Its sizes are checked, but the way to read it is not.
