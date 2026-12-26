# What to print and break

Sums, simulation and the bars of others leave questions open that only a break answers. This is a plan for one person
with a printer, a scale and some evenings. **Nobody has printed or broken any of these pieces yet**, and every load
below comes from a calculation.

The question is always the same: does a piece bear at least what FerusCAD says it holds? One piece that breaks below
that is worth more than twenty that do not.

## If you have one evening only

Print five `bar-upright` and five `groove-upright` in one filament, on two plates, and break all ten the same evening.
That takes about 60 g of filament and four hours of printing. Both are estimates from the volume of the pieces.

It is the evening that is worth the most, because a notch that opens the layers is the one place where FerusCAD says
`holds` and nobody has published a break. The plain bars show what your print bears without a notch, so the notch is
measured against your own printer and not against a data sheet.

## What is open, most important first

| | Question | Why no one else answers it | Pieces | If it goes well | If it does not |
|---|---|---|---|---|---|
| 1 | Do notches and corners that open the layers hold as much as calculated? | Every published bar with a notch had it inside the layers | `bar-upright`, `groove-upright`, `round-groove-upright`, `corner-upright`, `round-corner-upright` | The careful end stands for such places | Each `holds` at an inner edge across layers is unsafe. The limit there has to come down |
| 2 | What do layers bear for weeks? | The longest test of a print is a week, and none pulls layers apart | `bar-upright`, `groove-upright` | An answer for loads that stay is possible for this filament, up to the time tested | Such an answer stays `not supported`. That is what it is today |
| 3 | Do the numbers of a data sheet fit your printer? | Makers do not say how their bars were loaded, how many there were, or what the ± means | `pull-flat`, `pull-upright` | Data sheets may carry a `holds` | They may not without a test of your own |
| 4 | Do two PLA Pro differ as their data sheets say? | Nobody tested both on one printer | the pieces of 1 and 3 in both | Answers have to name the product, as they do | Then the data sheets are what is wrong, since the pieces are the same |
| 5 | Does a whole part with a rib and screws hold as calculated? | No published part gives the strength of its own plain bars | `shelf-bracket` of `../cases` | The model stands for more than bars | Look where it broke: at a screw, along a layer or at the rib |
| 6 | What does a filling of 20 % take away? | Published parts with a filling give no strength of their own | `bar-flat`, `shelf-bracket` once more with 20 % | The model of the walls is careful enough | A part that is not full may get no `holds` |
| 7 | Is a part as stiff as calculated? | It costs nothing, since each bar above bends anyway | all bars | The range of the movement is right | The stiffness of the data sheet is not that of your prints |

## Filaments

Take two products that both call themselves PLA Pro and publish different numbers for bars that were printed full and
pulled in both directions:

