# Printers, fits and allowances

No printer makes exactly the sizes of a model. Holes come out smaller, the first layer spreads, and a gap that lets a lid slide on one
printer jams it on another. So a model asks for a class of fit, and a small profile of your printer turns it into millimeters:

```rust
use feruscad::{Fit, Printer, mm};

fn main() -> feruscad::Result<()> {
    let printer = Printer::parse(
        r#"{
          "format": "kit-printer",
          "version": 1,
          "name": "workshop printer, 0.4 mm nozzle, PLA",
          "bed_mm": { "width": 220, "depth": 220, "height": 250 },
          "fits_mm": { "press": -0.05, "snug": 0.05, "sliding": 0.15, "loose": 0.25 },
          "hole_allowance_mm": 0.15
        }"#,
    )?;
    // a peg of 10 mm slides in a square hole of 10.3 mm
    let hole = mm(10.0) + 2.0 * printer.gap(Fit::Sliding);
    assert!((hole - mm(10.3)).abs() < mm(1e-9));
    assert_eq!(printer.hole(mm(8.0)), mm(8.15));
    // what the profile leaves out stays a default, and every report says so
    assert_eq!(printer.defaults(), ["first_layer.relief_mm", "first_layer.height_mm"]);
    Ok(())
}
```

`feruscad export part.fcad --printer myprinter.json` takes the same file. **Without one, all values are defaults that nobody has measured on
your printer.** Print the [calibration plate](#print-the-calibration-plate) first whenever a fit matters.

| Fit | What it is for | Default gap |
| --- | --- | --- |
| `press` | Goes together with force and stays | 0 mm |
| `snug` | Goes together by hand and holds by friction | 0.1 mm |
| `sliding` | Moves freely with little play, such as a lid or a drawer | 0.2 mm |
| `loose` | Drops in or turns with room to spare | 0.3 mm |

The gap is on **one side**, between two walls that face each other. Below zero it is an overlap, which a press fit may need.

| Value | What it does | Default |
| --- | --- | --- |
| `hole_allowance_mm` | Is added to the **diameter** of an upright round hole, with `printer.hole(..)` | 0.2 mm |
| `first_layer.relief_mm` | How much wider the first layer comes out on each side, as `printer.first_layer_spread()` | 0.15 mm |
| `first_layer.height_mm` | How high the first layer is | 0.2 mm |
| `bed_mm` | The space to print in | 256 x 256 x 256 mm |

## Presets

`feruscad init --printer bambu-p1s` writes a `printer.json` with the bed of that printer, a first layer of 0.2 mm, and a name that says
0.4 mm nozzle. These are there, and `feruscad init --list` shows their beds:

`bambu-a1`, `bambu-a1-mini`, `bambu-p1s`, `bambu-x1c`, `bambu-h2d`, `prusa-mk4`, `prusa-core-one`, `prusa-mini`, `voron-2.4`, `ender-3`

- **A preset has no measured clearance.** Two printers of one make differ, so fits, `hole_allowance_mm` and `relief_mm` are left out. They
  stay the defaults above, and every report names them until you put in your own
- The beds are what the makers name. `voron-2.4` is the smallest of its three sizes, and `bambu-h2d` is what both of its nozzles reach
- For another nozzle or another layer change the file. For a printer that is not in the list, `feruscad init` writes one without any size, and
  `bed_mm` goes into it as in the example above

## Print the calibration plate

It is a plate of 88 x 66 mm, a key and seven small feet. Every number on it is in hundredths of a millimeter. Measure a drill bit or a
metal rod of 3 to 8 mm with a caliper, and give its diameter:

```sh
feruscad calibrate rod=4.98mm
```

It has all checks of an export, and reads no `printer.json`, as it is there to find one out. If your bed is smaller than 256 mm or your first
layer is not 0.2 mm high, write those two into a profile and name it with `--printer`. The plate is a model like any other,
[calibration.fcad](../models/calibration.fcad).

Open `out/calibration/calibration.3mf`, and slice it with the printer, nozzle, material and settings that you want to measure:

1. **Set the corrections of the slicer to 0**: "Elephant foot compensation", "X-Y hole compensation" and "X-Y contour compensation" in
   OrcaSlicer. Many profiles come with some of them on, and they would hide what you measure
2. Leave the parts as they lie, without scaling, supports or brim
3. Let everything cool before you try it. Pull off strings, but do not sand or cut

Put the parts in from the side with the numbers. The slots and holes are wider at the bed, so that the first layers do not get in the way.

| Value | How to find it |
| --- | --- |
| `press` | The tightest square slot that takes the end of the key with force, and holds it when shaken |
| `snug` | The tightest slot that takes it by hand, and holds it upside down |
| `sliding` | The tightest slot that it slides through with a light push |
| `loose` | The first slot in which it clearly wobbles |
| `hole_allowance_mm` | The smallest round hole that the rod goes through without force |
| `relief_mm` | Take the tightest slot that the end of `foot-0` with the number goes into by hand. Then try the other end of each foot in it: the smallest number that goes in too, which may be 0 |

Divide each number by 100. A slot with "15" is 0.15 mm wider than the key on each side, and a hole with "15" is 0.15 mm wider across than
the rod. `snug`, `sliding` and `loose` are at least 0.03 mm, as a check of a gap allows for 0.02 mm of facets. If even the tightest slot is too
loose, or the widest too tight, the printer needs a look first: too much or too little plastic moves every number.

## Good to know

- Only `format` and `version` have to be there. A field that no profile has is refused, and so is a class with a smaller gap than the
  tighter one before it
- Make a profile for each printer, nozzle and material. PETG comes out differently from PLA
- Correct each thing in one place, the slicer or the model. The profile holds what comes out with the corrections of the slicer at 0
- The defaults are round numbers from the ranges that others publish, and those differ from printer to printer
- **Nobody has printed this plate yet.** Its sizes are checked, but the way to read it is not
