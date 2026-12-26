# Bars and parts that others broke

`broke.txt` has the loads, each with its table. `strength-judge broke published` puts them beside the rules that turn a
stress into a word, and asks for each bar: would "holds" have been said at the very load that broke it?

The careful end of a limit is the lower of the weakest plain bar of the same source and its mean over 1.5. With a scatter
instead of single bars, it is the lower of the mean over 1.5 and the mean less three times the scatter times the root of five: no source here says
what its scatter is, so it may be the error of the mean of five bars.

A row that chose a rule cannot prove it. So the rows are kept apart:

| Bars | Their part in the rule | Count | Broke at a load allowed without a safety | With a safety of 2 | Broke at so many times the careful end: least, middle, most |
|---|---|---|---|---|---|
| Plain, lines cross | chose it | 60 | 1 | 0 | 0.99, 1.4, 1.7 |
| Plain, lines one way | chose it | 23 | 2 | 0 | 0.98, 1.8, 3.1 |
| Notch or hole, pulled | chose it | 110 | 0 | 0 | 2.4, 5, 8 |
| Notch, bent | known before it | 124 | 0 | 0 | 2.2, 5.8, 12 |
| Plain, lines cross or not said | tests it | 75 | 0 | 0 | 1.2, 1.5, 1.8 |
| Plain, lines one way | tests it | 30 | 0 | 0 | 1.6, 2.2, 3.4 |
| Notch, bent, ABS | tests it | 18 | 0 | 0 | 2.8, 3.9, 5.6 |

What this says:

- No bar broke at a load that the rule allows with its safety of 2. The closest one broke at twice such a load
- Three plain bars broke just below the careful end. Without a safety the rule is not careful enough
- At a notch the rule asks for 2 to 12 times less than bars bear. That is waste, not danger, since these are elastic sums
  and plastic yields before it breaks. The pull here is the one 0.25 mm away from a sharp line. A rounded notch counts with
  its surface, but with no more than a sharp one of the same width and depth
- 1 mm away from a sharp edge is too far to look. Four small bars of `cicero-2020` have a round notch 0.5 mm wide. Taken for a
  sharp one, and by the pull 1 mm beside it, they broke at 0.76 to 0.78 of a load that would be allowed

What it does not say:

- All 18 tests with a notch are flat ABS bars from one printer, with the notch inside the layers. **No notch, hole or
  corner across layers was tested, no rib, no screw, and no whole part**
- Most plain bars that test the rule are judged by the mean of their own row. So they show how much single bars differ,
  and not whether a data sheet fits a print
- Three hooks and a tube are listed without a verdict, as their sources give no strength of plain bars

The shape of the bars of `torabi-2026` is taken from the text of the paper: 8 mm thick, 16 mm left above a notch 16 mm deep,
96 mm between the supports, notches with parallel sides or opening by 90 degrees. Their drawing was not compared.

## Loads that stay

| Plastic | Longest test | Load | What happened | Source |
|---|---|---|---|---|
| PLA | 168 h, pulled, 5 bars | 7.5 MPa, a quarter of its strength | No break reported. Stretched 1.8 times as far as after 2 h | [Polymers 2021, 13, 4132](https://doi.org/10.3390/polym13234132) |
| PLA | 170 h, bent, 1 bar | 4.8 MPa | No break reported, was still moving | [arXiv 2302.11240](https://arxiv.org/abs/2302.11240) |
| PETG | 168 h, pulled, 5 bars | 8 MPa, a quarter of its strength | No break reported. Stretched 2.1 times as far as after 2 h | [Polymers 2021, 13, 4132](https://doi.org/10.3390/polym13234132) |
| ABS | 3 h at 25 and 40 °C | 10 and 20 MPa | Did not break | [doi 10.5545/sv-jme.2022.191](https://doi.org/10.5545/sv-jme.2022.191) |
| PLA | 3 h planned at 60 °C | 10 and 20 MPa | Both broke | the same |
| ABS | 3 h planned at 60 °C | 20 MPa | Broke after about 3 minutes | the same |

All of these pull or bend along the layers. Nothing was found for a load that stays and pulls layers apart, for one at a
notch, or for ASA. So no table of others can carry a "holds" for such a load.

## How far a plastic evens out a peak

The stress 0.25 mm away from a sharp edge counts here. A bond bears a sharper peak than that only if its toughness `K` and
its strength `s` fit: `(K / s)² / 2π` is the distance over which it evens a peak out. So 0.25 mm needs a `K` of at least 0.04
`s`, in MPa and MPa·√m: 0.6 for a bond of 15 MPa, and 1.2 for one of 30 MPa.

| Plastic | Crack | Toughness | Strength in the same source | Distance | Source |
|---|---|---|---|---|---|
| PLA | in the layers, between lines | about 5 MPa·√m, read from a figure | 54 MPa, bars of another chapter | 1.4 mm, not strictly valid as the plastic flowed | [Spoerk 2018](https://biblio.ugent.be/publication/8620147) |
| PLA | between layers | 1.1 to 1.7 kJ/m² | not measured | 0.25 mm or more up to 47 MPa | [doi 10.1016/j.compstruct.2023.117213](https://doi.org/10.1016/j.compstruct.2023.117213) |
| PLA | between layers | 0.39 kJ/m² | not measured | 0.25 mm or more up to 28 MPa | [doi 10.1007/s00170-021-08124-w](https://doi.org/10.1007/s00170-021-08124-w) |
| PLA | between layers | below 0.05 to more than 6 kJ/m², by heat and height of the layers | not measured | from almost none to far more | [Spoerk 2018](https://biblio.ugent.be/publication/8620147) |
| PEEK | between layers | 0.64 MPa·√m | 30 MPa between lines, not between layers | 0.07 mm, if layers are as strong as lines side by side | [Polymers 2022, 14, 5521](https://doi.org/10.3390/polym14245521) |

An energy becomes a `K` here with 2800 MPa and a ratio of 0.35. **No open source has both numbers for the bond between
layers of one print.** So 0.25 mm is not proven for a pull across the layers, and strong bonds of little toughness may even
out less. That is why the stress beside a sharp edge counts ten times there. At 28 MPa this asks for a bond of 0.004 kJ/m².
The weakest bonds of Spoerk took too little energy for the device to measure, so they have no number, and even the ten is not
proven for every print. Four studies of ABS that could tell more are not open.

## Sources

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
- **torabi-2026**: Torabi and others, thick notched ABS bars, [Polymers 2026, 18, 2799](https://doi.org/10.3390/polym18212799)
