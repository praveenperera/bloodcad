# How answers about strength are judged

Whoever calculates that a printed part holds can be wrong, and then the part breaks. `verify/loads/` finds out how often and how far.
It compares any solver with gmsh and CalculiX, two programs that share no code with BloodCAD, and with bars that others printed and broke.

**No printed part of ours has been broken yet.** The reference says what follows from a stiffness and a limit. Whether your plastic has
these is another question, and [break-test.md](break-test.md) is the way to find out.

Nothing here is needed to use or build BloodCAD, and no other check runs it. Only finding new expected answers needs Docker.

## Compare a solver

```sh
. scripts/env.sh
cd verify/loads
blood build loads.main --release -o ../../build/loads
../../build/loads list                        # the cases, and what has to come out
../../build/loads compare files FOLDER        # sets the answers in a folder beside the expected ones
```

A case is a pair of files in `cases/`: an STL file, and a text with the plastic, the direction of the layers, the holds and the loads. All
lengths are in mm, forces in N, stiffness in MPa, and strains are shares, so 0.012 is 1.2 %.

```text
part shelf-bracket.stl
stiffness 2800 ratio 0.35
allowed along 0.012 across 0.006
solid
up 0 1 0
hold round d 4.4 at 2.5 12 10 along 1 0 0 long 10
hold round d 4.4 at 2.5 12 28 along 1 0 0 long 10
load face 39 12 50 facing 0 0 1 size 12 24 along 1 0 0 force 0 0 -60
```

| Line | Meaning |
| --- | --- |
| `stiffness 2800 ratio 0.35 across 2100` | `across` only if the layers are softer on each other. Without it the plastic is equal in all directions |
| `solid`, or `inside from 1.2 stiffness 200 ratio 0.3 allowed along 0.01 across 0.005` | What lies deeper than 1.2 mm below the surface |
| `hold` | Does not move at all |
| `slide`, `pin`, `lean` | Moves only within its face; a hole that stays in its place but can slip along its screw; a face that can lift off, but not sink in |
| `load ... force`, `pressure`, `twist` | What pushes on this face |
| `opens 4` instead of a force | The loads move their faces 4 mm apart, as in a ring or a snap |

For each case the solver writes `NAME.answer`. Leave out numbers that it does not have:

```text
holds
measure strain
way 1.42 from 1.31 to 1.55
along 0.0051 from 0.0047 to 0.0056
across 0.0021 from 0.0018 to 0.0025
```

The first line is `holds`, `fails`, `unclear`, `unsupported` or `broken`. `measure stress` means stress divided by the stiffness,
and `measure mean` the same as a mean over about 2 mm around each place.

A program that takes an STL file and a line about it needs no answer files:

```sh
../../build/loads facts FOLDER                # writes what such a program gets, and says which cases a line cannot ask
../../build/loads compare facts PROGRAM       # runs `PROGRAM facts PART.stl PART.txt` for each case
../../build/loads faults facts PROGRAM        # the same with a mistake in each case
```

```text
material own stiffness 2800 strain 0.012 across 0.5
carries 7 at 75 5 4 d 10 toward 0 0 -1 held on 0 2.5 3.33333333 for moment filled 100% up 0 0 1 safety 1
```

71 of the 74 cases can be asked that way. A twist and layers that are softer on each other cannot. The filled cases have the skin and the core that `strength` says it
makes of `walls 2 filled 30%`, so they test its sums and not whether a real filling is like that. Each case is asked twice, once with layers as strong as the
plastic, since an answer shows only what is used most. `strength` also lets walls come apart, which the reference does not know. Cases that only walls decide
are left out. `on` names a whole
face. A load on a part of a face becomes circles side by side, which spread it a little differently.

## What the comparison prints

- **Parts that break and are said to hold.** This is the worst fault there is. A single one makes the command fail
- How many numbers lie within the range that the solver itself gives, and the worst error on the unsafe side. Bending, strain along the
  layers and strain across them are counted apart
- **How often it gives a clear answer where the reference is clear, and how wide its ranges are.** A solver that always says "unclear", or that is
  "right within 90 %", makes no mistake and helps nobody

## What has to come out

At a sharp inner corner and at the edge of a hold, strain grows without end the closer you look. A mesh that is twice as fine gives a larger
number, so no single number is right. The reference therefore reads the strain at 0.25 mm and at 1 mm from such an edge, and by
strain as well as by stress. A part

