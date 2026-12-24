# How much a part carries

`check facts` bends a finished part under a load and says how much of its strength that uses, where, how far the loaded place moves, and
how much it is known to take. Say which plastic it is, where the load touches the part and how long it stays, which places do not move, what the part leans on, and how it
is printed. This is the bracket of the [README](../README.md) on a wall. A shelf with 2 kg on it rests on two of them, so each gets 10 N:

```sh
cat > shelf.txt <<'END'
material petg
carries 10 at 36 5 15 toward -y held at 0 22 15 d 9, 0 40 15 d 9 against on 0 30 5 walls 4 filled 20% up z for 5 days
END
build/check facts bloodcad/bracket.stl shelf.txt
```

```
ok      2 carries 10 at 36 5 15 toward -y held at 0 22 15 d 9, 0 40 15 d 9 against on 0 30 5 walls 4 filled 20% up z for 5 days
```

Below it stands `uses 11 to 78% of what petg takes for 120 hours, most along the layers at 6.1, 2.9, 17.5. The load moves it 0.22 to 0.3 mm at first, and up to 0.69 mm in
the end. It is known to take 13 N. Taken for this: safety 2 as usual, layers stacked along z, 4 walls, 20% inside`.

## Four answers

| Answer | Meaning | What to do |
| --- | --- | --- |
| `ok` | It holds as far as the model goes: the higher end is at most 100% | Read what was `taken for this`, and [what it cannot know](#what-it-cannot-know) |
| `FAIL` | It is too weak, as the lower end is above 100% too, or it moves too far | The lines below say what helps, with numbers |
| `NOT CLEAR` | 100% lies within the range | The same. Or the load is more than any test had for so long, and the answer says so |
| `NOT SUPPORTED` | The model does not know this: the load stays longer than any test, a wall is too thin for the cubes, or the part bends so far that it gets another shape | The answer says what is missing, and how it is at first when the load comes |

Only `ok` counts as a fact that holds. With 20 N for 5 days the bracket is `NOT CLEAR`: 22 to 156%, `it may hold, but bars of petg were only tested for so long with less than that`.

The lines below a part that does not hold say what would help, each on its own: about how many mm more material at that place, a rounding, how many walls, or
which side up. An arm 5 mm thick that uses 137% is told to get 0.86 mm more, which brings it to about 100%. These are first guesses, so change the part and ask again.

## Loads and holds

- **The load** is a force in N. 1 kg pulls with 10 N. Take the largest that will come: a person who leans on a shelf is 300 N or more,
  and a thing that drops or swings counts two to three times.
- **How long it stays** has to be in every line. `for moment` is a load that comes and goes, as when somebody pulls on a hook or a clip snaps in. `for 100 h`, `for 5 days` or
  `for 3 months` is one that stays, which plastic takes [much worse](#loads-that-stay).
- **`safety 3`** asks that the part would take three times the load. Without it, 2 counts, and the answer says so. Printed bars of the same plastic differ by up to a third between makers, so do not go
  below 2, and take 3 or more where it matters.
- **`at X Y Z d W`** is the surface up to W/2 mm around a place, 5 mm wide without `d`. In the middle of a screw hole, `d` a little wider than the hole takes
  its wall and the ring under the head. **`on X Y Z`** is the whole flat or round face there. Several places after a comma share
  the load evenly. It pulls down unless `toward -x` or `toward 1 0 1` follows.
- **`held`** places do not give at all: they push, pull and stop every turn, as a screw does. Use it for screws, and for faces that are glued or clamped.
- **`against`** places lie on something that stops them and never pulls them back, as the back of a bracket on its wall. Every part that leans on something needs it.
  `held on` the whole back is too kind when the load pulls the plate off the wall: an arm at the upper end of a plate with its screw at the lower end then sags
  more than twice as far as such a hold says. Leaving the wall out errs the other way for this bracket, by half.
- **`sag max 1`** also asks that the load moves the part no farther, up to the end of its time.

## How the part is printed

- **Which side is up.** Layers come apart more easily than they tear. The same bracket carries more than twice as much on its side as standing up. A folder that a model
  exported and a 3MF file know how the part prints. An STL file does not, so say it with `up z`, in the directions of the file. Without it, the worst of x, y and z counts, and the answer says so.
- **`walls 4 filled 20%`** are the numbers of your slicer. The walls count as solid, 0.42 mm for each, and so do 0.8 mm at the top and the bottom. The rest is much softer than its
  share: a fifth of the plastic has about a 25th of the stiffness. Without these words, 3 walls and 15% count, and the answer says so. `filled 100%` is a solid part.
- **Thick parts with little inside** often fail behind the walls, at a bend or beside a screw. More walls or a denser filling then help more than a thicker part. For 5 days, this bracket is known to
  take 7.3 N with 3 walls and 15%, 13 N with 4 walls and 20%, and 18 N when it is solid.
- Parts of which no place is thicker than two times the walls are solid whatever you say here.

## How far a spring or clip can bend

`opens` asks how far a part can be bent, and answers with the force that this takes. `opens 2 between 12 0 30 and -12 0 30 for moment` pushes the
two arms of a clamp apart by 2 mm, and needs no hold. `opens 1.5 at 0 4 20 toward y held on 0 0 0 for moment` bends one arm. A clamp that stays open on its desk
gets `for 5 days`, and in that time a PETG one loses more than half of its force. Snap fits from [joints.md](joints.md#snap-fits-and-strain) check their own strain.

## From a model

`design.carries` asks the same whenever the model is checked, so that no size of it is too weak:

```blood
let bracket = design.part("bracket", bracket, .{ print: cad.Affine.turn_x(90.0) })?
design.carries(bracket, .{
    newtons: 10.0,
    on: [.Around { at: cad.v3(36.0, 15.0, 5.0), wide: 5.0 }],
    held: [.Around { at: cad.v3(0.0, 15.0, 22.0), wide: 9.0 }, .Around { at: cad.v3(0.0, 15.0, 40.0), wide: 9.0 }],
    against: [.Face(cad.v3(0.0, 5.0, 30.0))],
    plastic: .Petg,
    lasts: .Hours(120.0),
    walls: .Some(4),
    filled: .Some(0.2),
})?
```

Places are those in the finished object, and the layers lie the way `print` puts the part on the bed. `toward`, `lasts: .Moment`, `safety: .Some(3.0)` and `most_sag: .Some(1.0)` are the other words of the line,
and `.Own { stiffness, strain, across, stays }` is a plastic of yours. No files are written unless the load holds, so one that is not clear stops them too. `load` of the check has the answer
with all of its numbers, for programs. Each load takes a few seconds in a `--release` build and longer in a `--dev` one, so ask for the one or two that matter.

## Plastics

| Name | Stiffness in N/mm2 | Breaks at a strain of | Between layers |
| --- | --- | --- | --- |
| `pla` | 2900 | 1.8% | 60% of that |
| `petg` | 1900 | 2.4% | 40% |
| `abs` | 2000 | 1.9% | 50% |
| `asa` | 2300 | 1.8% | 50% |
| `tpu` | 67 | 35% | 25% |

These are careful values of bars that were printed and tested by [UltiMaker](https://ultimaker.com/materials/), Polymaker, Bambu Lab and Prusa, and the strain is their strength over
their stiffness. Layers differ most: between the makers from 41 to 84% for PETG. `material own stiffness 1900 strain 0.024 across 0.4` takes numbers of yours, for example of a filament with fibers.

### Loads that stay

Plastic under a load goes on bending slowly, and breaks at much less than it takes at once. How much less is only known from tests that took as long, so the answer uses what test bars had carried without
breaking, and says nothing about longer times. These are the longest ones that we found, so no answer here is about years.

| Name | Tested for | Strain that it carried | Stiffness left | Printed bars |
| --- | --- | --- | --- | --- |
| `pla` | 3 h | 0.69%, which is 20 N/mm2 | | [three bars](https://doi.org/10.5545/sv-jme.2022.191) |
| `pla` | 168 h | 0.45%, a quarter of its strength | 50% | [five bars](https://www.mdpi.com/2073-4360/13/23/4132), [five more](https://www.mdpi.com/2073-4360/13/24/4467) for 120 h, and [one](https://arxiv.org/pdf/2302.11240) for the stiffness |
| `petg` | 20 h | 1.2%, half of its strength | 90% | [six bars](https://www.mdpi.com/2073-4360/17/15/2075) |
| `petg` | 168 h | 0.6%, a quarter of its strength | 43% | the same papers as for PLA |
| `abs` | 3 h | 1.0%, which is 20 N/mm2 | | the same three bars as for PLA |
| `asa`, `tpu` | no test found | | | |

- A bar that had not broken might have carried more. So for a load that stays, the lower end of the range counts with what breaks the plastic at once, and the higher end with what
  the bars carried. A load between the two is `NOT CLEAR`.
- **For more than a week nothing is `ok`,** as we found no longer test of printed bars. Molded ABS and ASA carry a strain of 0.5% for 1000 hours by their datasheets, and keep about 68% of their stiffness.
  `material own stiffness 2300 strain 0.018 across 0.5 stays 0.005 for 1000 h` counts with that. Whether it is true of a print is your guess then, and not ours.
- Between layers, and at corners, we found no long test either, and the same share as at once counts.
- All of this is at room temperature. At 60°C bars of PLA and ABS broke under 20 N/mm2 within three hours, the one of ABS after three minutes. So for a load that never goes away, stay well below 100%, keep it cool, and look at the
  part now and then.

### Behind the walls

What is behind the walls has its share of the plastic, squared, of the stiffness, and takes a quarter more strain than solid plastic. Printed gyroid without walls had
[143 of 2580 N/mm2 and 2.5 of 35 N/mm2](https://www.mdpi.com/2073-4360/18/23/3004) at 15%, which is better than that, and
[101 of 2175 N/mm2](https://www.mdpi.com/2313-7673/11/11/774) at 21%, which is just that.

## How good the answers are

The part becomes small cubes that may be partly full, and those bend. The program does this with two sizes of cubes, and the range covers both and how far
such cubes have been off on parts with known answers. `blood run strength.main --release` repeats that comparison: arms, bars, rods, rings,
tubes, disks, hairpins, arms on a stop and arms with little inside, from formulas, each turned four ways.

| Cubes across the wall | Cases | Strain, as a share of the known one | Movement |
| --- | --- | --- | --- |
| 1 | 184 | 0.73 to 1.30 | 0.62 to 1.07 |
| 1.5 | 184 | 0.80 to 1.22 | 0.57 to 1.08 |
| 2 | 172 | 0.82 to 1.12 | 0.83 to 1.02 |
| 3 | 112 | 0.88 to 1.18 | 0.90 to 1.11 |

The low movements are of hairpins, whose slot is narrower than a cube, and at 1 cube also of arms with little inside, where one cube is ten times as wide as a wall. Without
hairpins the lowest at 2 cubes is 0.87. Parts like these two get a wider range. Of 690 ranges, all with less work than usual, two did not contain the known answer. Both were
of one hairpin, and by at most 2.2%. For 46 more cases there was no answer.

- **Too thin or too narrow.** With less than half a cube across the wall that matters, or a slot that the cubes may close, there is no answer. A box as large
  as the bed needs walls of about 3.5 mm, one of 100 mm of 1.5 mm. A box full of battery slots can be too much work as well. To look at such a part, export only the piece around the load.
- **Sharp inner corners, and the edges of loads and holds.** The stress there has no end on paper, and finer cubes would only show more. So stress counts as the average over about 2 mm around
  each place, less in thinner walls. Tests of [notched PLA](https://eprints.whiterose.ac.uk/id/eprint/123322/1/3D%20Printed%20PLA_TCD.pdf) and
  [ABS](https://eprints.whiterose.ac.uk/id/eprint/194145/1/FFW%202022_Susmel.pdf) found that such a length decides when they break. A part that fails at such a place says which it is.
- **Against parts that broke.** Nine solid bars from those two papers, with and without notches, and with the strength that the papers measured, broke
  at 2.0 to 3.9 times the force that the higher end of the range allows with `safety 1`. So the answers were on the careful side in all of them. None of our own parts has been printed and
  broken yet.

A normal part takes 1 to 5 seconds and up to 400 MB.

## What it cannot know

- **How well it is printed.** Wet filament, a cold nozzle or a strong fan can halve the strength between layers. Print so that the load does not pull layers apart, and
  look at the answer: `most between the layers` means that another side on the bed helps.
- **Loads that repeat.** A thousand bends break plastic at much less than one. For a hinge or a clip that is used every day, take `safety 4`.
- **Heat and sun.** PLA goes soft at 55°C, as in a car. PETG lasts to about 70, ABS and ASA to 90.
- **Dents, buckling and large bends.** The load is a soft pad. A screw head can sink in, and a thin rod pushed along its length can jump aside.
  A part that moves by more than about a tenth of its length bends less evenly than the answer says, and from 0.3 times on it is `NOT SUPPORTED`.
- **Several parts.** It looks at one part. Say with `against` or `held` where another one supports it.
- **Screws.** The numbers are about the plastic. Whether the screw stays in the wall is another question.

If someone can get hurt, do not trust a print or this answer. Test it with twice the load first.
