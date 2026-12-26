# Which filament a part prints in

`feruscad-filaments` knows which product somebody prints with, and what has really been measured on it. It works
without a network. Nothing here says that a part holds: that is decided by the strength solver, from the measurements
that this crate gives it.

## The catalog

The products and the values that their makers publish come from the [Open Filament
Database](https://openfilamentdatabase.org) (MIT licence, in `NOTICES.md`, which goes along with every copy and every
release, and is in the program as `NOTICES`). `catalog.ndjson` is a snapshot of one commit: 2,324 products, 16,675
colors and variants, and 748 values for 128 of the products.

- Each value is of a product **line**. The database has no test of one color, so nothing here is one
- Values stay as the sheet prints them, in its unit, with its `±`, the line of the sheet, the address and the day on
  which it was read. They are converted when they are used, and never in the file
- What a sheet does not say is left out in the file and is "not said" in the program: 335 values have no direction
- A variant that has something else in it than its line gets no value of the line. That is told by the tags of the
  database and by words in the names, such as glow, silk, matte, marble, wood or carbon. A new tag counts as a change
  until somebody says otherwise. A color with the name of a metal, such as copper or silver, may be a pigment or a
  powder. The database does not tell which, so it counts as a change too. Something that every variant has is of the
  line. If there is only one variant, nobody knows that, so its tags count as a change

## Choosing a product

By its exact id only, a path such as `polylite/PLA/pla_pro` or its uuid:

```rust
let catalog = Catalog::bundled()?;
let choice = catalog.choose("polylite/PLA/pla_pro", Some("black"))?;
```

`catalog.find("PLA Pro")` lists every product with these words, and also finds the number under the bars of a spool. It
never chooses: `choose("PLA Pro", None)` is refused with that list, since several makers sell something of that name.
An id that the database has replaced is refused with the new one.

## Taking a newer catalog

The tool reads a packed archive in memory. It unpacks nothing to the disk, runs nothing of it and uses no network, so
get the archive first. In the folder `rust`:

```sh
commit=c2834d9bba51533b8867ad4dbd04632bae28161c
curl -fLo ofd.tgz https://codeload.github.com/SimplyPrint/open-filament-database/tar.gz/$commit

# makes the snapshot again and fails if one byte differs from the one in the repository
cargo run -p feruscad-filaments-update -- check ofd.tgz

# says what another archive would change, and writes nothing
cargo run -p feruscad-filaments-update -- changes ofd.tgz

# takes it
cargo run -p feruscad-filaments-update -- take ofd.tgz
```

`take` writes nothing when a value that a product already had would change or go. Read the list, compare the values
with the sheets, and then add `--accept-changed-values`. Change the digest in `crates/filaments/tests/catalog.rs` in the
same commit. A field of the database that the tool does not know stops it, so that a value for one color, for example,
cannot get lost without a word.

### Comparing values with their documents

The database is written by many hands, so a value counts only after somebody found it in the document that it comes
from. `confirmed.json` in the supplement lists these documents, each with a digest of the values that came from there.
A value that is new or changed in a newer catalog is therefore not confirmed until somebody has looked again:

```sh
cargo run -p feruscad-filaments-update -- unread # what to open, by address

cargo run -p feruscad-filaments-update -- compared ADDRESS --on 2026-12-24 \
  --not-found "arianeplast/PLA/cf_pla impact strength with a notch direction not said: 4 kJ/m2=it cannot be read"
```

A value whose words do not stand in the document as they are, but that somebody saw there, say in a picture, is named
with `--by-eye "…"`. The report keeps the two kinds apart. Then seal the supplement as below. A value that is not
confirmed stays in the report with that word. No part holds by it, and a low one still counts against a part.

## The engineering supplement

The catalog has no creep, no fatigue and no walls, and it leaves out how the bars of a sheet were made. That is in a
second dataset, `crates/filaments/data/supplement`, with a version of its own and a list of changes. It has one file per
document that somebody opened and read: 12 papers and 39 of the data sheets that the catalog cites, with 349 records.
Numbers and references are copied from them, and no text, figure or file.

A file of a source looks like this, and everything in it has to be there:

