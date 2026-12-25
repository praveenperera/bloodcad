# Check a file against the request

`check facts` measures finished files against the numbers of a request. You write each fact as one short line, and it
says what the file has and where it is wrong. There is no program to write or to build for a part. It reads the files that will be
printed, not the model, and those of other programs too.

The program is `build/check`, which `bloodcad.sh new` has built already. This is the whole way with the starter, in a clone of
this repository, such as the folder `bloodcad` of your designs:

```sh
cd bloodcad
. scripts/env.sh
mkdir -p build out
blood build check.main --release -o build/check     # once, for all parts
blood build starter.main --dev -o build/starter
build/starter export --out out/starter
cat > out/box.txt <<'END'
# a box of 60 x 40 x 25 mm with a lid that drops in
part base
bounds -30 -20 0 to 30 20 25
volume 60*40*25-56*36*23
bodies 1
tunnels 0
solid at 0 0 from 0 to 2
hole rect 56 36 at 0 0 from 2 to 25 flat
solid along x at 0 10 from +-28 to +-30
part lid
bounds -30 -20 21 to 30 20 27
post rect 55.6 35.6 at 0 0 from 21 to 25 flat
overhang max 0
gap base lid 0
gap base lid 0.2 when lid slide 0 0 2
free lid slide 0 0 40
stopped lid slide +-1 0 0 after 0.2 within 0.05
END
build/check facts out/starter out/box.txt
```

```
ok      8 base: hole rect 56 36 at 0 0 from 2 to 25 flat
          at 0, 0 from 2 to 25
ok     15 gap base lid 0.2 when lid slide 0 0 2
          base and lid are 0.2 mm apart at 27.8, -17.9, 25
all 16 facts hold
```

Each answer has the number of its line. A fact that does not hold says what is there instead. `-` in place of the file reads the lines from
standard input:

```sh
echo 'solid at 0 0 from 0 to 3' | build/check facts out/starter/parts/base.stl - || test $? = 1
```

```
FAIL    1 solid at 0 0 from 0 to 3
          on the line at 0, 0, material does not go from 0 to 3. The nearest material goes from 0 to 2
1 of 2 facts do not hold
```

The exit status is 0 when all facts hold and 1 when one does not. It is 2 when a file or a line cannot be read. Then nothing is measured,
and the message shows every such line, the place in it and a line that is right. That each part is closed and clean is always the first fact.

## The files

| File | Its parts |
| --- | --- |
| An STL file, binary or text | One, with the name of the file |
| A 3MF file | One for each mesh, with the names in the file, where they lie on the plate |
| The folder that `export` of a model writes | All parts, at their places in the finished object |
| Another folder | One for each STL file in it, or for each 3MF file |

With several parts, `part lid` comes before the lines about the lid. `gap`, `free` and `stopped` name their parts themselves.

## How to write a line

- Sizes are in mm and degrees, without units. A `#` starts a comment.
- `at` has two numbers, the place of a line along z: x and y. `from` and `to` are heights on it. With `along x` these are y and z, and x.
  With `along y` they are x and z, and y. Solid lines, holes, threads and gears all work this way.
- A number can be a calculation without blanks: `45-3*cos(30)`, `pi*4*4`, `sqrt(2)`. Angles are in degrees.
- Write all numbers of the request before you look at the answers, with the numbers of the request and not those of the model.

One or several of these in full: `scripts/guide.sh 'facts hole gap'`.

