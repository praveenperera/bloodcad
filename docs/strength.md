# How much a part carries

`check facts` bends a finished part under a load and says how much of its strength that uses, where, how far the loaded place moves, and
how much it can carry. Say which plastic it is, where the load touches the part, which places do not move, what the part leans on, and how it is printed. This is
the bracket of the [README](../README.md) on a wall. A shelf with 4 kg on it rests on two of them, so each gets 20 N:

```sh
cat > shelf.txt <<'END'
material petg
carries 20 at 36 5 15 toward -y held at 0 22 15 d 9, 0 40 15 d 9 against on 0 30 5 walls 4 filled 20% up z
END
build/check facts bloodcad/bracket.stl shelf.txt
```

```
ok      2 carries 20 at 36 5 15 toward -y held at 0 22 15 d 9, 0 40 15 d 9 against on 0 30 5 walls 4 filled 20% up z
```

Below it stands `uses 33 to 59% of what petg takes for years, most along the layers at 6.1, 2.9, 17.5. The load moves it 0.44 to 1.2 mm over
the years. It carries up to 34 N. The layers are stacked along z, with 4 walls and 20% inside`. The line holds when the higher end is at most 100%, and
`up to 34 N` comes from that end too.

## Loads and holds

- **The load** is a force in N. 1 kg pulls with 10 N. Take the largest that will come: a person who leans on a shelf is 300 N or more,
  and a thing that drops or swings counts two to three times. The plastic itself is counted with some safety, your load is not.
- **`at X Y Z d W`** is the surface up to W/2 mm around a place, 5 mm wide without `d`. In the middle of a screw hole, `d` a little wider than the hole takes
  its wall and the ring under the head. **`on X Y Z`** is the whole flat or round face there. Several places after a comma share
  the load evenly. It pulls down unless `toward -x` or `toward 1 0 1` follows.
- **`held`** places do not give at all: they push, pull and stop every turn, as a screw does. Use it for screws, and for faces that are glued or clamped.
- **`against`** places lie on something that stops them and never pulls them back, as the back of a bracket on its wall. Every part that leans on something needs it.
  `held on` the whole back is too kind when the load pulls the plate off the wall: an arm at the upper end of a plate with its screw at the lower end then sags
  more than twice as far as such a hold says. Leaving the wall out errs the other way for this bracket, by half.
- **`for moment`** is for a load that comes now and then, such as a clip that snaps in. Without it, the load hangs there for years.
- **`sag max 1`** also asks that the load moves the part no farther.

## How the part is printed

- **Which side is up.** Layers come apart more easily than they tear. The same bracket carries more than twice as much on its side as standing up. A folder that a model
  exported and a 3MF file know how the part prints. An STL file does not, so say it with `up z`, in the directions of the file. Without it, the worst of x, y and z counts, and the answer says so.
- **`walls 4 filled 20%`** are the numbers of your slicer. The walls count as solid, 0.42 mm for each, and so do 0.8 mm at the top and the bottom. The rest is much softer than its
  share: a fifth of the plastic has about a 25th of the stiffness. Without these words, 3 walls and 15% count, and the answer says so. `filled 100%` is a solid part.
- **Thick parts with little inside** often fail behind the walls, at a bend or beside a screw. More walls or a denser filling then help more than a thicker part. This bracket carries
  19 N with 3 walls and 15%, 34 N with 4 walls and 20%, and 47 N when it is solid.
- Parts of which no place is thicker than two times the walls are solid whatever you say here.

## How far a spring or clip can bend

