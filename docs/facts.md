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

A line about a [load](strength.md#four-answers) can also be `NOT CLEAR` or `NOT SUPPORTED`, which is no `ok` either.

The exit status is 0 when all facts hold and 1 otherwise. It is 2 when a file or a line cannot be read. Then nothing is measured,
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
- A share such as `0.5%` stands only behind `within`, at the end of a `volume` or `cut` line.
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
| `hole d D at X Y from Z to Z` | The wall of a hole: only air inside and only material around it, all the way from one height to the other. Beyond an end, a part of the wall may go on. Where the end is a slope or a curve, any height on it is right. `flat`: one end is closed and level, without a screw hole in it. `through`: nothing is in the way in the whole part. `ring`: a groove around something, so its middle is not looked at. `d D to D` widens or narrows evenly, as a countersink does. With the end `out`, any end is right. Without `from`, the hole may lie at any height | `hole d 4.4 at +-26 -51.5, +-26 26 from 5.4 to 26.6 through` |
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
| `free A turn DEG around z X Y` | The part moves that far without running into another one. `slide X Y Z` moves it straight, and `turn 540 around z 0 0 slide 0 0 7.5`, without a comma, is a screw. More parts follow after a comma. `min MM` is the distance it keeps, `against B, C` leaves out the others, and `when` moves parts first | `free worm turn 360 around x -34 16, wheel turn -15 around z 0 0 min 0.05` |
| `stopped A slide X Y Z` | The part runs into another one on this way. `after A to B` is how far it gets, in mm or degrees. `against` and `when` as for `free` | `stopped lid slide +-1 0 0` |
| `material NAME` | The plastic of the lines below: `pla`, `petg`, `abs`, `asa` or `tpu`. With numbers of yours, `material own stiffness E strain S across A`: E in N/mm2, the strain at which it breaks on average as a share, and how much of that it takes between layers, as `0.4` or `0.4 to 0.8`. `stays S for 1000 h` after them: a strain that it carried for so long in a test | `material petg` |
| `carries N at X Y Z held at X Y Z for TIME` | The part takes this load in N without breaking, as far as the model goes (1 kg pulls with 10 N). `for moment`: it comes and goes. `for 100 h`: it stays that long, in `h`, `days` or `weeks`, and nothing is known beyond a week. Say one of them. `safety 3`: it would take 3 times as much, 2 if not said. `at X Y Z d W` is the surface up to W/2 mm around a place, 5 mm wide without `d`. In the middle of a screw hole, it is the hole and what is around it. `on X Y Z` is the whole flat or round face there. Several places after a comma share the load. It pulls down unless `toward -x` or `toward 1 0 1` follows. `against on X Y Z`: it leans on something there, which pushes and never pulls. `walls 4 filled 20%`: how it is printed, 3 and 15% if not said. `lines one way`: no layer has its lines across the one below. `up y`: the side that is up on the printer, for a file that does not know. `sag max MM`: and it moves no farther. More in strength.md | `carries 20 at 30 0 5 held at 0 -10 40 d 8, 0 10 40 d 8 for 5 days` |
| `opens MM between X Y Z and X Y Z for TIME` | The part can be bent so far without breaking, and the answer says how much force that takes. The two places go apart. `opens MM at X Y Z toward x held on X Y Z` moves one place instead. The rest as for `carries` | `opens 1 between 10 0 5 and -10 0 5 for moment` |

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
| `carries`, `opens` | Keep them if their places are still on the part. The thinnest and the longest sizes are the ones to ask |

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

## Read a number

A fact that cannot hold says what the file has instead. So to measure something, ask for a number that is certainly wrong:

| You ask | It answers |
| --- | --- |
| `volume 1` | `34715.884 mm3` |
| `wall 99 at 0 0 1` | `the wall is 10.6 mm at 0, 0, 1, from 0, 0, 0 to 0, 0, 10.6` |
| `gap disc base 99` | `disc and base are 0.2 mm apart at 4.065, 0.529, 5.543` |
| `free disc turn 360 around z 0 0` | How far it can turn: `disc runs into rod after 6 degrees, at 17.911, 1.502, 11.805` |

## What to look out for

- `flat` looks at the whole floor. For a pocket with a screw hole in its floor, leave out `flat`, and ask for the floor beside the hole:
  `face at 12 0 5 facing z`.
- `facing` looks at the flat pieces that a curve has in the file, which can lie some degrees off the curve. On a curve, ask for the place
  only, and for its shape with `post`, `hole` or `farthest`.
- An `edge` is a place where two faces would meet without the rounding, not a place on the rounding.
- A hole that goes on into a bend or into another hole has no clear end there. Write `out` for this end.
- A socket or a bore that widens to its mouth is no `hole d 50`, since that has one width all the way. `hole d 50 to 52 at 0 0 from 0 to 40` asks for
  the cone, and `nearest d 50` with the same place asks only how narrow it gets. The answer to a failed `hole` or `post` names both widths.
- For a hole that a slot or another hole cuts, ask with `arc` for the part of the edge that is there, or for heights beside the cut. With `arc`
  only the wall counts, and not what is in the middle of the hole.
- The answer to a hole or a post says where its wall ends. `from 0 to 6..10` means at 6 in some places and at 10 in others, as on a slanted face.
  Look whether the request has such a slope.
- The inside of a hole is looked at along 37 lines. A pin in it that is thinner than a sixth of the hole can stay unseen. `cut` finds it.
- `cut` at the height of a face shows one side of it. Ask a little above or below.
- `free` and `stopped` see every contact that lasts for more than 0.1 mm of movement, however long the way is. That is how far the parts move against
  each other where they are close, so a thin catch far from the axis of a turn counts too. A shorter contact can stay unseen. `min` works the
  same way. How close the parts come is measured at some places only, so ask with `min` when a distance matters.
- A line about parts that touch all the way, such as a pin that fills its hole, can take too long for that. It then looks at fewer places, and its
  answer ends with how short a contact can be unseen. Take a shorter way, or name the part that matters with `against`.
- `teeth` counts all that crosses its circle, so also the teeth of another gear that mesh there. For gears that print together, give it an STL file
  of a single gear: `solid.bodies()` in a small program takes them apart.
- `gap A B 0` holds when parts touch. When they overlap by more than 0.01 mm, no gap holds.

## What no line can say

A few facts need Blood: the distance of a curved surface from a formula, such as a dome or the flank of an involute tooth; which letters stand on a
part; movements that no straight way and no turn around x, y or z describes; and whether light gets through a gap. [recipes.md](recipes.md#measure-a-part) has the
functions to copy for these. Keep all other facts as lines.
