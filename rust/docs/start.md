# Your first part

From an empty machine to a file that your slicer opens. You need a computer with Linux or macOS, and a terminal. For Windows,
[install.md](install.md#windows) has the lines that install a release.

## Install

[install.md](install.md) installs a finished release. Until the first one is out, the command `feruscad` is built from its source.
You do this once:

1. Install Rust with [rustup](https://rustup.rs), and `git` if you do not have it
2. Type:

```sh
git clone https://github.com/praveenperera/feruscad
cd feruscad/rust
cargo install --locked --path crates/cli
```

This took more than six minutes on a machine with four cores. It needs up to 6 GB of memory. With less, add `-j 2` to the last line,
and close other programs. Then `feruscad --version` works in every folder.

## See what comes out

This writes a finished model into the folder `demo`, checks it, and makes all files of an export. On a machine with a screen it also opens
the 3D viewer in your browser:

```sh
feruscad demo --to demo
```

```text
wrote demo/tube-clamp.fcad, a clamp of two halves for a tube, with 5 sizes to change
..
all 24 checks hold. ..
..
Change a size with
  feruscad check demo/tube-clamp.fcad tube=32mm
```

## Make a part

Make a folder for your own parts, and save this in it as `bitstand.fcad`:

```fcad bitstand.fcad
//! A stand for drill bits

/// How many holes
input bits: Int = 6 in 1..=12
/// Across the thickest bit
input bit: Length = 6mm in 2mm..=13mm

/// Between two holes, and around them
let space = 6mm

fn build() -> Result<Design> {
    // room for the bit on both sides, and a little more because holes print too small
    let hole = printer.hole(bit + 2 * printer.gap(.Sliding))
    let pitch = hole + space
    let (width, depth) = (bits * pitch + space, hole + 2 * space)
    let block = rounded_rectangle(width, height: depth, radius: 3mm)?.extrude(25mm)?
    // each hole starts at the top and goes down 23 mm, so that 2 mm of floor stay
    let stand = for i in 0..bits with stand = block {
        let x = (i - (bits - 1) / 2) * pitch
        stand.drill(at: (x, 0mm, 25mm), way: -Z, radius: hole / 2, depth: 23mm)?
    }
    design(parts: [part("stand", stand)?])
}
```

Then type in that folder:

```sh
feruscad check bitstand.fcad
```

```text
printer with defaults, as no printer.json lies beside the model
part stand: size (81.6mm, 18.6mm, 25mm), from (-40.8mm, -9.3mm, 0mm), volume 33041.065mm3, rough solid mass 41g
..
note nobody has measured these values of the printer, so they are defaults: ..
digest ..
11 hold
ok, ..
```

The second line has the size of your part: compare it with what you wanted. Every line that starts with `holds` is something that
was checked and is fine. Read a line that starts with `warns`: the files are written all the same, and the last line then says
`ok, with 1 warning`.

To begin with another part, `feruscad new clip` writes a box with a lid into `clip.fcad`, for you to change. For a task,
`feruscad guide round edges` shows what these pages say about it. To see the part before you check it, `feruscad look bitstand.fcad` draws
it from six sides.

`check` writes no part. It is for while you work, and takes less than a second for a part like this one.

## Change a size

Each `input` is a size that you can give behind the name of the file:

```sh
feruscad check bitstand.fcad bits=8 bit=10mm
```

The range behind `in` says what is allowed. Anything else is refused, with the reason and what to do:

```sh
feruscad check bitstand.fcad bits=50
```

```text
printer with defaults, as no printer.json lies beside the model
error[size_out_of_range]: bits=50 is outside of its range
  --> argument bits=50
  --> bitstand.fcad:4:7: the input
   4 | input bits: Int = 6 in 1..=12
     |       ^^^^
  found: 50
  expected: 1 to 12
  hint: take a value from 1 to 12, or change the range in the model

refused: 1 error, ..
```

A mistake in the file looks the same: it names the line, and most have a hint. To keep a new size, change the number behind `=` in the file.
Before you give the file to others, try both ends of every range:

```sh
feruscad check bitstand.fcad --ends
```

## Write the files

```sh
feruscad export bitstand.fcad
```

This checks the part again, and writes the folder `out/bitstand`. When something does not hold, it writes nothing.

| File | What it is |
| --- | --- |
| `pictures/overview.png` | All parts at a glance. Look at it first |
| `pictures/assembled.png` | The finished object from six sides, one of them cut open |
| `pictures/parts/stand.png` | A part the way it prints, with what hangs over in orange |
| `viewer.html` | Self-contained offline 3D viewer to open in any browser |
| `bitstand.3mf` | All plates, for OrcaSlicer |
| `plate-1.3mf` | One plate, for other slicers |
| `parts/stand.stl` | One part, the way it prints |

**Always look at the pictures, and also open `viewer.html`.** The pictures highlight overhangs, problem text, and red marks, while `viewer.html` lets you orbit and slice the part in 3D. The checks find a part that falls to pieces or two parts in the same place. They cannot know that a hole
is on the wrong side. Look at the cut too (or drag the cross-section slider in `viewer.html`): is the floor as thick as you wanted, does each hole end where it should?

After a change, `check` calls these files stale. Then `export` again before you print.

## Open it in the slicer

1. Open `out/bitstand/bitstand.3mf` in OrcaSlicer, and choose your printer, filament and process
2. Slice, and go through the layers in the preview. Look below everything that hangs over
3. Print

With Docker on your computer, one command does everything before a print. It checks the part, tries both ends of every range, slices the
file with OrcaSlicer, and writes the files only when all of it is right. The first time downloads about 500 MB:

```sh
feruscad ready bitstand.fcad
```

To keep settings that you make there, save the project beside the 3MF file under another name. After the next `export`, open your
project, right-click an empty spot of the plate and choose **Reload All**. Supports and seams that you painted are lost then.
Leave the parts in the same order in the model, and add new ones at the end, because OrcaSlicer knows them by their place in the list.

## Measure your printer

Holes come out smaller than you drew them, and a lid that slides on one printer jams on another. Until you measure yours, FerusCAD takes
these values, and says so at every run:

| Value | What it is for | Default |
| --- | --- | --- |
| `press` | Goes in with force and stays | 0 mm |
| `snug` | Goes in by hand and holds | 0.1 mm |
| `sliding` | Moves freely, such as a lid | 0.2 mm |
| `loose` | Drops in, or turns with room to spare | 0.3 mm |
| `hole_allowance_mm` | Added across a round hole by `printer.hole` | 0.2 mm |
| `bed_mm` | The space to print in | 256 x 256 x 256 mm |

The first four are gaps on **one** side: a square peg of 10 mm slides in a hole of 10.4 mm.

The calibration plate shows the values of yours. **Nobody has printed it yet**, so trust the parts that you try with your own hands more
than its numbers. Measure a drill bit or a metal rod of 3 to 8 mm with a caliper first, and give that as `rod`:

```sh
feruscad calibrate rod=4.98mm
```

Open `out/calibration/calibration.3mf`. In the slicer, set its own corrections to 0 before you slice. OrcaSlicer calls them "Elephant foot
compensation", "X-Y hole compensation" and "X-Y contour compensation". Print all parts as they lie, without supports, and let them cool.

Put the key and the rod in from the side with the numbers. The slots for the key are in the two rows at the back, and the round holes
for the rod in front of them.

| Value | How to find it |
| --- | --- |
| `press` | The tightest slot that takes the end of the key with force, and holds it when shaken |
| `snug` | The tightest slot that takes the key by hand, and holds it when you turn the plate over |
| `sliding` | The tightest slot where the key slides through with a light push |
| `loose` | The first slot where the key has room to move |
| `hole_allowance_mm` | The tightest round hole that the rod goes through without force |

Each value is the number at the slot or hole, divided by 100. Slot 15 is 0.15 mm. Only `press` may be less than 0.03 mm, and no value may
be smaller than the one above it. [Printers](printers.md#print-the-calibration-plate) says what the seven small feet are for.

Write what you found into a file `printer.json` beside your models, with the size of your bed. `feruscad init --list` shows printers whose
bed is known already, and with `--printer` in place of `--list` it writes the file for one of them, without any of the values above. The numbers here are only an example:

```json printer.json
{
  "format": "kit-printer",
  "version": 1,
  "name": "my printer, 0.4 mm nozzle, PLA",
  "bed_mm": { "width": 220, "depth": 220, "height": 250 },
  "fits_mm": { "press": 0, "snug": 0.05, "sliding": 0.15, "loose": 0.25 },
  "hole_allowance_mm": 0.15
}
```

```sh
feruscad check bitstand.fcad
```

```text
printer "my printer, 0.4 mm nozzle, PLA" from printer.json, which lies beside the model
part stand: size (80.7mm, 18.45mm, 25mm), from (-40.35mm, -9.225mm, 0mm), volume 32531.498mm3, rough solid mass 40.3g
..
note nobody has measured these values of the printer, so they are defaults: first_layer.relief_mm, first_layer.height_mm [evidence: none]
..
ok, ..
```

The stand got narrower, since the holes need less room now. So the files from before are stale: `export` again. What you leave out of
the profile stays a default, and the note names it. Every command uses this file by itself for the models beside it, and says so in the first
line. For another printer, nozzle or material make another file, and name it with `--printer other.json`.

## Go on

- [quick.md](quick.md) explains a larger part line by line, with the usual traps and the calls that most parts need
- [recipes.md](recipes.md) has short programs to copy: lids, screw holes, hinges, letters, gears
- [language.md](language.md) has the whole language