`opens` asks how far a part can be bent, and answers with the force that this takes. `opens 2 between 12 0 30 and -12 0 30 for moment` pushes the
two arms of a clamp apart by 2 mm, and needs no hold. `opens 1.5 at 0 4 20 toward y held on 0 0 0 for moment` bends one arm. A clamp that stays open on its desk
gets no `for moment`, and after some months it pushes with about half of the force. Snap fits from [joints.md](joints.md#snap-fits-and-strain) check their own strain.

## From a model

`design.carries` asks the same whenever the model is checked, so that no size of it is too weak:

```blood
let bracket = design.part("bracket", bracket, .{ print: cad.Affine.turn_x(90.0) })?
design.carries(bracket, .{
    newtons: 20.0,
    on: [.Around { at: cad.v3(36.0, 15.0, 5.0), wide: 5.0 }],
    held: [.Around { at: cad.v3(0.0, 15.0, 22.0), wide: 9.0 }, .Around { at: cad.v3(0.0, 15.0, 40.0), wide: 9.0 }],
    against: [.Face(cad.v3(0.0, 5.0, 30.0))],
    plastic: .Petg,
    walls: .Some(4),
    filled: .Some(0.2),
})?
```

Places are those in the finished object, and the layers lie the way `print` puts the part on the bed. `toward`, `lasts: .Moment` and `most_sag: .Some(1.0)` are the other words of the line,
and `.Own { stiffness, strain, across }` is a plastic of yours. Each load takes a few seconds in a `--release` build and longer in a `--dev` one, so ask for the one or two that matter.

## Plastics

| Name | Stiffness in N/mm2 | Strain for years | For a moment | Between layers |
| --- | --- | --- | --- | --- |
| `pla` | 2900 | 0.4% | 1.0% | 60% of that |
| `petg` | 1900 | 0.8% | 1.4% | 40% |
| `abs` | 2000 | 0.8% | 1.1% | 50% |
| `asa` | 2300 | 0.8% | 1.1% | 50% |
| `tpu` | 67 | 8% | 20% | 25% |

`material own stiffness 1900 strain 0.008 across 0.4` takes numbers of yours, for example of a filament with fibers.

- **Stiffness, and the strength between layers,** are careful values of bars that were printed and tested by
  [UltiMaker](https://ultimaker.com/materials/), Polymaker, Bambu Lab and Prusa. Layers differ most: between the makers
  from 41 to 84% for PETG.
- **For a moment** is 60% of the strength over the stiffness, as
  [Bayer's guide for snap fits](https://cdn.sparkfun.com/assets/home_page_posts/1/4/1/0/Plastic_Snap_fit_design.pdf) says for clips that open often.
- **For years** is 0.8%, a [common rule of designers](https://www.imt.ch/en/expert-blog-detail/mastering-plastic-design-efficient-strain-based-methods-for-reliable-components)
  for plastics such as PETG and ABS. PLA gets half of it, because
  [pure PLA under a load that stays](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC2805790/) is expected to break after some months at a quarter of its strength. This
  is the least sure number here, so take PETG, ABS or ASA for a load that never goes away. For TPU nobody has published one, and it gets a quarter of its strength.
- **What is behind the walls** has its share of the plastic, squared, of the stiffness, and takes a quarter more strain than solid plastic. Printed gyroid without walls had
  [143 of 2580 N/mm2 and 2.5 of 35 N/mm2](https://www.mdpi.com/2073-4360/18/23/3004) at 15%, which is better than that, and
  [101 of 2175 N/mm2](https://www.mdpi.com/2313-7673/11/11/774) at 21%, which is just that.
- **Over the years** a load moves the part about twice as far as on the first day. Printed PLA had
  [56% of its stiffness left](https://arxiv.org/pdf/2302.11240) after a week.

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
  at 2.0 to 3.9 times the force that the higher end of the range allows. So the answers were on the careful side in all of them. None of our own parts has been printed and
  broken yet.

A normal part takes 1 to 5 seconds and up to 400 MB.

## What it cannot know

- **How well it is printed.** Wet filament, a cold nozzle or a strong fan can halve the strength between layers. Print so that the load does not pull layers apart, and
  look at the answer: `most between the layers` means that another side on the bed helps.
- **Loads that repeat.** A thousand bends break plastic at much less than one. For a hinge or a clip that is used every day, stay below 50%.
- **Heat and sun.** PLA goes soft at 55°C, as in a car. PETG lasts to about 70, ABS and ASA to 90.
- **Dents, buckling and large bends.** The load is a soft pad. A screw head can sink in, and a thin rod pushed along its length can jump aside.
  A part that moves by more than about a tenth of its length bends less evenly than the answer says.
- **Several parts.** It looks at one part. Say with `against` or `held` where another one supports it.
- **Screws.** The numbers are about the plastic. Whether the screw stays in the wall is another question.

If someone can get hurt, do not trust a print or this answer. Test it with twice the load first.
