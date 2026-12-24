# Break three pieces to know your prints

How much a part carries depends on your plastic, your printer and your settings as much as on its shape. This test takes one
evening, a kitchen scale and a bucket. It tells you what your prints break at, and how far a calculated answer is off for you.

**Nobody has done this test with these pieces yet.** The weights below come from a calculation and from bars that others broke.

You need a printer, a kitchen scale, a bucket with a handle, about 12 kg of water, strong string, a ruler, two tables or chairs of
equal height, two screws of 4 mm and a board to screw into. Wear safety glasses.

## Print the pieces

```sh
. scripts/env.sh
blood build loadtest.main --release -o build/loadtest
build/loadtest export --out out/loadtest
```

Open `out/loadtest/loadtest.3mf`. It holds three pieces:

| Piece | Size | What it shows |
| --- | --- | --- |
| `bar-lying` | 120 x 10 x 4 mm, lies on the bed | How strong your prints are along the layers |
| `bar-standing` | the same bar, 120 mm tall | How well the layers hold on to each other |
| `bracket` | arm of 4 mm, 45 mm from its plate to the string, inner corner with a radius of 3 mm | A real shape, pulled open at its corner |

- Print **three of each**, and five if you can. Two equal prints often differ by 10 %, and sometimes by half
- Take a fill whose lines **cross from layer to layer**, as most slicers do on their own. PLA and PETG with all lines across the pull broke at less than half the load
- Use the plastic, the layer height and the temperature that you use for real parts, but fill them to **100 %**. Then the
  test says something about the plastic, and not about a pattern of infill
- Leave the pieces the way they lie. The standing bar needs its brim. Cut it off with care, since a nick makes the bar weaker
- Let them lie for a day in the room where you test them

## Load a bar

1. Put two tables side by side with a gap of exactly **100 mm**. Lay the bar flat over the gap, so that the side of 10 mm lies on the tables
2. Tie a loop of string around the middle of the bar and hang the bucket on it, about 5 cm above the floor. Put a towel below
   it. Keep your feet and your face away, because PLA breaks at once and throws splinters
3. Weigh the empty bucket with its string. Measure how far the middle of the bar is above the floor
4. Pour in water, **half a kilogram** every ten seconds, without a jerk. Weigh each portion before you pour it
5. At 2 kg in all, measure again how far the middle has gone down
6. Go on until the bar breaks or touches something. Write down the weight of bucket and water, and look at the break

If a bar bends so far that it slips through the gap, write down that weight and "did not break".

## Load the bracket

Screw its plate to the board with both screws, with the arm **below**, and fix the board upright to a table. The heads of the
screws press the plate on, but not so hard that they dent it. Hang the bucket on the arm right behind its lip, 45 mm from the plate.
Load it like the bars.

## Write this down

For every piece, also for those that broke early or in an odd place. Results without these lines cannot be compared later:

```text
piece, number, date:
plastic, maker, color, how old and how dry:
printer, nozzle, layer height, temperature of nozzle and bed, speed, fan:
walls, infill:
measured width and thickness in the middle, mm:
room temperature:
way down at 2 kg, mm:
weight at the break, kg, and how long the loading took:
where it broke, and whether the break runs along a layer:
```

## Compare with the answer

A bar of this size on a gap of 100 mm has **9.2 MPa** at its lower side for each kilogram. For other sizes in mm:

```text
stress in MPa     = 14.7 x kg x gap / (width x thickness x thickness)
stiffness in MPa  = 2.45 x kg x gap x gap x gap / (width x thickness x thickness x thickness x way down)
```

| Piece | A careful answer, PLA | Where bars of others broke, PLA | The same, ABS |
| --- | --- | --- | --- |
| `bar-lying` | 4.7 kg | 10 to 11 kg | 6 to 7 kg |
| `bar-standing` | 2.8 kg | 4.6 to 5.5 kg, only 2 kg with layers of 0.4 mm | 2.6 kg |
| `bracket` | 2.8 kg | nobody has broken one | nobody has broken one |

The careful answer lets the stress grow to what PLA takes in a plain pull, 43 MPa along the layers and 26 MPa across them. Bars that bend
take about twice that, since only their outside is pulled so hard. PETG is not in the table: we found no plain bar of it that was bent
until it broke, with all its sizes.

- **Broke above the careful answer:** as it should be. Divide both weights. That is how much your parts have in reserve when they bend.
  A part that is pulled straight has none of this reserve
- **Broke below it:** do not trust any calculated answer for this plastic and these settings. A standing bar that breaks early
  has layers that do not hold on to each other: print hotter, with less fan, or dry the plastic
- **Bends more than the stiffness of the plastic says:** the plastic is softer than its data sheet, or the print is not filled

## Test a load that stays

A load that a part takes for a minute may break it within weeks. If your part has to hold something for good, hang **a quarter of the weight** that
broke the first bars on a new one. Write down how far it has gone down after a minute, an hour, a day and a week. Printed PLA and PETG went down about
twice as far in a week as in the first two hours, and had not stopped. **The longest test of a printed bar that we trust took 170 hours, so nothing here rests on more than a week.** Do this in the warmest place where the
part will be: at 60 °C, PLA breaks under loads that it holds for hours at 40 °C.
