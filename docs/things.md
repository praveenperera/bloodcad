# Things that are not printed

A phone, a coin, a battery, a motor, a screw, the edge of a desk: something you bought or already have, which a printed part has to fit.
Add a stand-in for it to the design. No file for the printer gets it, and every check of the fit looks at it.

- [Add a thing](#add-a-thing), also [from a file](#from-a-file), and [several of the same](#several-of-the-same)
- [Room around it, or a grip](#room-around-it-or-a-grip)
- [In and out](#in-and-out): does it come out, and does it rest
- [A thing that stays](#a-thing-that-stays): a wall with screws in it, a desk
- [A part around something you bought](#a-part-around-something-you-bought): sizes from its maker's STEP file
- [Sizes of common things](#sizes-of-common-things): bank card, coins, batteries, memory cards, USB plugs, screws, tape
- [Where it shows](#where-it-shows): files, pictures, facts

## Add a thing

`design.thing(name, solid, options)` takes a solid where it is in the finished object:

```blood
let tray = design.part("tray", tray)?
let phone = design.thing("phone", phone, .{ around: .Room(.Gap(0.4)) })?
design.rests_on(phone, tray)?
design.play(phone, .Along(cad.Z_AXIS), .AtLeast(60.0))?
```

Now `check` fails if the tray reaches into the phone, has less than 0.4 mm of air on some side, or keeps it from coming out by 60 mm.

A simple shape is enough: a box or a cylinder with the largest sizes, measured on the thing itself. Model what the part touches or
goes around, such as buttons and plugs, and leave out the rest.

| Option | Default | Meaning |
| --- | --- | --- |
| `place` | no move | Moves the solid to where the thing goes. It may only turn and move |
| `copies` | `.One` | [Several of the same](#several-of-the-same) |
| `around` | `.Touch` | [How close parts may come](#room-around-it-or-a-grip) |
| `color` | gray | Its color in the pictures, such as `.Some(cad.Color.hex("#C9A24A")?)` |

The name follows the rules for the id of a part, and no part may have it too. `clearance`, `rests_on`, `play` and movements take what `thing` returns, as they
take a part. Do not add a stand-in with `design.part` behind a switch: a file for the printer could get it.

## From a file

A solid also comes from an STL file, such as a scan or a model that somebody shared. `scan: d.file("scan.stl")` goes into `sizes`, and into `build`:

```blood
let scan = cad.read_stl(sizes.scan.bytes())?.to_solid()?
let grip = design.thing("grip", scan)?
```

From the STEP file of a maker, a body goes in by its name. `./bloodcad.sh step motor.step` [lists the names](step.md#what-is-in-a-file):

```blood
let motor = files.read_step(sizes.motor.bytes())?.body("motor")?.placed()?[0].clone()
let motor = design.thing("motor", motor)?
```

`build` then also lists `cad.ImportError` after `fails`, and for STEP `files.StepMissing`. For an STL file that is not closed, see [inspect.md](inspect.md). [A part around something you bought](#a-part-around-something-you-bought) is a whole example.

## Several of the same

A row of batteries, or a stack, each one `step` from the one before it:

```blood
let batteries = design.thing("battery", battery, .{ copies: .Row { count: 4, step: cad.v3(15.0, 0.0, 0.0) } })?
```

A place for each, such as four screws:

```blood
let corners: Vec<cad.Affine> = [cad.Affine.shift(cad.v3(x, y, 0.0)) for (x, y) in [(-20.0f64, -10.0f64), (20.0, -10.0), (-20.0, 10.0), (20.0, 10.0)]]
let screws = design.thing("screw", screw, .{ copies: .At(corners) })?
```

The copies are `battery-1`, `battery-2` and so on in all messages. `batteries` stands for all of them. For one of them, `batteries.body_at(point)` takes a point inside of it.
There can be up to 500. Copies may touch each other, and not overlap. A line about several of them tells of the worst one, and counts the others.

## Room around it, or a grip

| `around` | Printed parts |
| --- | --- |
| `.Touch` | may touch it, and not reach into it |
| `.Room(.Sliding)`, `.Room(.Gap(0.4))` | keep this much air on every side, given as a [fit](models.md#fits). A thing that lies on a part is measured where it is with that much air under it, so a round trough or a slope below it takes none of its room |
| `.Grip(0.3)` | may reach up to 0.3 mm below its surface, for a clamp that bends open, or for something soft |

A thing that a part grips counts as held: `play` finds that it does not move, and in a movement both go together, unless `touches` names them.
To check one exact gap, use `clearance`, which looks at every copy. A press fit is for printed parts.

What the messages mean:

```
  FAIL overlap holder, tealight-1: 2.2 mm3 (must be at most 0) of shared material in the finished object, ...
  FAIL room holder, tealight-4: 0.12 mm (must be at least 0.48) of air at (63.4, 0, 11), the least around tealight. ...
```

The first one says that the holder reaches into a tealight. The second one asks for more air at that place. The limit is 0.02 mm below the room, since
round faces are made of flat facets.

## In and out

- `design.play(lights, .Along(cad.Z_AXIS), .AtLeast(60.0))?`: they all come out upward by 60 mm, or are free before that. See [how far a part can go](models.md#how-far-a-part-can-go)
- `design.rests_on(lights, holder)?`: each copy lies on the holder or on another copy, and none hangs in the air
- A [movement](models.md#parts-that-move) takes a thing like a part, for a way with turns, or for a phone that slides in under a hook. Its things sink onto the
  parts too, so name those that a hand holds in `holds`

## A thing that stays

A wall, or the edge of a desk, is a thing without a movement. Add a box for the piece of it that your part comes near, and nothing else is needed. One thing may be inside of another, so
screws go into their wall as they are. `check` tells of it in a line that passes, such as `ok   overlap wall, screw-1: 100 mm3`, as only you know whether the
two belong there:

```blood
let wall = design.thing("wall", wall)?
let screws = design.thing("screw", screw, .{ copies: .At(both) })?
design.rests_on(plate, screws)?
design.play(plate, .Along(cad.Z_AXIS), .Free)?
```

- A part still must not reach into the wall or into a screw
- The wall holds the screws that are in it, so `play` finds that they do not move, and in a movement they stay together
- In a movement, name what stays in `holds`: `lift.holds(wall)?`. All others sink onto what is held
- For a clamp on the edge of a desk, give the desk `around: .Grip(0.3)`. For a gap to the wall, ask for `clearance`

## A part around something you bought

Makers of motors, sensors and bearings offer a STEP file of each. Do not open it, since it has thousands of lines of
numbers. [One command](step.md#what-is-in-a-file) lists its bodies, holes and shafts with their sizes and places: `./bloodcad.sh step motor.step`.

1. **Model with those numbers**, in the places of the file
2. **Add the thing itself**, read from the file, and ask for the room that a [fit](printers.md) needs, such as 0.3 mm to drop over it. An M3 screw goes
   through a hole of 3.4 mm, and a threaded hole is in most files as wide as its core, such as 2.5 for M3
3. **Measure what you bought.** Makers change parts, and the file has the size that they aim for

A cap over the front of the motor from `verify/samples/motor.step`, open below:

```blood
fn cap() -> cad.Solid fails { cad.ShapeError, cad.FeatureError } {
    // from the file: the body, where it ends, the ring on it, and how far its screw holes are apart
    let (side, front, ring, apart) = (42.3f64, 40.0f64, 22.0f64, 31.0f64)
    let (room, wall) = (0.3f64, 3.0f64)
    let inside = side + 2.0 * room
    let block = cad.box(inside + 2.0 * wall, inside + 2.0 * wall, 20.0, .Center(cad.v3(0.0, 0.0, front + wall - 10.0)))?
    let s = cad.cut(block, cad.box(inside, inside, 17.0, .Center(cad.v3(0.0, 0.0, front - 8.5)))?)?
    s = cad.drill(s, .{ at: cad.v3(0.0, 0.0, front), radius: ring / 2.0 + room })?
    for x in [-apart / 2.0, apart / 2.0] {
        for y in [-apart / 2.0, apart / 2.0] { s = cad.drill(s, .{ at: cad.v3(x, y, front), radius: 1.7 })? }
    }
    s
}
```

In `build`, with `motor: d.file("motor.step")` in `sizes`, and a line for `files` like that for `cad` in the `deps` of `package.blood`:

```blood
let cap = design.part("cap", cap()?, .{ print: cad.Affine.turn(180.0, cad.Axis { direction: cad.X_AXIS }) })?
let motor = files.read_step(sizes.motor.bytes())?.body("motor")?.placed()?[0].clone()
let motor = design.thing("motor", motor)?
design.rests_on(cap, motor)?
design.clearance(motor, cap, .Gap(0.3), .{ pull: cad.v3(0.0, 0.0, 0.5) })?
design.play(cap, .Along(cad.Z_AXIS), .Free)?
```

The cap lies on the motor, so the gap is measured with the cap lifted by 0.5 mm.

## Sizes of common things

In mm, from the standard or a maker. Where the source gives a range, this is the largest, which is what a holder has to take. Add the [room](#room-around-it-or-a-grip) to it.

| Thing | Size | Source |
| --- | --- | --- |
| Bank card, credit card, ID card | 85.6 x 53.98 x 0.76. Raised digits make it thicker | ISO/IEC 7810, size ID-1 |
| Euro coins, across x thick | 2 euro 25.75 x 2.2, 1 euro 23.25 x 2.33, 50 cent 24.25 x 2.38, 20 cent 22.25 x 2.14, 10 cent 19.75 x 1.93, 5 cent 21.25 x 1.67, 2 cent 18.75 x 1.67, 1 cent 16.25 x 1.67 | [European Central Bank](https://www.ecb.europa.eu/euro/coins/common/html/index.en.html) |
| US coins, across x thick | dollar 26.49 x 2, half dollar 30.61 x 2.15, quarter 24.26 x 1.75, dime 17.91 x 1.35, nickel 21.21 x 1.95, penny 19.05 x 1.52 | [US Mint](https://www.usmint.gov/learn/coins-and-medals/circulating-coins/coin-specifications) |
| AA battery (LR6) | 14.5 across, 50.5 long with its tip | [Energizer E91](https://data.energizer.com/pdfs/E91NA0426.pdf) |
| AAA battery (LR03) | 10.5 across, 44.5 long with its tip | [Energizer E92](https://energizer.com/wp-content/uploads/2025/01/ENR-max-aaa.pdf) |
| 9V battery (6LR61) | 26.5 x 17.5 x 48.5 with its terminals, 46.4 without | [Energizer 522](https://data.energizer.com/pdfs/522.pdf) |
| CR2032 button cell | 20 across, 3.2 thick | [Energizer CR2032](https://energizer.com/wp-content/uploads/2024/09/cr2032.pdf) |
| 18650 cell | 18.4 across, 65 long. Others differ, and one with a protection circuit is longer | [Samsung INR18650-30Q](https://e2e.ti.com/cfs-file/__key/communityserver-discussions-components-files/196/INR18650_2D00_30Q_5F00_datasheet.PDF) |
| SD card | 32 x 24 x 2.1 | [Kingston](https://www.kingston.com/datasheets/sdcs2_en.pdf), the adapter |
| microSD card | 15 x 11 x 1 | [Kingston](https://www.kingston.com/datasheets/sdcs2_en.pdf) |
| USB-A plug | metal 12.1 x 4.6, at least 11.75 long. Its grip is up to 16 x 8 | [USB 2.0](https://www.usb.org/document-library/usb-20-specification), figure 6-9 |
| USB-C plug | metal 8.28 x 2.43, 6.75 long. Its grip is up to 12.35 x 6.5 near the metal | [USB Type-C 2.0](https://www.usb.org/sites/default/files/USB%20Type-C%20Spec%20R2.0%20-%20August%202019.pdf), figure 3-3 |
| Socket head screws, head across x high | M2 3.8 x 2, M3 5.5 x 3, M4 7 x 4, M5 8.5 x 5, M6 10 x 6, M8 13 x 8 | ISO 4762, from [Misumi](https://us.misumi-ec.com/blog/metric-socket-head-cap-screws-dimensions/) |
| Hex nuts, across flats x high | M3 5.5 x 2.4, M4 7 x 3.2, M5 8 x 4.7, M6 10 x 5.2, M8 13 x 6.8, as in `cad.hex_nut` | ISO 4032 |
| Packing tape | core 76.2 inside, 48 wide. Measure the roll across | [3M Scotch 311+](https://multimedia.3m.com/mws/media/2365602O/3m-scotch-box-sealing-tape-311.pdf) |

What is not here, look up at its maker, or measure it. Do not take a size from memory.

## Where it shows

- `check` lists it below the parts: `thing tealight: not printed, 5 of 38 x 38 x 17 mm, with 0.5 mm of room`
- `export` writes each copy to `things/`, at its place in the finished object. The 3MF files, `parts/` and `assembled/` have only what prints
- `pictures/assembled.png` and the overview show it in its own color, with gray instead of yellow where it is cut, and `pictures/assembled-parts.png` shows the same without it
- [Facts](facts.md) know it by name: `gap holder tealight min 0.2`, `free tealight slide 0 0 60`, or `tealight-3` for one of them. Nobody can ask for its
  overhang or how it lies on the bed
- In a test, `made.solid("tealight-3")?` gives one copy

`models/tealights/` is a whole example: a holder for a row of tealights, checked with five of them in it.
