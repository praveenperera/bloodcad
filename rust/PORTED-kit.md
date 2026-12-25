# What of the kit is ported

This table is for people who port the Blood package `kit`, which holds designs, their checks and their files. It lists the
options of a part and what a report says of them. "Same" means the same meaning, limits and refusals.

| Blood file | Rust | State |
| --- | --- | --- |
| `design` (`body_gap`), `body_gap` | `part.rs` (`Part::with_body_gap`), `checks/gaps.rs` | same. A length that bodies which touch would pass is refused when it is asked for, and not only when the design is judged |
| `design` (`relief`), `relief` | `relief.rs`, `piece.rs` (`Piece::new`) | changed, see below |
| `advice` | `tips.rs` | changed. The tip is a note of the report, written for the language as `turn(180deg, around: X)`. Its support is an estimate, so that no check waits for it. A part with more than 100,000 triangles is told that nobody looked, and a search that fails is told too. Contact counts after the relief of each way, as in Blood. Where the first layer has no upright walls, the narrowed solid is measured, and not its footprint. [docs/directions.md](docs/directions.md) shows it |
| `printer` (`first_layer_relief`) | `printer.rs` (`Printer::first_layer_spread`) | same |
| `make` (`PartFact`), `report` (`PartEntry`) | `piece.rs` (`PrintedPiece`), `export/report.rs` (`parts`) | same for slots, relief, supports, brim, the thinnest wall and a sharp edge. `decides_supports` and `better_print` are not there |
| `make` (`thinnest`), `report` (`wall_text`) | `walls.rs` (`Walls`) | changed, see below |
| `report` (`ValueEntry`), `file` (`FileEntry`) | `input.rs` (`Input`, `InputFile`), `export/report.rs` (`inputs`) | changed, see below |

## The relief of a first layer

- **It takes the outline through the middle of the first layer**, where a slicer cuts it. Blood takes only the faces that lie
  flat on the bed. On a part with upright walls both are the same. Around a bevel, on a ball, or where one corner is a hair lower
  than the rest, Blood cuts away everything that is above the bed but in the first layer: a ball loses all of that layer
- **Holes get wider and the outside gets narrower**, both by the same width, as in Blood
- **A place without room for it is refused** with its width and where it is, and so is a relief that would lose a whole area or
  hole. A part never loses a foot without a word. Nothing is left out when the search for narrow places ends early: that is a
  fault too
- **Thin walls without `least_width` are measured after it**, so a relieved first layer narrower than the slicer's line still warns.
  An explicit `least_width` measures the unrelieved bodies, as in Blood, so an untouched inlay or a leaning foot does not inherit a
  weaker or mismatched first-layer limit
- **Overhangs are those before it.** The first layer spreads over the step again, so nothing hangs there. This is as in Blood
- **A relief of zero is none**, and gives the same digest and the same files as a part without one

## The thinnest wall in the report

- **The number is that of the exact search**, `Solid::thinnest`, as in Blood. It is not that of the check `body-width`, which cuts a body
  at chosen heights and says nothing about the places between them
- **A search that ends early says so without failing the design.** Walls are measured on demand under an inner time limit, so
  `verify` and `--ends` do not pay for them and inner expiry yields `Walls::NotKnown` (`is_known: false` in `report.json`) without
  tripping an outer `Budget`, while an outer stop or shorter deadline still stops the search promptly without poisoning the piece. Blood
  refuses the model then
- **It is no check.** A thin wall may be what somebody wants, so it has no limit and no verdict
- **A part with a relief is measured without it**, since the step around the first layer is no wall. This is as in Blood

## The inputs in the report

- **An input has a kind**: a quantity, a count, a switch, a choice, a text or a file. `number` has the value with its unit (exact JSON
  integers for counts), so nobody has to read it out of a text. Blood has the unit as a word beside, which is `text` or `switch` where
  there is none
- **A file is an input like any other**, keeping `report.json` at version 1 with the path in `value` and its SHA-256 and byte count under
  `file` (the design digest still hashes `"path sha256:..."`). In Blood a model asks for its files apart from its dimensions, and the
  report lists them apart
- **`is_default` is about the value**, so `width=6cm` is the usual width of 60 mm. A path that somebody gives is never the usual one,
  as it goes from another folder. The digest does not depend on it
