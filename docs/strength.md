# How much a part carries

`check facts` bends a finished part under a load and says how much of its strength that uses, where, how far the loaded place moves, and
how much it can carry. Say which plastic it is, where the load touches the part, and which places do not move. This is the bracket of the
[README](../README.md), for a jacket of 2 kg, in the folder of your designs:

```sh
cat > jacket.txt <<'END'
material petg
carries 20 at 36 5 15 toward -y held at 0 22 15 d 9, 0 40 15 d 9, 0 2 15 d 4
END
build/check facts bloodcad/bracket.stl jacket.txt
```

```
ok      2 carries 20 at 36 5 15 toward -y held at 0 22 15 d 9, 0 40 15 d 9, 0 2 15 d 4
```

Below it stands `uses 27 to 36% of what petg takes for years, most along the layers at 9.5, 5.2, 15.1. The load moves it 0.34 to 0.84 mm over
the years. It carries up to 56 N`. The line holds when the higher end is at most 100%.

## Loads and holds

- **The load** is a force in N. 1 kg pulls with 10 N. Take the largest that will come: a person who leans on a shelf is 300 N or more,
  and a thing that drops or swings counts two to three times. The plastic itself is counted with some safety, your load is not.
- **`at X Y Z d W`** is the surface up to W/2 mm around a place, 5 mm wide without `d`. In the middle of a screw hole, `d` a little wider than the hole takes
  its wall and the ring under the head. **`on X Y Z`** is the whole flat or round face there. Several places after a comma share
  the load evenly. It pulls down unless `toward -x` or `toward 1 0 1` follows.
- **Holds do not give at all.** Name everything that the part leans on. The bracket hangs on two screws, but its lower end also presses on the
  wall, so `0 2 15 d 4` is held too. With only the screws, the plate would bend around them, and the answer is twice as high.
  `held on` the whole back is too kind if screws pull it off the wall.
- **`for moment`** is for a load that comes now and then, such as a clip that snaps in. Without it, the load hangs there for years.
- **`filled 40%`** is for infill. The part then counts as that much weaker and softer all over. That is a rough and careful guess for bending, since the skin is full and
  carries most of it. Without it, the part is solid, which is right for walls that are only lines, as most below 2 mm are.
- **`sag max 1`** also asks that the load moves the part no farther.

## How far a spring or clip can bend

`opens` asks how far a part can be bent, and answers with the force that this takes. `opens 2 between 12 0 30 and -12 0 30 for moment` pushes the
two arms of a clamp apart by 2 mm, and needs no hold. `opens 1.5 at 0 4 20 toward y held on 0 0 0 for moment` bends one arm. A clamp that stays open on its desk
gets no `for moment`, and after some months it pushes with about half of the force. Snap fits from [joints.md](joints.md#snap-fits-and-strain) check their own strain.

## From a model

`design.carries` asks the same whenever the model is checked, so that no size of it is too weak:

```blood
let hook = design.part("hook", hook, .{ print: cad.Affine.turn_x(90.0) })?
design.carries(hook, .{
    newtons: 20.0,
    on: [.Around { at: cad.v3(36.0, 15.0, 5.0), wide: 5.0 }],
    held: [.Face(cad.v3(0.0, 15.0, 30.0))],
    plastic: .Petg,
})?
```

Places are those in the finished object. `toward`, `lasts: .Moment`, `filled: 0.4` and `most_sag: .Some(1.0)` are the other words of the line,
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
- **Over the years** a load moves the part about twice as far as on the first day. Printed PLA had
  [56% of its stiffness left](https://arxiv.org/pdf/2302.11240) after a week.

## How good the answers are

The part becomes small cubes that may be partly full, and those bend. The program does this with two sizes of cubes, and the range covers both and how far
such cubes have been off on parts with known answers. `blood run strength.main --release` repeats that comparison: arms, bars, rods, rings,
tubes, hooks, disks and hairpins from formulas, each turned four ways.

| Cubes across the wall | Cases | Strain, as a share of the known one | Movement |
| --- | --- | --- | --- |
| 1 | 136 | 0.73 to 1.30 | 0.62 to 1.07 |
| 1.5 | 136 | 0.80 to 1.22 | 0.57 to 1.08 |
| 2 | 124 | 0.88 to 1.09 | 0.83 to 1.01 |
| 3 | 64 | 0.94 to 1.06 | 0.91 to 1.02 |

The low movements are all of hairpins, whose slot is narrower than a cube. Without them the lowest is 0.94. Parts with a slot like that get a wider range for this
reason. Of 372 ranges, all with less work than usual, one did not contain the known answer. It was a hairpin, and by 0.1%. For 36 more cases there was no answer.

- **Too thin or too narrow.** With less than half a cube across the wall that matters, or a slot that the cubes may close, there is no answer. A box as large
  as the bed needs walls of about 3.5 mm, one of 100 mm of 1.5 mm. To look at a thinner one, export only the piece around the load.
- **Sharp inner corners.** The stress in a sharp corner has no end on paper, and finer cubes would only show more. So stress counts as the average over about 2 mm around
  each place, less in thinner walls. Tests of [notched PLA](https://eprints.whiterose.ac.uk/id/eprint/123322/1/3D%20Printed%20PLA_TCD.pdf) and
  [ABS](https://eprints.whiterose.ac.uk/id/eprint/194145/1/FFW%202022_Susmel.pdf) found that such a length decides when they break. A part that fails at such a corner says so.
- **Against parts that broke.** Nine bars from those two papers, with and without notches, and with the strength that the papers measured, broke
  at 1.9 to 3.8 times the force that the higher end of the range allows. So the answers were on the careful side in all of them. None of our own parts has been printed and
  broken yet.

A normal part takes 1 to 5 seconds and up to 400 MB.

## What it cannot know

- **How well it is printed.** Wet filament, a cold nozzle or a strong fan can halve the strength between layers. Print so that the load does not pull layers apart, and
  look at the answer: `most between the layers` means that another side on the bed helps.
- **Loads that repeat.** A thousand bends break plastic at much less than one. For a hinge or a clip that is used every day, stay below 50%.
- **Heat and sun.** PLA goes soft at 55°C, as in a car. PETG lasts to about 70, ABS and ASA to 90.
- **Dents, buckling and large bends.** The load is a soft pad. A screw head can sink in, and a thin rod pushed along its length can jump aside.
  A part that moves by more than about a tenth of its length bends less evenly than the answer says.
- **Several parts.** It looks at one part. Say with `held` where another one supports it.
- **Screws.** The numbers are about the plastic. Whether the screw stays in the wall is another question.

If someone can get hurt, do not trust a print or this answer. Test it with twice the load first.