| Line | It says | For example |
| --- | --- | --- |
| `part NAME` | The lines below are about this part, up to the next `part`. `part a, b` asks the same of each. `part a + b` measures both as one, for a hole or a room that two halves share | `part bottom + top` |
| `body NAME at X Y Z` | Names the separate body of the part that has material at this place, for parts that print in one piece | `body lever at 40 0 4` |
| `within MM` | The tolerance of all lines below. Without it, it is 0.1 mm | `within 0.05` |
| `bounds X Y Z to X Y Z` | The lowest and highest corner | `bounds -32 -58 0 to 32 32 16` |
| `size X Y Z` | The same without the place | `size 64 90 16` |
| `volume MM3` | Also `volume A to B`, `min A` and `max A`. The tolerance is 1% | `volume 48588 within 0.5%` |
| `bodies N` | Separate bodies | `bodies 1` |
| `tunnels N` | Ways through the material: a plate has one for each hole, a ring has one, a blind hole is none | `tunnels 5` |
| `solid at X Y from Z to Z` | Material on this line starts and ends there, which gives the place and thickness of walls and floors. Also `solid at X Y Z`: there is material at this place, and `solid from X Y Z to X Y Z`: along a slanted line | `solid along x at 5 10 from -45 to -43, 43 to 45` |
| `air at X Y from Z to Z` | The same for air. The end `out` is outside of the part | `air at 0 20 from 3 to out` |
| `hole d D at X Y from Z to Z` | The wall of a hole: only air inside and only material around it, all the way from one height to the other. Beyond an end, a part of the wall may go on. Where the end is a slope or a curve, any height on it is right. `flat`: one end is closed and level. `through`: nothing is in the way in the whole part. `ring`: a groove around something, so its middle is not looked at. `d D to D` widens or narrows evenly, as a countersink does. With the end `out`, any end is right. Without `from`, the hole may lie at any height | `hole d 4.4 at +-26 -51.5, +-26 26 from 5.4 to 26.6 through` |
| `post d D at X Y from Z to Z` | The same the other way round: a pin, a disk, a rounded corner or the outside of a whole plate. It may be hollow, since only its outside counts | `post rect 64 90 corner 6 at 0 -13 from 0 to 16` |
| `wall MM at X Y Z` | The material at this place is so thick, measured square to its nearest surface. `wall min MM` without a place: no wall of the part is thinner | `wall 2 at 0 25 36.9, 20 0 37.6` |
| `face at X Y Z facing z` | The surface goes through this place. `facing` is the way out of the material, `z`, `-z` or a direction as `1 0 1`, within 1 degree | `face at 15 0 10.8 facing z` |
| `edge round R at X Y Z` | The edge that would be at this place is rounded with this radius. `edge bevel C`: it is cut off, C mm on each side. `edge sharp`: neither, and two faces meet there. For edges that are not square, `angle` has the angle between the faces | `edge round 6 at +-32 32 8` |
| `cut z AT area MM2 outlines N holes N` | What a cut at this height shows, or square to `x` or `y`. Any of the three may be left out. `from U V to U V` is how far it reaches. `within` takes % or mm2 for the area. Beside `from`, mm are for the reach | `cut z 1 area 3591 outlines 1 holes 5` |
| `farthest r R at X Y from Z to Z` | The surface between these heights that is farthest from the axis, as around the teeth of a gear | `farthest d 52 at 0 0 from 11 to 21` |
| `nearest r R at X Y from Z to Z` | The same for the nearest surface, as at the bottom of a thread | `nearest d 43 at 0 0 from 11 to 21` |
| `thread r R rise P wide W at X Y from Z to Z` | A right-hand ridge that is W mm wide along the axis, R mm away from the axis, and rises P mm for each turn. `left` and `starts N` for others. Each end may run out over a sixth of a turn. `turns N` asks for that many instead, anywhere between the two ends | `thread r 10 rise 6.283 wide 2.942 along x at -34 16 from -18 to 18` |
| `teeth N r R wide W at X Y from Z to Z` | Evenly spaced teeth, each W mm wide along the circle with this radius. `lean` has the degrees of slanted ones, right-handed unless `left` follows | `teeth 24 r 24 wide 2.942 at 0 0 from 11 to 21 lean 5.71` |
| `overhang max MM2` | The area that hangs more than 50 degrees from upright. `angle` sets others. A folder of `kit` knows which way each part prints. For other files it is `z`, unless `up -x` says more | `overhang max 130 up -z` |
| `bed min MM2` | The area that lies on the bed, the way the part prints or with the `up` that follows | `bed min 400` |
| `gap A B MM` | The smallest distance between two parts. Also `min MM`, `max MM` and `A to B`. `min 0` lets them touch but not overlap, and `gap all min 0` asks that of every two parts. Bodies count there once `body` has named them. `when` moves parts first | `gap worm wheel 0.08 to 0.25` |
| `free A turn DEG around z X Y` | The part moves that far without running into another one. `slide X Y Z` moves it straight, and more parts follow after a comma. `min MM` is the distance it keeps, `against B, C` leaves out the others, and `when` moves parts first | `free worm turn 360 around x -34 16, wheel turn -15 around z 0 0 min 0.05` |
| `stopped A slide X Y Z` | The part runs into another one on this way. `after A to B` is how far it gets, in mm or degrees. `against` and `when` as for `free` | `stopped lid slide +-1 0 0` |