- **must hold** if all of these stay below the limit
- **must fail** if all of them are above it
- may be judged **either** way if they disagree

A round in an STL file is a polygon, and each of its corners raises the largest stress a little. In a round of 0.5 mm it came out 8 % above a handbook formula by strain and 25 % by stress,
and beside a hole of 10 mm at most 2 %. So a case fails a little early at a small round.

Layers can also slide on each other. A case has no limit for that. In the only paper we found that measured both, the layers slid apart at 0.53
times the pull that tears them apart. Slide beyond that keeps a case from "must hold", but no part has to fail by it alone.

## Why you can trust the reference

Before it judged anything, it had to agree with formulas. The allowed errors were set before the first run.

| Body | Error | Allowed |
| --- | --- | --- |
| Pulled blocks, one of them turned oddly | 0.00 % | 0.01 % |
| Slender beam, short thick beam | 0.06 %, 0.10 % | 1 %, 2 % |
| Round plate held at its rim | 0.83 % | 1 % of movement, 3 % of strain |
| Thick ring with pressure inside, quarter of a ring bent open | 0.28 %, 0.23 % | 1 % of movement, 3 % of strain |
| Round rod and square rod, twisted | 0.32 %, 0.85 % | 1 % of movement, 3 % of strain |
| Plate with a hole | 0.69 % | 3 % |
| Growth of strain toward a sharp corner | 3.35 % | 5 % |
| Block and short beam of soft layers | 0.00 %, 0.39 % | 0.01 %, 2 % |
| Beam with a skin and a weak core | 0.40 % | 2 % of movement, 3 % of strain |
| Beam over a prop that only pushes | 1.33 % | 3 % |

Every run of every case also has to show that the mesh is the same body as the STL file, by volume and by distance, that the holds push back as much as
the loads push, and that the work of the loads is what the part stores, to 0.1 %. Each case is meshed finer and finer until bending changes by less than
0.5 % and strain by less than 2 %. The change that is left stands in the file of the expected answer.

```sh
blood run loads.main -- formulas
blood run loads.main -- reference shelf-bracket
```

Both build a container from an image pinned by its digest. The hash in an `.expected` file belongs to exactly one part and one text, so an old answer
cannot be used for a changed case.

## The cases

There are 74 cases: a part, a text with loads and holds, and an `.expected` file with the answer. 63 have a finished answer. Seven parts with little inside have
one from an older body, which the comparison refuses (`angle-filled-standing`, `angle-layered`, `bearing-arm-filled`, `long-arm-filled`, `post-filled`, `shelf-bracket-filled`,
`shelf-bracket-filled-standing`). Four parts with narrow slots have none yet (`clip`, `slit-beam`, `slit-beam-turned`, `cut-plate`). `reference NAME` computes them.

One solver has been judged by the 63. All of its 38 clear verdicts were right, and nothing that breaks was called "holds". It gave no clear answer to 24 of the 62 cases
where the reference is clear. All 39 movements were within its range. Strain was outside in 8 of 35 cases, 5 of them on the unsafe side, mostly where a whole face is held: the reference
keeps such a face still in every direction, which pinches its edge.

Some parts come from `cad`, and some from Open CASCADE. The loads were chosen from the answers of the reference. **No case was changed because of
what a solver said.**

## Mistakes put in on purpose

`faults` puts a mistake into what a solver gets, and the comparison has to notice it.

**The program is written, but it has not been run yet**, so nothing shows that the comparison notices any of these mistakes.

## A glued hold is not a wall

A real bracket is pressed against a wall that can push but not pull. Two of four brackets have been computed both ways:

| Bracket | Movement, glued and on a wall | Strain along the layers 0.25 mm from sharp lines | Shear between layers at 1 mm |
| --- | --- | --- | --- |
| Shelf bracket | 2.70 and 2.54 mm | 0.0183 and 0.0126 | 0.0042 and 0.0052 |
| Bracket of the test print | 5.82 and 5.26 mm | 0.0178 and 0.0152 (0.003 uncertain) | 0.0025 and 0.0021 |

So the glued hold was careful for movement and strain, and too low by a fifth for the shear in the shelf bracket. Two brackets are too few for a rule.

## Layers that are softer on each other

Most cases take the plastic as equally stiff in all directions. If its layers are softer on each other, that is wrong **on the unsafe side**. A beam printed standing whose
layers are a quarter softer across than along bends 34 % more than an equal one under the same load, and its layers stretch 35 % more. The stress is the same in
both. So a strain limit needs the stiffness across the layers, while a stress limit does not. That the layers are a quarter softer is what two papers measured for PETG.