```json
{
  "source": {
    "kind": "paper", "title": "...", "by": "...", "address": "https://doi.org/...", "published": "2025",
    "revision": "not said", "licence": "CC BY 4.0", "read_on": "2026-12-24", "note": "not said"
  },
  "shared": { "made": "printed", "standard": "ISO 527" },
  "records": [
    {
      "id": "across-black",
      "product": { "catalog": "polylite/PLA/pla_pro", "variant": "black" },
      "measured": {
        "kind": "strength", "unit": "MPa", "average": 40.5, "plus_minus": 1.5,
        "means": "standard deviation", "weakest": "not said"
      },
      "bars": 5, "direction": "across the layers", "conditioning": "24 h at 23 °C",
      "treated": "no", "water": "not said", "test_celsius": 23, "humidity_percent": "not said",
      "found": "Table 1", "reading": "printed", "note": "not said",
      "print": {
        "printer": "not said", "nozzle_mm": 0.4, "layer_mm": 0.2, "walls": 3, "infill_percent": 100,
        "pattern": "lines", "raster": "±45°", "nozzle_celsius": 215, "bed_celsius": 60, "speed_mm_s": 50
      }
    }
  ],
  "catalog_bars": []
}
```

- What the source does not say is written as `"not said"`. A field that is left out, misspelled or there twice refuses
  the whole file, and the error names the file, the record and the field
- `kind` of the source is `paper`, `data sheet`, `standards body` or `own test`
- `product` is `{"catalog": path, "variant": id}`, or `{"maker", "line", "variant"}` for one that the catalog does not
  have, or `{"not_named": "PLA"}`. A color that fits several variants is `{"unclear": "transparent"}`. Only a product
  that is named is evidence for one
- `direction` is `along the lines`, `crossed lines`, `square to the lines`, `in the layers` (when the way of the lines
  is not told), `across the layers` or `not said`. `made` is `printed`, `molded` or `strand`
- `conditioning` is what was done to the bars before the test, in the words of the source. `treated` tells whether that
  changed the plastic: `no`, or how, such as `annealed at 80 °C for 6 h`. Drying the filament and resting bars in the
  air of a laboratory is no treatment. `water` is `dry`, `damp` or `not said`
- `measured` is one of
  - `strength`, `stiffness`, `bending strength`, `bending stiffness` in MPa, GPa, psi or ksi, and `load` in N for bars
    with hollows. With `each` and a list of single bars, or with `average`, or with `unnamed` for a number that the
    source does not call an average. `means` tells what stands behind `±`: `standard deviation`, `standard error`,
    `half of the range`, `95 % confidence` or `not said`
  - `endured`: `stress`, `unit`, `time`, `time_unit` (s, min, h, d), and `outcome`, `held` or `broke`
  - `creep strain`: the same, with `strain_percent` and `counts`, `all strain` or `after the first moment`
  - `fatigue`: `loading` (`pull`, `bend`), `highest`, `unit`, `ratio`, `hertz`, `cycles`, `outcome`
  - `calibration`: `asked_mm`, `got_mm` and `size`, `flat`, `height` or `hole`
- `reading` is `printed`, or `{"off_a_graph_within": 0.03, "read_again": 1.12}` for a number off a graph: how far it may
  be off, and what somebody else read who did not know the first reading. Two readings further apart than that are
  refused