| | Along the layers | Across them | Source |
|---|---|---|---|
| PolyLite PLA Pro | 49.8 ± 0.4 MPa | 36.5 ± 0.6 MPa | [data sheet V5.5](https://cdn.shopify.com/s/files/1/0548/7299/7945/files/Polylite_PLA_Pro_TDS_EN_V5.4.pdf) |
| Overture PLA Professional | 36.3 ± 0.8 MPa | 29.7 ± 1.2 MPa | [data sheet V5.1](https://overture3d.com/cdn/shop/files/OVERTURE_PLA_PROFESSIONAL_TDS_EN_V5.1_b6097b34-61cd-4f4c-9f6e-260f44e22ebe.pdf) |

One spool of each, in the same color if both have it, from one batch. Dry them in the same way, and write down how.

**Copy the name from the spool letter by letter, and the batch too.** Polymaker is replacing PolyLite PLA Pro by a weaker
recipe that is called Polymaker PLA Pro. That is another product, and its results never count for PolyLite PLA Pro. Two
batches of one name may differ as well.

## How to print

- As the files lie: `z` points up. `-upright` stands on the bed, `-flat` lies on it. Turning a piece answers another
  question
- `../cases/shelf-bracket.stl` is the one that has to be turned: lay it on its side, so that its `y` points up
- Layers of 0.2 mm, lines of 0.4 mm, 100 % filling with lines that cross from layer to layer, 3 walls. The settings that
  you use for parts otherwise, the same for all pieces
- All pieces of one kind and filament on **several plates**, not one. Pieces of one plate share its luck
- A brim for what stands. Cut it off without a nick
- Give each piece a number in the order of the printing, and **draw lots** for the order of the breaking
- One day in the room before the test. Measure width and thickness where it will break, with calipers, to 0.05 mm

## How many

| Evening | Pieces | For each filament |
|---|---|---|
| 1 | `bar-upright`, `groove-upright`, `corner-upright` | 5 of each |
| 2 | `pull-upright`, `pull-flat` | 5 of each |
| 3 | `round-groove-upright`, `round-corner-upright`, `bar-flat` | 5 of each |
| 4, then weeks | the load that stays, below | 9 `bar-upright` and 9 `groove-upright` |
| 5 | `shelf-bracket`, and with 20 % filling `shelf-bracket` and `bar-flat` | 3 of each |

Five pieces show whether something is badly wrong. They do not show that it is right: if none of 5 breaks too early, up
to 45 of 100 still may, and with 10 pieces up to 26 of 100. So look at **how far above** the promised load they break.
All five more than 1.5 times above it is a good result. One within a tenth of it asks for ten more pieces.

## How to load

Wear glasses. PLA breaks at once and throws splinters. Keep feet and face away from what hangs.

- **Bars:** two edges with a gap of exactly 70 mm, for instance two tables. Lay the bar across with the notch **below**.
  Hang a bucket from a loop of string around the middle. A strip of 2 mm sheet metal or a coin between string and bar
  keeps the string from cutting in
- **Corners:** screw the foot to a board, or hold it with two clamps right beside the wall. Fix the board upright, so
  that the wall of the piece points away from it like a shelf. Hang the bucket on the last 4 mm of the wall
- **Pulled pieces:** a screw of up to 7 mm through each eye. Hang the piece from a beam, and pull with a luggage scale that
  keeps its highest number, or hang the bucket. More than 25 kg is awkward in a bucket: use a board as a lever with
  the piece at a fifth of its length, and write down both lengths
- Pour water, half a kilogram every ten seconds, without a jerk, until it breaks. Weigh the bucket afterwards
- At a third of the expected load, measure how far the piece has moved. A photo with a ruler behind it is enough

## The load that stays

Break five plain pieces first and take the mean. Then hang bottles of water on new pieces, on both filaments:

| Share of the mean | `bar-upright` | `groove-upright` |
|---|---|---|
| a half | 3 | 3 |
| a third | 3 | 3 |
| a fifth | 3 | 3 |

- A piece with a notch gets the share of the mean of its **own** kind
- Look after 1 minute, 10 minutes, an hour, a day, and then once a day. Write down the height of the middle and the
  temperature of the room. A phone that films the row finds the hour of a break
- Go on for at least **six weeks**, and leave standing what has not broken. Each week more is a week for which an answer
  becomes possible, and nothing beyond it ever does. A year is not known from six weeks
- The warmest hour counts, not the mean of the room. One bar more of each kind in the warmest place of the house is
  worth more than three more on the table
- A share at which one of three broke carries no answer. The next lower share does, if all three still hang

## What to write down

One line for each piece, also for those that slipped or broke in an odd place. Say why a piece does not count
**before** you look at its number.

```text
piece, number, plate, date of printing and of breaking:
product exactly as on the spool, color, batch or number of the spool, how it was dried:
printer, nozzle, layer height, heat of nozzle and bed, speed, fan, walls, filling:
width and thickness where it broke, in mm:
temperature of the room:
movement at which load:
load at the break in kg, and how long the loading took:
where it broke, and whether the break runs along a layer:
```

## What to expect

The load in kg at which FerusCAD's rule stops saying `holds` with a safety of 1, and the load at which the calculated
stress reaches the mean strength of the data sheet. With the usual safety of 2 a `holds` ends at half of the first
number.

Nobody has published a broken bar with a notch that opens the layers. So a sharp inner edge across them counts with ten times
the stress 0.25 mm beside it, and a `holds` ends far below the load that most likely breaks the piece. **These pieces
measure the ten**: the two with a sharp edge beside `bar-upright` say how much of it is needed.

| Piece | Stress for each kg | PolyLite PLA Pro: holds up to / mean | Overture PLA Professional: holds up to / mean |
|---|---|---|---|
| `bar-upright` | 6.1 MPa across layers | 4.0 / 6.0 kg | 3.2 / 4.9 kg |
| `groove-upright` | 8.2 MPa across, 0.25 mm from the edge. Counts as 82 for a `holds` | 0.30 / 4.5 kg | 0.24 / 3.6 kg |
| `round-groove-upright` | 9.3 MPa across | 2.6 / 3.9 kg | 2.1 / 3.2 kg |
| `corner-upright` | 10.6 MPa across, 0.25 mm from the edge. Counts as 106 for a `holds` | 0.23 / 3.4 kg | 0.19 / 2.8 kg |
| `round-corner-upright` | 8.9 MPa across | 2.7 / 4.1 kg | 2.2 / 3.3 kg |
| `bar-flat` | 6.1 MPa along layers | 5.4 / 8.2 kg | 4.0 / 5.9 kg |
| `shelf-bracket`, 32 mm out | 9.7 MPa along, 0.25 mm from the edge | 3.4 / 5.1 kg | 2.5 / 3.7 kg |
| `pull-upright` | 1.7 MPa across | 14 / 21 kg | 12 / 17 kg |
| `pull-flat` | 1.7 MPa along | 20 / 29 kg | 14 / 21 kg |

What follows from a result:

- **A piece breaks below "holds up to"**: that is a wrong `holds`, and one is enough. Send the line of the table, the
  piece and a photo of the break. If it was a pulled or plain piece, the data sheet does not fit this print. If only
  pieces with a groove or a corner do it, the measure of FerusCAD at such places is wrong
- **All plain pieces break above the mean, bent ones at 1.5 to 2 times it**: as with the bars of others, since bending
  pulls hard at one side only
- **`groove-upright` or `corner-upright` breaks near its mean or above it, with a clean print**: the stress 0.25 mm beside the
  edge tells the load, and the ten could come down to what the weakest piece needs. For each piece that is its mean load over
  the load that broke it, and below 1 the edge takes nothing away
- **It breaks far below its mean**: that share is how many times the edge has to count. At 0.45 kg `groove-upright` would need
  all of the ten
- **`groove-upright` breaks at the same load as `round-groove-upright`, or later**: the sharp edge counts for too much
- **The ratio of both filaments**: the data sheets say 1.23 across the layers and 1.37 along them. With 5 pieces of each
  a mean is sure to about 5 to 10 %, so 1.0 and 1.23 can be told apart, and 1.2 and 1.23 cannot
- **Movement**: for each kg, `bar-flat` and `bar-upright` go down by 0.47 mm if the plastic has 2700 MPa. Twice that
  means the stiffness of the data sheet does not fit

## Afterwards

The numbers go into a file like `../published/broke.txt`, one row for each piece and filament, with the pulled pieces
as the plain bars. `strength-judge broke FOLDER` then says for each piece whether it broke at a load that gets a
`holds`. Hanging loads go into the profile of the filament, each with its hours, its temperature and whether it broke.

## Files

`NAME.stl` is what to print, `NAME.geo` the text that made it (`strength-judge make bench`), `NAME.txt` the load as a
case for a solver and `NAME.expected` what the simulation found for 10 N. The two pulled pieces need no simulation:
what counts is the 2.4 x 2.4 mm in their middle.