## The rule for limits, and what tests it

- **The low end** is what a single bar bears at least: the weakest plain bar that a source tells of or its mean divided by 1.5, whichever is lower
- **"Holds" needs the load to stay twice below the low end**, if nobody states another safety
- **A limit along the layers counts only where the lines cross from layer to layer**, as most slicers print them. "Holds" takes that for granted. A part
  whose lines all run one way is judged in every direction by the limit across its layers, since it tears between its lines as easily as between layers

The third point came after a failure. By the first two alone, eight bars broke at a load that the rule allowed: five of PLA and three of PETG, all pulled across
lines that ran one way. They bore 0.44 and 0.29 times what the same plastic bears along its lines.

How many bars broke at a load that a limit calls "holds", by the mean stress over what is left beside a hole or notch:

| Pulled bars | Bars | Limit is the mean | Low end | Low end and safety 2 |
| --- | --- | --- | --- | --- |
| Lines cross; these chose the rule | 168 | 82 | 2 | 0 |
| Lines cross; plain bars beside the mean of their own row | 75 | 28 | 0 | 0 |
| Lines one way; these chose the rule | 25 | 8 | 2 | 0 |
| Lines one way, pulled along them, beside the mean of their own row | 5 | 0 | 0 | 0 |

**No row of this table proves the rule.** The first and the third chose it. The second and the fourth set bars beside their own mean, which only shows how much equal
bars scatter. Of these, nine bars were pulled across their layers, and nothing else here tests the limit across them.

**Lines one way, from papers read after the rule was written down.** 25 single bars of PLA and PETG, pulled across their lines or at 45 degrees to them, all
broke above the low end, and so above what the rule allows. They got "holds" up to 0.15 to 0.32 times their breaking load. One thesis comes much closer.
Its three PETG bars had no walls along the pull, and broke at 5.6 MPa on average. The low end for PETG is 10 MPa and the rule allows 5. So **the low end
was wrong for them by almost half, and only the safety of 2 kept the rule right, by 12 %**. What its weakest bar bore is not said. Walls along the pull hide this weakness,
and most papers print them or do not say.

These limits across the layers are borrowed from other papers: 26.1 MPa for PLA and 15.0 MPa for PETG. For ABS we found none from a pull, so the ABS bars in the
table of sources are not judged. For ASA we found no bars at all.

The price of the rule is how early it says no. A bar with crossed lines still gets "holds" at 0.33 times the load that breaks it in the middle case, 0.25 in the least
and 0.51 in the most. With lines one way ten of 25 bars get it only below a quarter, down to 0.16: these were pulled along their lines, where they are
strong and the rule does not trust them.

### At a notch

A printed bar does not break by the largest stress at the tip of a notch. It breaks by something like the stress a little way around it. So a solver may
even the stress out. Ours lays a plane through the stress within 2 mm of each place, less in thin walls, and takes what the plane has at the place itself.
The reference does the same with its own code. Under a load that broke them, bars with a notch or a hole show this:

| Bars | Count | Broke at a load called "holds" | "Holds" up to this share of the breaking load: least, middle, most | Below a quarter |
| --- | --- | --- | --- | --- |
| Pulled, lines cross | 108 | 0 | 0.15, 0.21, 0.37 | 95 |
| Bent, lines cross | 118 | 0 | 0.11, 0.16, 0.46 | 106 |
| Lines one way | 8 | 0 | 0.11, 0.12 to 0.17, 0.27 | 7 |

**So at a notch the rule is safe and expensive.** By the largest stress it would be more expensive still, 0.12 for all pulled bars and 0.085 for the bent ones in
the middle case.

**The 2 mm come from most of these bars, so these cannot prove them.** Only three kinds of bars stay as a real test, 12 small bent ones of ABS from
cicero-2020. For them the rule is less expensive, 0.34 to 0.46, and it has little to spare: at the notch with a radius of 0.25 mm the plane finds 34 to 38 MPa when the bar breaks,
and the low end is 34.4 MPa. The safety of 2 is the only distance left. Two kinds of PETG bars with a crack and one with a slot test the 2 mm too, but their papers
give only the mean of three or five bars.

A round in an STL file is a row of flat faces, and each edge between them is a small notch of its own. This is why the largest stress at a round is not used.


