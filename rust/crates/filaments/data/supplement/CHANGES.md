# Changes of the engineering supplement

## 1.9.0

- Older data sheets of Overture, of January 2024, give other averages for seven products of the same name: PETG and its
  refill, PLA and its refill, PLA Professional, Super PLA+ and Matte PLA. A spool may be the plastic of either sheet. So
  both editions are data now, with their versions, and the lower value counts against a part. No part of these products
  holds until somebody says which edition belongs to the spool. For PETG the older sheet has 31.9 MPa along the layers
  in place of 47.9 MPa, and a stiffness of 1472 MPa in place of 2311 MPa
- An edition can say which results of the present one it lacks, in `lacks`. Before, one that lacked any was refused

No value that was there before changed.

## 1.8.0

- Overture PETG and its refill have a stiffness across the layers, 2200.1 ± 52.4 MPa, and a strength in a bend there,
  57.6 ± 5.6 MPa. The text behind the page has a blank inside both numbers, so the catalog left them out. With them the
  solver can judge parts of these two products
- American Filament Tough Pro PLA+ has the stiffness of its other two columns, 2865 and 2477 MPa in a pull and 2414 and
  2352 MPa in a bend. They are numbers without a spread, so no part holds by them

No value that was there before changed.

## 1.7.0

- An edition of a sheet has the standards of its tests and the sizes of the bars that it draws. The reader compares both
  with the present edition, beside every average and direction. If one differs, the edition tells nothing about the
  bars. All of them are the same in the nine Polymaker sheets, so every treatment that was settled stays so
- What editions contradict on the print is a warning now, which every answer shows. It still counts as not said, and
  changes no limit. It names the layers at the top and the bottom too, and for PolyLite PC the heat of the air

No measured value changed.

## 1.6.0

- Other editions of the nine Polymaker sheets are data now, each with its address, its date and all of its results. The
  reader compares every average with the present edition. If all are the same it is one series of tests, and one edition
  may say what another leaves out. If one differs, no edition tells anything about the bars
- That settles the treatment for five more products: PolyLite CosPLA Version B, PLA, PLA-CF and PETG, and PolySonic PLA.
  The bars rested at room temperature for 24 h. PolyLite PC stays open, since its sheets advise to anneal parts and do
  not say whether the bars were
- Where editions print another `±` behind the same average, the larger one counts. That is so for CosPLA Version B, with
  0.9 in place of 0.4 MPa along the layers. All of them are shown
- Six older editions are copies of the Internet Archive from the address of the maker, who does not serve them any more.
  Each has the day of its copy and the digest that the archive gives
- The results of the sheet of Polymaker PLA Pro (`polymaker/PLA/polymaker_pla_pro`) are new. The catalog has that product
  without any strength. The sheet says nothing about a treatment, so no part holds by them yet
- That it replaces PolyLite PLA Pro and PolySonic PLA Pro with a weaker recipe is a warning of its own now, with the
  strengths of both. So is the melt index of PolyLite PLA Pro, which changed while no strength did

No measured value changed.

## 1.5.0

- Three sheets of Polymaker do not say what was done to their bars, and an older edition of each does, with the same
  results: PolyLite PLA Pro, PolyLite CosPLA Version A and PolySonic PLA Pro. The bars rested at room temperature for
  24 h, which is no treatment. Both editions are named
- The two editions differ on the heat of the bed, and for the two of PolyLite on that of the nozzle. So these count as
  not said, and both numbers are shown
- PolyLite PLA Pro and PolySonic PLA Pro carry a warning: a weaker recipe with the name Polymaker PLA Pro replaces them
- The entry `polymaker-polylite-cospla/bars` is now two, one for each version

No measured value changed.

## 1.4.0

- The index says everything about a test that an answer depends on: all settings of the print, what the `±` means, the
  humidity, how a load came and went, and the kind, the address and the revision of the document

No number changed.

## 1.3.0

- `confirmed.json` keeps apart the 740 values of the catalog whose words stand in their document, and the 5 that were
  only seen there by eye

No number changed.

## 1.2.0

- The ten numbers that were read off graphs were read a second time by somebody who did not know the first reading. Both
  readings stand in the record now. They agree within what each number may be off

No number changed.

## 1.1.0

- Every test says whether its bars were treated after the print, as with annealing, and whether they were dry or damp.
  Before, both stood in one text
- Nine sheets of Polymaker name the standard of a test once for bars in both directions. The catalog has it only for the
  flat ones, so it stands here for the upright ones too
- `confirmed.json` lists which values of the catalog were compared with their documents, and which were not found there.
  745 of 748 were found

No number changed.

## 1.0.0

The first version: 12 papers and 38 data sheets, each read whole on 2026-12-24.

From papers:

- Loads that stay: PETG of Devil Design for 5 h and 20 h, PLA Extrafill of Fillamentum and PETG PrimaSelect for a week,
  six plastics of Ultimaker for 3 h at 25, 40 and 60 °C
- Loads that come and go: PLA and PETG of Stratasys, PLA of Anet with four fillings, across the layers
- Strength along and across the layers: PETG PrimaSelect, PLA of BQ, ABS of PrintedDreams
- Walls, layer height and filling: PLA, ABS and PETG as the largest load, PLA of Lanbo as the stiffness
- Colors of the same line: EasyFil ePLA, Verbatim PLA, PLA and ABS of eSUN, PLA of Rambery

From data sheets that the catalog cites, for what it leaves out:

- How the bars of 40 products were printed, and what was done to them before the test
- Wet nylon: Overture Easy Nylon and PolyMide CoPA, of which the catalog has only the dry bars
- Fast prints: PolySonic PLA and PLA Pro, of which the catalog has only the slow ones
- Pulls that cross the lines or run square to them: eight products of Fiberthree
- The weaker one of two flat bars: Tough Pro PLA of 3D-Fuel and American Filament
- The version of Overture Matte PLA with carbon fibers
