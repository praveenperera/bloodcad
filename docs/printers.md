# Printers, fits and allowances

No printer makes exactly the size that you model. Holes come out smaller, the first layer spreads, and the gap that lets
a lid slide on one printer jams it on another. So a model asks for a kind of fit, and a small file with the values of
your printer turns it into millimeters:

```sh
build/mybox export --printer myprinter.json --out out/mybox
```

Without `--printer`, defaults count. **Nobody has measured them on your printer**, and every report says so. Print the
calibration plate before a part whose fit matters.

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

`models/calibration` is a plate of 88 x 66 mm, a key and seven small feet. All numbers on it count hundredths of a
millimeter. Take a drill bit or a metal rod between 3 and 8 mm thick, measure it with a caliper, and give its size:

```sh
. scripts/env.sh
mkdir -p build
blood build calibration.main --dev -o build/calibration
build/calibration export rod=4.98 --out out/calibration
```

Open `out/calibration/calibration.3mf` and slice it with the printer, nozzle, material and profile that you want to
measure:

1. **Set the slicer's own corrections to 0**: "Elephant foot compensation", "X-Y hole compensation" and "X-Y contour
   compensation" in OrcaSlicer. Many profiles come with some of them on, and they would hide what you measure.
2. Leave the parts as they lie, without scaling, supports or brim.
3. Let everything cool before you try it. Pull off strings, but do not sand or cut.

## Read it

Put the parts in from the numbered side of the gauge. Its slots and holes widen at the bed, so that its own spread first
layer is not in the way.

| Value | How to find it |
| --- | --- |
| `press` | Try the end of the key in the square slots, from the widest to the tightest. The tightest one that takes it with force, and holds it when you shake the gauge |
| `snug` | The tightest one that takes it by hand, and still holds it when you turn the gauge over |
| `sliding` | The tightest one that it slides through with a light push |
| `loose` | The first one with play that you can feel |
| `hole_allowance_mm` | The smallest round hole that the rod goes through without force |
| `relief_mm` | Find the tightest slot that the numbered end of `foot-0` goes into by hand. Then try the other end of each foot in it. The smallest number whose bed end goes in too. It may be 0 |

`snug` must be at least 0.03 mm, and the looser two at least as much, because a check of a gap allows 0.02 mm of error.
Write 0.03 if you find a tighter one.

Divide each number by 100. A slot with "15" is 0.15 mm wider than the key on each side, and a hole with "15" is
0.15 mm wider than the rod across. The hole
allowance only makes a hole as wide as you asked for. The gap of the fit comes on top of it.

If the tightest slot is still too easy or the widest too tight, look at the printer first. Too much or too little
plastic (flow) moves every value.

## Write the profile

A profile is a JSON file. Keep it beside your models:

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

The numbers here are an example, not advice. Only `format` and `version` must be there. What you leave out stays a
default, and the report lists it as one. Names that a profile does not have are refused, and so is a `snug` gap wider
than `sliding`.

Make one profile for each printer, nozzle and material. PETG, for example, does not behave like PLA.

If your slicer narrows the first layer or widens holes on its own, pick one place for it: either the slicer or the
model. Doing both is twice too much. The profile holds what you measured with the slicer's corrections off.

## Where the defaults come from

They are round numbers within what others published. The sources do not agree, since their printers differ, and that is
the reason to measure.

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