These outlines work for `hole` and `post`:

| Outline | |
| --- | --- |
| `d D`, `r R` | A circle by its diameter or its radius |
| `rect U V corner R` | A rectangle, U mm along the first axis of the place and V mm along the second. `corner` rounds it |
| `slot U V` | The same with round ends |
| `hex S` | A hexagon, S mm between flat sides, two of which face along the first axis |
| `ellipse U V` | An ellipse, by its whole width and height |

These words change them:

| Word | |
| --- | --- |
| `turned DEG` | Turns the outline, from the first axis toward the second |
| `grown MM` | Moves its whole edge outward, or inward with a minus |
| `arc DEG` | Only so much of the edge has to be there in one piece, as for the 90 degrees of a rounded corner. The wall may go on past its ends where there is more of it. A notch less than about 0.8 mm wide in its end is not seen |
| `along x` | The hole lies along another axis, and `at` has the other two numbers: y and z for `x`, x and z for `y`. A slanted one has a direction, as `along 1 0 1`. Then `at` has three numbers, and `from` and `to` count from there. If it is not round, `wide X Y Z` says where its width points |

And these repeat a line:

| Word | |
| --- | --- |
| `at 5 10, 5 30` | At each of these places |
| `+-26` | At 26 and at -26, and a direction with `+-` follows its place |
| `times 4 step 0 15` | Four in a row, each 0, 15 further on |
| `times 6 around 50 0` | Six evenly around this place. `step 20` after it sets another angle between them, and `around z 50 0` turns lines along other axes too |

## Tolerances

| What | Without `within` |
| --- | --- |
| Places, widths, depths, walls, and `after` with a slide | 0.1 mm |
| `gap` | 0.05 mm |
| Volumes and areas | 1% |
| Angles: `facing` and `after` with a turn | 1 degree |

`within 0.05` at the end of a line changes the one of this line. On a line of its own, it changes that of all lines below it except for gaps, shares
and angles. `min`, `max` and `A to B` are exact limits.

The wall of a hole or a post is looked at all around, in steps of less than 0.8 mm, and over its full length. So `post d 40 at 0 0 from 0 to 5 within 0.05` also says that no
flat piece is more than 0.05 mm off the true circle. Models from `cad` stay within 0.05 mm. Files with coarser curves need more.

## What a wall is

`wall min MM` asks all of the part, or with `from X Y Z to X Y Z` a box of it. This is what it measures:

- **A way through a wall** begins at a place of the surface, goes straight in, and ends where it comes out of the material. It is one through a wall
  when it comes out nearly straight too, at most 40 degrees off. Its length is the thickness there.
- **In a dent** more than one way is straight. The bottom of a groove, the edge of a pocket and the corner of one have material more than halfway around
  them, and there each way between those of the faces beside it is straight. So the wall below a groove counts however steep its sides are, and so
  does the one between two pockets that stand corner to corner.
- **On a curve** too. An edge that turns by at most 50 degrees is part of a curve that the file has in flat pieces, and each way between those of its
  faces is straight there. A way that is quite straight at both ends always counts. So a pin is as thick as it is across, whatever number of flat
  pieces goes around it, and a low roof is as thick as it is below its ridge.
- **A tip is no wall.** Where two sides run together until they meet, each way has a thinner one further on, down to nothing. A way does not count
  when there is one further on, where its sides run together, that is thinner by at least 1 mm for each 10 mm in between. So the pointed end of a
  wedge, the point and the rim of a cone, the rim of a countersink that ends in a sharp edge, and the edge or corner where faces meet are no walls. A
  rounded or beveled edge of a plate is none either.
- **What does count** beside a tip: the end of a wedge that is cut off blunt, with the thickness that it has there, and sides that run together more slowly
  than 1 mm in 10 mm, down to the edge where they meet. An edge that turns by more than 50 degrees is an end. One that is cut
  off to less than 0.02 mm counts as sharp. Between sides that are more than 40 degrees apart no way comes out straight, so what stands between a hole
  and the countersink of 90 degrees beside it is a beveled edge and no wall, also with a narrow flat on it.