`published/broke.txt` says for each row whether it chose the rule, was known before it or tests it, in which table its numbers stand, and whether they were
read off a plot. The single bars of dandrea-2022 and stanciu-2026 were, to about 0.3 MPa.

## Beside bars that others broke

How many times the load that a check of the largest stress allows did the bars bear? 1 would be exactly right, more means that the check is too careful.

| Bars | Times | What it says |
| --- | --- | --- |
| Plain, pulled, lines cross | 0.82 to 1.13 | Single prints differ that much. Below 1 the check is on the unsafe side |
| Plain, pulled across lines that run one way, or at 45 degrees to them | 0.13 to 0.82 | The strength along the lines is the wrong limit here |
| Notch or hole, pulled | 2.1 to 6.3 | Too careful, no reason to loosen a limit |
| Notch, bent, lines cross | 1.6 to 6.4 | Too careful, no reason to loosen a limit |

`published` prints every row with its paper, its table and its loads. Not judged, because the paper does not give a strength for them: a tube pulled apart
between its layers and three hooks.


Sources:

- **ahmed-2018**: Ahmed and Susmel, notched PLA, [doi 10.1111/ffe.12746](https://doi.org/10.1111/ffe.12746)
- **ng-2020**: Ng and Susmel, notched ABS, [doi 10.1016/j.addma.2020.101212](https://doi.org/10.1016/j.addma.2020.101212)
- **cicero-2020**: Cicero and others, small notched ABS bars, [Materials 2020, 13, 4716](https://doi.org/10.3390/ma13214716)
- **jmmp-2025**: PETG bars with a slot, [J. Manuf. Mater. Process. 2025, 9, 339](https://www.mdpi.com/2504-4494/9/10/339)
- **azcaray-2026**: Azcaray and others, PETG bars with a razor cut, [Appl. Sci. 2026, 16, 9401](https://doi.org/10.3390/app16199401)
- **seifollahi-2025**: Seifollahi and Kabir, PLA bar with a hole, [PMC12787623](https://pmc.ncbi.nlm.nih.gov/articles/PMC12787623/)
- **kuznetsov-2018**: Kuznetsov and others, standing PLA tube, [Polymers 2018, 10, 313](https://doi.org/10.3390/polym10030313)
- **bojan-2024**: Bojan, PLA hooks, one of each, [slides, University of Padua](https://thesis.unipd.it/bitstream/20.500.12608/63231/1/Bojan_Giulio.pdf)
- **kalyoncu-2026**: Kalyoncu and others, PLA with lines in one direction, and with a hole, [doi 10.1590/1679-7825/e8775](https://doi.org/10.1590/1679-7825/e8775)
- **megersa-2024**: Megersa and others, PLA flat, on edge and standing, [Materials 2024, 17, 5951](https://doi.org/10.3390/ma17235951)
- **boztepe-2026**: Boztepe and Haskul, PLA+ with a hole and with notches, [Polymers 2026, 18, 243](https://doi.org/10.3390/polym18020243)
- **zaborniak-2026**: Zaborniak and others, plain ABS and PETG, [Materials 2026, 19, 5029](https://doi.org/10.3390/ma19235029)
- **brischetto-2020**: Brischetto and Torre, plain PLA, [J. Compos. Sci. 2020, 4, 140](https://doi.org/10.3390/jcs4030140)
- **ferro-2016**: Ferro and others, plain ABS, [doi 10.1515/cls-2016-0014](https://doi.org/10.1515/cls-2016-0014)
- **prater-2016**: Prater and others, plain ABS, [NASA/TP-2016-219101](https://ntrs.nasa.gov/citations/20160008972)
- **dandrea-2022**: D'Andrea and others, PLA, PETG and ABS with lines one way, [doi 10.3221/IGF-ESIS.62.06](https://doi.org/10.3221/IGF-ESIS.62.06)
- **hernandez-2026**: Hernández-Alvarez and others, PETG with lines one way, [J. Manuf. Mater. Process. 2026, 10, 64](https://doi.org/10.3390/jmmp10020064)
- **stanciu-2026**: Stanciu and others, a fast printing PLA with lines one way, [Polymers 2026, 18, 624](https://doi.org/10.3390/polym18050624), its supplement
- **molazadeh-2023**: Molazadeh, PETG without walls, master's thesis, Ontario Tech University, 2023
- **verbeeten-2025**: Verbeeten and Lorenzo-Bañuelos, ABS without walls, [doi 10.1016/j.mechmat.2025.105408](https://doi.org/10.1016/j.mechmat.2025.105408)
- The strength of PETG across its layers: El Mehtedi and others, [J. Compos. Sci. 2024, 8, 128](https://www.mdpi.com/2504-477X/8/4/128), Table 3
- The strength of PLA across its layers, and the slide between them: Caminero and others, [Polymers 2019, 11, 799](https://doi.org/10.3390/polym11050799)

## Loads that stay

**The longest test we trust is 170 hours, about a week.** So no calculated answer should speak about longer times, and "holds" means for minutes. One paper
reports a PLA bar that broke after 723 hours, but we do not rest on it: at the speed of stretching that it prints, the bar would have become 45 % longer in
that time, and it prints 11.7 %. Its curves end after 50 minutes.

| Plastic | Longest test | Load | What happened | Source |
| --- | --- | --- | --- | --- |
| PLA | 168 h, pulled, 5 bars | 7.5 MPa, a quarter of its strength | By the end 1.8 times as long a stretch as after 2 h, read off Figure 7 | [Polymers 2021, 13, 4132](https://doi.org/10.3390/polym13234132) |
| PLA | 170 h, bent, 1 bar | 4.8 MPa; share of its strength not said | Did not break, was still moving | [arXiv 2302.11240](https://arxiv.org/abs/2302.11240) |
| PLA | Until it broke, at 30 °C, pulled along its lines | 10, 20 and 30 MPa; share not said | Broke after 723 h (doubtful, see above), 53 h and 1.1 h. Bars for each load: not said | [Matéria 2018, 23(2)](https://doi.org/10.1590/s1517-707620180002.0412), Table 1 |
| PLA | Until it broke, at 30 °C, lines at 45° | 20 MPa; share not said | Broke after 5.6 h. Whether the lines cross is not said | the same, Table 2 |
| PETG | 168 h, pulled, 5 bars | 8 MPa, a quarter of its strength | By the end 2.1 times the stretch after 2 h, read off Figure 7 | [Polymers 2021, 13, 4132](https://doi.org/10.3390/polym13234132) |
| PETG | 20 h, pulled along its lines | 27 to 40 MPa, 54 to 79 % of its strength | Whether any broke is not said | Polymers 2025, 17, 2075 |
| ABS | 3 h at 25 and 40 °C | 10 and 20 MPa; share not said | Did not break | [doi 10.5545/sv-jme.2022.191](https://doi.org/10.5545/sv-jme.2022.191) |
| PLA | 3 h planned at 60 °C | 10 and 20 MPa; share not said | Both broke | the same |
| ABS | 3 h planned at 60 °C | 20 MPa; share not said | Broke after about 3 minutes | the same |
| ABS, printed upright | 10 minutes, stretched and held, 10 bars | About 13.7 MPa at the start, 10.3 at the end, worked out from Table III; share of its strength not said | No break mentioned. Lost 25 %, lying bars 23 % | [Mechanik 2021, 12](https://doi.org/10.17814/mechanik.2021.12.16) |
| ASA | Nothing found | | | |

## What the reference cannot do

- **Large movements.** It takes every part as if it hardly moved. A leaf that bends by 39 % of its length really moves 11 % less than it says, and a strip that bends
  by 21 % moves 3 % less. So it errs on the safe side there, but by more than its stated error
- **Walls that touch.** It refuses a case in which two walls of one part would meet
- **Plastic that yields.** Strain grows with the load to the end. Real bars that bend bear more than that, see the table above
- **Infill.** The core of a filled part is a soft solid body with given numbers. Nobody measured them, and a real grid can buckle

## What nobody has measured yet

We looked for these and did not find them, or could not read them:

- Any of our own parts, printed and broken
- A constant load that pulls layers apart, in any of these plastics. The nearest is ABS held at one length for 10 minutes. We searched for it in December 2026
- A lasting load at a notch or a corner, or one longer than 170 hours that we trust
- Anything lasting on printed ASA. One paper that seems to cover it, doi 10.1515/eng-2024-0084, we could not open
- A hole, a rounded corner or a screw across layers
- A bracket, ring or snap arm in plain PLA, PETG, ABS or ASA with all its sizes and its load at the break
- How far from a notch between two layers the strain counts
- Partly filled parts with all sizes and the strength of the same plastic, except for one hook and one connector whose drawings are not complete