- What several records share stands once in `shared`
- `editions` with `shapes`, and `replaces`, are only for data sheets in the dataset, and most have none. They are
  described [below](#several-editions-of-one-sheet)
- `catalog_bars` is only for data sheets: how the bars were printed whose values the catalog took from that address. It
  is refused where the catalog itself says it, so the two can never say different things. `standard_of_pulls` and
  `standard_of_bends` are for a sheet that names a standard once for bars in both directions

### Adding a source or changing a number

Open the document itself and read all of it. A number from a search result, a shop or a language model does not count.
Write the file into `sources`, tell the change in `crates/filaments/data/supplement/CHANGES.md` under the new version, and seal it:

```sh
cargo run -p feruscad-filaments-update -- seal 1.10.0
```

This reads every file, looks for its products in the catalog, prints which records are new, changed or gone, and writes
the index with the digests. A record counts as changed when anything about it does that an answer may depend on, also a
setting of the print or what its `±` means. Only notes and places in the text do not count. A change needs
`--accept-changed-values`, and a changed file needs another version. The program refuses files that differ from the
index.

## What is known about one filament

```rust
let filament = Filament::choose("polylite/PLA/pla_pro", Some("black"), &[])?;
println!("{}", filament.report());
let profile = filament.profile(); // for the strength solver
let selection = filament.selection(); // product, variant, and version and digest of all data
```

```sh
cargo run -p feruscad-filaments-update -- coverage polylite/PLA/pla_pro black
cargo run -p feruscad-filaments-update -- coverage overture/PETG/petg --edition "Version 5.2"
cargo run -p feruscad-filaments-update -- coverage # counts all products
```

The report lists what is known by property and direction, what no printed bar was tested for, which values do not go
together, and what keeps the rest from being evidence. These rules hold:

- A value of a maker is of the line, and every report and measurement says "measured on the line, not on one color"
- A test of one color is of that color. If a paper does not say the color, it is of no color
- A variant with something else in it than the line gets the values of the line as those of another product. That it
  wears out a nozzle is nothing else if the line has fibers
- No part holds by a value without a direction, from molded bars, or that nobody found in its document. Such a strength
  may still be right and of the weakest direction, so it lowers what a part is known to take, along the layers and
  across them, and never raises it
- Layers hold together no better than bars that were pulled in them. So a low value of such bars lowers what is left
  across the layers too
- Bars that were annealed or treated in another way, bars without a word on it, dry ones of a plastic that takes water,
  fewer than three bars in whatever form, and an average without its `±` or its weakest bar carry no answer for a part
  that was not treated. If they took less than the good ones, they count against it
- Only the solver judges. The last lines of the report are what it says about a part that was not treated, with
  everything that it takes for granted. `Filament::lacks` asks it again as if one more test were there, to tell which
  one would help
- A polyamide (nylon, also with fibers) counts as damp unless its user says that it stays dry, and so does any filament
  whose damp bars were weaker. `Filament::takes_water` gives the reason
- The report says what each `±` is, or that its source does not say it. A standard deviation and half of the range count
  as the spread of the bars. A standard error and a confidence tell how well the average is known and not how far
  single bars lie apart, so they count as no word on the spread. A `±` that its source does not explain may be either.
  So it counts as the worse of the two, the standard error times the root of the number of bars, or of five where nobody
  says how many. The answer says so
- Two values that lie further apart than their `±` are both kept and shown, with what the tests differ in. For bars that
  are wet or printed fast, the report shows them next to the ones of the catalog
- An answer has to hold the `selection`. When a dataset changes, its digest changes, and so an old answer is stale

## Own measurements

A file of your own has the form of a source, with `"kind": "own test"`. It has to give the value of each bar and say how
the bars were printed:

```rust
let file = UsersFile::read("bars.json", &text)?;
let filament = Filament::choose("polylite/PLA/pla_pro", Some("black"), &[file])?;
```

Everything from it is marked as yours, in the report and in the profile, and the digest of the file is a part of the
selection. If the sheet of your product has [editions with other averages](#editions-with-other-averages) and you name the
one of your spool, give the same name as the `revision` of your file. Otherwise your bars may be of the other plastic, and
then they only count against a part. A filament that the catalog does not have is chosen with `Filament::from_files`, by
exactly the maker, the line and the color that your file gives it.

## What the data can answer today

Counted on 2026-12-24 with `coverage`, for the catalog of commit `c2834d9b` and the supplement 1.9.0. Of its 2,324
products,

- **12 have strengths in both directions** for a load of a moment, on a part that was not treated and stays at 23 °C.
  They are PPS-CF of Bambu Lab, 3 of Overture (Easy PLA, Rock PLA and ASA), and 8 of Polymaker (PolyLite PLA, PLA Pro,
  PLA-CF, PETG and both versions of CosPLA, and PolySonic PLA and PLA Pro)
- **9 answer a question today.** The solver needs to know how far a part bends before it says that a part holds, and
  these have a stiffness too: PPS-CF of Bambu Lab and the 8 of Polymaker

**7 more of Overture wait for one word of whoever has the spool**: PETG and its refill, PLA and its refill, PLA
Professional, Super PLA+ and Matte PLA. An older sheet gives other averages for the same name, so a spool may be of
either. With the present edition named, all 7 have strengths in both directions, and PETG and its refill answer a
question. See [below](#editions-with-other-averages).

Easy PLA, Rock PLA and ASA lack a stiffness, and so do 5 of the 7. For these a part gets the answer "not supported".
See [below](#the-stiffness-that-overture-does-not-give).

| Of 2,324 products | Products |
| --- | --- |
| with a value of any kind, also of one that nobody could compare | 132 |
| strength along the layers, printed bars: all lines along the pull | 12 |
| the same, crossed lines | 12 |
| the same, all lines square to the pull | 8 |
| the same, way of the lines not said | 45 |
| strength across the layers, printed bars | 42 |
| strength without a direction, 1 of them on a page that did not open | 30 |
| stiffness across the layers, printed bars | 31 |
| a load that stayed on printed bars, along the layers | 3 |
| a load that stayed on printed bars, across the layers | 0 |

What the products have that somebody pulled across the layers, for a load of a moment:

- **12 products** have what it takes: printed bars, an average with its `±`, a standard that sets the heat of the test,
  and a word on what was done to the bars, which was no treatment
- **7 more products** of Overture have the same, but in editions of the sheet that give other averages
- **2 more products** of Polymaker have the same, but nothing says whether the bars were annealed: PolyLite PC, whose
  sheets advise it for parts, and the new Polymaker PLA Pro. One question to the maker would settle each, and `coverage`
  names them in a row of their own
- The filling of all these bars was 100 %. No sheet says how the lines ran, how many bars were pulled or what its `±`
  is. The solver takes the bars for three or more and the `±` in its worse reading, and every answer says so
- **11 more** have it for a part that is annealed as their bars were: nine of Bambu Lab, and the two nylons whose damp
  bars were tested, Overture Easy Nylon and PolyMide CoPA
- **10 fall short.** Four nylons of Bambu Lab have no test of damp bars. 3D-Fuel, American Filament and Voxel give one
  number without a spread. The test on PETG PrimaSelect was on a color that the paper does not name clearly. For
  Overture Silk PLA and ASA Aero of Bambu Lab the `±` is so large that in its worse reading nothing is left
- The other products have no printed bars that were pulled across the layers, or their sheets do not say the direction

### Coverage by question

`coverage` also counts for how many products the solver has a limit that a part may hold by, and which single test the
others lack. A test here is one of three printed bars or more with everything about them told. The part is not treated
and stays at 23 °C:

| Question | Products | What the others lack |
| --- | --- | --- |
| a load of a moment along the layers | 12 | 2 a word on treatment, 7 a word on the edition, 11 bars that were not treated, 2,291 a pull with crossed lines, 1 a word on its `±` |
| a load of a moment across the layers | 12 | 2 a word on treatment, 7 a word on the edition, 11 bars that were not treated, 2,288 a pull of bars printed standing up, 4 a word on their `±` |
| how far a part bends | 9 | 2 a word on treatment, 2 a word on the edition, 10 bars that were not treated, 2,300 a pull with crossed lines, 1 a word on its `±` |
| a load that stays for an hour, along | 0 | 10 one load that stays, 2,313 more than one test, 1 a word on its `±` |
| the same across | 0 | 10 one load that stays, 2,310 more than one test, 4 a word on their `±` |

No sheet says how the lines of its bars ran. Then only the lower one of the values along and across the layers counts,
for a stiffness as for a strength.

For five products no further test helps as long as nobody says what the `±` of their published bars is. In its worse
reading some of these bars may have carried nothing, and no good bars outweigh that. Across the layers these are ASA Aero
and PA6-GF of Bambu Lab and Overture Silk PLA, and Devil Design PETG for bars that were pulled square to the lines, which
counts in both directions. For Overture Easy Nylon it is the stiffness of its damp bars.

The 11 without untreated bars are the ones from above whose values hold for a part that is treated as their bars were.
They are never in the same number as the first 12.

**No product has enough for a load that stays**, not even for an hour. For 10 of the first 12 products one test would
change that: at least three printed bars of the product, not treated, that hold a load at 23 °C for as long as somebody
asks. For a load along the layers these are flat bars with crossed lines, and for a load across the layers bars printed
standing up. PolySonic PLA and PolySonic PLA Pro name two ways of printing (46.7 mm/s at 210 °C and 300 mm/s at 230 °C),
so each needs a load that stays in both ways unless you name how the part prints. The other 2 of Polymaker need the word
on treatment as well, the 7 of Overture the word on the edition, and all others a pull test. If any source of the product
names a way of printing (also from pulls, stiffness, treated bars or values that nobody confirmed), each known way has to
hold the load for so long unless you name how the part prints, and bars that broke within the time lower what is left.
The answer names the ways that were tested.

### The stiffness that Overture does not give

Without a stiffness across the layers nobody can tell how far a part bends, and for 8 products of Overture with strengths
in both directions there is none. The sheets of Overture for PETG and its refill (V5.2) give it, 2,200 ± 52 MPa. Those
for Easy PLA, Matte PLA, PLA and its refill, Rock PLA, PLA Professional, Super PLA+ and ASA (V5.1) give one for flat bars
only, and do not say how their lines ran. The same is missing for Silk PLA.

This is where we looked on 2026-12-24: the sheets that the catalog cites, the ones in the wiki of the maker, and older
ones of January 2024 (V1.1 and V2.1) at its shop, for PLA, PLA Professional, Matte PLA and Super PLA+. None has it. We
found no older ones for the others. The pages of the shop did not open. No value of another product stands in for it.

One pull of bars with crossed lines, with its stiffness, settles it for each of the 8. So does the stiffness of bars
that printed standing up, which the maker has published for its PETG.

### Several editions of one sheet

The present sheets of Polymaker leave out what was done to the bars. Older ones say that all bars rested at room
temperature for 24 h before the test, and name no treatment. So `editions` in a file of a source holds what other
editions of the sheet say: the address at the maker, the version, the day on which it was read, how the bars were
printed and treated, the standards, the sizes of the bars in the drawings, and every result that the present edition
has too. This rule decides what follows:

- If every average, direction, standard and shape of the bars is the same, it is one series of tests, and one edition
  may say what another leaves out. If a standard or a shape differs, no edition says anything about the bars. A shape can
  only differ where both editions draw the bar
- If an average differs, the spool may be of either edition. That is told in the [next
  part](#editions-with-other-averages)
- Where editions print another `±` behind the same average, the largest one counts, and the report shows it beside the
  present one
- Another setting of the print does not part a series, since the same averages down to the last digit are those of the
  same bars. What editions contradict counts as not said. A `Warning` of the profile has what each of them says, so the
  report and each answer of the solver show it
- A result that was not compared refuses the file. What an edition does not have, or not in a way that can be compared,
  is named in its `lacks`, by property and direction

All nine sheets of Polymaker have the same averages in every edition. That settled the treatment for the 8 products above.
The editions of PolyLite PC say that the bars rested for 24 h too, and all of them advise to anneal parts, so it stays
open whether the bars were. For CosPLA Version B the newer edition V5.5 has `± 0.9` in place of `± 0.4` MPa along the
layers.

An edition counts if the maker has it on a site of its own. Six of them are gone from there, and were read in the
copies that the Internet Archive took from the address of the maker. `kept_copy` names the copy, its day and the digest
that the archive gives for it, which the file has. A copy at a shop counts for nothing.

The editions do not agree on the print, though the results are the same. For most the bed or the nozzle was colder
before: 210 °C and 25 °C in place of 230 °C and 50 °C for PolyLite PLA Pro. Those of PolyLite had 4 layers at the top
and the bottom before, and 3 now. Nobody but the maker knows which is right, so all 9 products have the warning.
`other_settings` in an edition holds what `print` has no field for.

#### Editions with other averages

At its own shop Overture still has sheets of January 2024 with other numbers than those of now. A spool on a shelf can be
the plastic of either, and nobody but the maker knows whether the recipe changed or only the test:

| Product | Along the layers, now | Then | Stiffness along, now | Then |
| --- | --- | --- | --- | --- |
| PETG and its refill, V5.2 and V1.1 | 47.9 MPa | 31.9 MPa | 2,311 MPa | 1,472 MPa |
| PLA and its refill, V5.1 and V2.1 | 47.1 MPa | 46.6 MPa | 2,641 MPa | 2,636 MPa |
| PLA Professional, V5.1 and V2.1 | 36.3 MPa | 35.7 MPa | 2,679 MPa | 2,681 MPa |
| Super PLA+, V5.1 and V1.1 | 42.9 MPa | 44.1 MPa | 2,153 MPa | 2,228 MPa |
| Matte PLA, V5.1 and V2.1 | 20.9 MPa | 20.9 MPa | 1,879 MPa | 1,882 MPa |

Across the layers only the older sheet of the PLA has a value that can be used, 43.5 MPa in place of 38.9 MPa.

- Both editions are kept with their numbers, and neither carries a part. The gap in the answer names both
- Each of them still counts against a part. If own bars carry it, the lower value caps what is left
- One average that differs is enough, however little. It shows that the bars were pulled anew
- A load that would break the bars of both editions gets "not supported" too, and not "fails"

The way out is to name the edition that belongs to the spool. Then only that one speaks:

```rust
let filament = Filament::choose("overture/PETG/petg", Some("black"), &[])?;
assert_eq!(filament.editions(), ["Version 5.2", "Version 1.1"]);
let filament = Filament::choose_edition("overture/PETG/petg", Some("black"), "Version 5.2", &[])?;
```

With the present edition PETG and its refill answer a question again. With the older one nothing answers, since it has
no bars across the layers. The choice is a part of the `selection`. A word of the maker that the recipe is the same
would settle it for everybody.

Three more older sheets are there, for ABS (V2.1), TPU (V2.1) and PLA with carbon fibers (V1.1). The catalog has no
values of Overture for these, so there is nothing to compare. No older sheet was found for Easy PLA, Rock PLA, Silk PLA,
ASA and Easy Nylon. Older sheets were looked for only at the makers whose products carry an answer.

#### A new recipe with nearly the same name

**Look at the name on the spool.** Polymaker replaces PolyLite PLA Pro and PolySonic PLA Pro by another recipe with the
name Polymaker PLA Pro (`polymaker/PLA/polymaker_pla_pro`), which is weaker:

| Product | Along the layers | Across the layers |
| --- | --- | --- |
| PolyLite PLA Pro | 49.8 MPa | 36.5 MPa |
| PolySonic PLA Pro, slow and fast print | 41.2 and 39.3 MPa | 33.6 and 31.9 MPa |
| Polymaker PLA Pro, sheet V6.0 | 39.9 MPa | 25.4 MPa |

`replaces` in the file of the new sheet says so. Whoever chooses an old one gets it as a `Warning` of the profile, in
the report and in each answer of the solver. It changes no verdict, since the values are right for a spool of that name.
PolyLite PLA Pro has one warning more: between two editions its melt index went from 6 to 15.5 g/10 min while no
strength changed. So it is not sure that the strengths were measured again.

### How many bars, and what a `±` is

No document of a maker that was opened says it for the products above, nor for Overture Silk PLA. Read on 2026-12-24 were
their data sheets with the drawings of the bars, the other editions of those of Polymaker, the copies in the wikis of
Overture and Polymaker, the page of Overture on how to read a data sheet, and the pages of Bambu Lab on PPS-CF. The
download page of Overture did not open. So both stay assumptions, and every answer shows them.

The sheets name ISO 527 for their pulls. It asks for at least five bars in each direction (ISO 527-1:1993, 7.1), which
is more than the three that the solver assumes. A sheet that names it does not say that all of it was followed. It
leaves open what a `±` is: a report gives the "standard deviation, and/or coefficient of variation, and/or confidence
limits of the mean, if required" (12 o). That was read in the
[public preview](https://cdn.standards.iteh.ai/samples/4592/dc3c1553f7fc4d02b9613fd5d41e223e/ISO-527-1-1993.pdf) of
the edition of 1993. The one of 2019 has a clause of the same name at the same place, which its preview leaves out.

If the `±` is the standard error of five bars, single bars differ 2.2 times as much. Nobody can rule that out, so the
solver counts the worse of both readings. Of the 12 products, the 7 with two editions in their present one, and Overture
Silk PLA, it changes nothing for 14, as the average divided by 1.5 is lower still. For the other 6 less is left, in MPa
and before the safety factor:

| Product | Pull | If it were the spread of the bars | What counts |
| --- | --- | --- | --- |
| Bambu Lab PPS-CF | across the layers | 15.0 | 3.9 |
| Overture Matte PLA | across the layers | 7.3 | 2.9 |
| Overture Silk PLA | across the layers | 8.7 | nothing |
| Overture PETG and its refill | along the layers | 30.5 | 15.7 |
| Polymaker PolyLite PETG | across the layers | 28.5 | 24.0 |

As no sheet says how the lines ran, the value across the layers counts for a pull along them too where it is lower. For
Overture PETG it is the other way round: 15.7 MPa counts across the layers too. A maker who says what its `±` is, or how
many bars it pulled, can give these products more.

### Where the catalog says less than its sources

122 documents are behind the 748 values. 121 could be opened, and 740 of the quotes stand in them word for word. Five
more were found there by eye. For the impact strength of Arianeplast CF PLA the row is there, but its number cannot be
made out. Two values, of `inland/PETG/petg_regular`, are on a page that did not open. These last three are not
confirmed. No value had its directions mixed up. What the sheets say and the catalog leaves out is in the supplement:

- **Wet nylon.** Overture Easy Nylon takes 50.3 MPa across the layers when it is dry, and 14.4 MPa after 15 days in air
  of 50 % humidity. PolyMide CoPA takes 45.8 and 13.7 MPa. The catalog has the dry values only, and for CoPA not even
  that word
- **Lines along the pull.** The values of Fiberthree are of bars with all lines along the pull, 110 MPa for PA-CF Pro.
  Crossed lines take 85 MPa, and lines square to the pull 70 MPa
- **The weaker of two flat bars.** Tough Pro PLA of 3D-Fuel takes 40 MPa printed along x and 32 MPa along y. The sheet
  of American Filament has the same numbers and says that the bars were annealed. The one of 3D-Fuel does not
- **Hollow bars.** The bars of Voxel PETG+ PRO had a filling of 20 %
- **Fast prints.** PolySonic PLA and PLA Pro are weaker at 300 mm/s than at 46.7 mm/s, across the layers by 13 % and 5 %
- `nebula/PLA/pla_colorfil` yields at 8,700 psi and breaks at 7,700 psi, both in its sheet. These do not go together

### Are prints always the weakest across their layers?

Weaker in all 78 pairs, but only 3 name crossed lines and none lines square to the pull. `layers` lists all 78 pairs of
tests along and across the layers on the same plastic in the same state, 56 of pulls and 22 of bends. Across them the
bars took 5 % to 88 % less, and never more:

```sh
cargo run -p feruscad-filaments-update -- layers
```

That is no law. The closest are Overture PETG with 45.7 against 47.9 MPa, whose `±` overlap. The 3 pairs with crossed
lines are from one source, on PETG PrimaSelect. The other sources do not say how the lines ran. So for crossed and
square lines it is an assumption that nothing here speaks against, and not proven.

### What nobody has measured, as far as we know

- Loads that stay, across the layers, for any product. So no part that hangs from its layers gets an answer for longer
  than a moment
- Loads that stay for longer than a week, along the layers
- When printed bars of a product of the catalog break under a load that stays. Its records say what bars carried without
  breaking
- Loads that come and go, for a product of the catalog. The records are of others
- The size of prints. There is a form for it and no record
- Bars of our own. There is a form for them and no record

Two papers were opened and nothing was taken from them, 10.3390/polym14071301 and 10.3390/polym15102377. Four could not
be opened: 10.1007/s10856-009-3851-9, 10.1007/s10965-021-02707-7, 10.1016/j.finmec.2021.100016 and
10.1038/s41598-022-05005-4.