- **A step is no wall.** What stands out of a surface by less than a twentieth of its thickness, or by less than 0.02 mm, such as the rim that is left
  where two round faces in flat pieces nearly meet, is only looked at together with what is behind it.

No wall is thinner than MM when no way that counts is shorter. This speaks of the shape alone. How its flat faces are cut into triangles changes nothing.
Round faces are taken as the flat pieces that the file has, so a pin of 3 mm can be 2.99 mm thick. Where a wall runs out in a curve, such as the round
edge of a plate, these pieces may be up to 1% thinner than MM.

A box takes the walls whose ways begin in it. A wedge that the box cuts before its tip counts with its thickness there, unless its sides meet in a sharp edge
not far outside.

Of a sum such as `part a + b` each solid is measured by itself. Nobody can tell from a file how well solids hold together where they touch, so when some
of them do and nothing else is too thin, the answer is `????`.

The judge in Rust looks at every face, edge and corner of the file for this. Where that takes more work than it allows itself, it says `????` in place of `ok`,
unless it has found a thin wall already. The judge in Blood looks straight in from 30,000 places and from some on each triangle. It can miss the wall below a groove
and the one between two corners.

## Facts and other sizes

A list of facts belongs to the values that its files were exported with, which are those of the request. `check --ends` of a
[model](models.md#the-ends-of-the-ranges) builds it at the ends of its ranges and runs the checks of the model itself. It writes no files, so it measures none of
your facts, and it does not have to: at `width=250`, `bounds` of a box 60 mm wide would be wrong, and the box right.

Some facts do hold for more than one size. To ask them of another one, export it into a folder of its own, and keep only the lines that do not
depend on the dimension that you changed:

| Lines | At another size |
| --- | --- |
| `bounds`, `size`, `volume`, `cut` with an area, `bed` | Leave them out. Nearly every dimension changes them |
| All lines with a place: `hole`, `post`, `solid`, `air`, `wall` at a place, `face`, `edge`, `farthest`, `nearest`, `thread`, `teeth` | Keep those whose places and sizes all stay where they are, and leave out the others |
| `bodies`, `tunnels` | Keep them, unless the dimension is a number of holes or parts |
| `wall min`, `overhang` | Keep them, unless the dimension is that thickness or changes how the part prints |
| `gap`, `free`, `stopped` | Keep them, unless the dimension is the fit, or a way or an axis moves with it |

If you are not sure about a line, leave it out. That each part is closed and clean is asked of every size.

```sh
build/starter export width=100 --out out/starter-wide
cat > out/any-width.txt <<'END'
part base, lid
bodies 1
tunnels 0
wall min 1.9
overhang max 0
gap base lid 0.2 when lid slide 0 0 2
free lid slide 0 0 40
END
build/check facts out/starter-wide out/any-width.txt
```

```
all 12 facts hold
```

## What to look out for

- An `edge` is a place where two faces would meet without the rounding, not a place on the rounding.
- A hole that goes on into a bend or into another hole has no clear end there. Write `out` for this end.
- For a hole that a slot or another hole cuts, ask with `arc` for the part of the edge that is there, or for heights beside the cut. With `arc`
  only the wall counts, and not what is in the middle of the hole.
- The answer to a hole or a post says where its wall ends. `from 0 to 6..10` means at 6 in some places and at 10 in others, as on a slanted face.
  Look whether the request has such a slope.
- The inside of a hole is looked at along 37 lines. A pin in it that is thinner than a sixth of the hole can stay unseen. `cut` finds it.
- `cut` at the height of a face shows one side of it. Ask a little above or below.
- `free` and `stopped` look at 40 to 240 places on the way, at least every 6 degrees or 0.25 mm if that is enough of them. A contact that is shorter
  than one step can stay unseen.
- `teeth` counts all that crosses its circle, so also the teeth of another gear that mesh there. For gears that print together, give it an STL file
  of a single gear: `solid.bodies()` in a small program takes them apart.
- `gap A B 0` holds when parts touch. When they overlap by more than 0.01 mm, no gap holds.

## What no line can say

A few facts need Blood: the distance of a curved surface from a formula, such as a dome or the flank of an involute tooth; which letters stand on a
part; movements that no straight way and no turn around x, y or z describes; and whether light gets through a gap. [recipes.md](recipes.md#measure-a-part) has the
functions to copy for these. Keep all other facts as lines.
