# Design

One geometry engine, one typed SDK on top of it, and two ways to write a part: a Rust program, or a model in the
FerusCAD language that runs without a compiler. Both call the same SDK. An
older engine is the reference that results are compared with, and its kept results are in `reference/`.

## Crates

| Crate | Holds | May use |
| --- | --- | --- |
| `trig` | sines, roots and powers of plain numbers, with the same bits on every machine | nothing here |
| `units` | quantities, dimensions, the table of units | `trig` |
| `kernel` | solids, drawings, Booleans, rounds, text outlines, measuring. Plain `f64` in mm and degrees | `trig` |
| `files` | readers and writers for the files of other programs. Plain `f64` in mm | `kernel` |
| `feruscad` (SDK) | typed geometry, sizes, printers and fits, designs, requirements, verification, files, pictures of a design | `units`, `kernel`, `files`, `check`, `view` |
| `check` | reads finished files and judges them against facts | nothing here, on purpose |
| `view` | pictures of parts as PNG files, the self-contained offline HTML 3D viewer, and the program that builds both | `kernel`, `files` |
| `compare` | compares the exports of two engines, and exports with frozen results of the reference | `check`, `trig` |
| `lang` | syntax, types, evaluator, diagnostics | `units`, `feruscad` |
| `cli` | the `feruscad` command, with the presets of printers and the demo | all |
| `models` | five of the models in `models/` as Rust programs, to compare both ways | `feruscad` |
| `stress` | random parts that are judged against exact surfaces, and digests to compare two engines | `kernel`, `files`, `check`, and `feruscad` in tests |
| `release` | the papers of a release: licences, notices, version | nothing here |

`check` shares no code with `kernel`, so a fault in one does not hide in the other. The SDK holds geometric
requirements and their verdicts so Rust models can use the same checks. The language checks expressions
and can bound scalar guards over declared input ranges.

## Quantities

- Values are stored as `f64` in one consistent system: mm, tonne, second, newton, degree, kelvin. So force over
  area is MPa without a factor, and a right angle is exactly 90
- `Dimension` has whole exponents of length, mass, time, temperature and **angle**. Angle is a dimension of its own.
  It turns into a plain number only by name, as in `angle.radians()`
- Rust has a type for each dimension that the SDK takes: `Length`, `Area`, `Volume`, `Angle`, `Mass`, `Force`,
  `Pressure`, `Density`, `Time`, `Torque`. Operators exist only where the result has a type. `Quantity { value,
  dimension }` is the form for the language, with checked conversion to and from each type
- One table of units serves literals, parsing and printing in both
- `Positive<Q>` and `Clearance` can only be made from a finite value above zero. Contact, clearance and press fit are
  separate calls, so a gap of zero is an error and never a kind of clearance
- What two parts have in common is a type with a state for "could not be computed", which is `not_clear` in every check
  and never contact. Only shared material can be asked for its depth, and that is told together with a proof that no
  place is deeper than the limit. A search that ends early gives no depth

## Geometry

- `Path` (open) → `Loop` (closed, does not cross itself) → `Drawing` (outlines with holes) → `Solid` (closed, sound).
  Each step can fail, and a value of a later kind has passed it. There is no way to extrude an open path
- All operations take references and return `Result<_, Fault>`. No operation returns a damaged solid: refusing is
  right, guessing is not
- Measurements (`bounds`, `area`, `volume`, `gap`) return numbers at once, so that later sizes can depend on them.
  A measurement that cannot be decided is an error or an `Unclear`, and never a number
- Faces keep their identity and exact surface through operations. Names of faces survive changed sizes, or say why not
- Long work looks at a `Budget` (time, triangles, a flag to stop) and fails with `Fault` code `budget`. The caller sets it
  with `Budget::run(|| ..)`, and the language always does
- Long runs that need nothing from each other go on several threads: the checks of each part and each pair of parts, the pieces of
  a split part, the halves of a long join, and packing files. Only `in_parallel` of the kernel does that. It takes the budget along
  and keeps the order of the answers, so any number of threads gives the same bytes. A thread that waits for the others puts its
  own budget aside, since it can take on work of another caller meanwhile

### What the SDK offers to a model

Rust models and the language call the same functions. The language takes its types from them.

- Every value is cheap to clone, and functions take references. Nothing is changed in place: `cut`, `line` or `moved` return a
  new value
- `Path` starts at a point and grows by `line`, `arc` and `close`. `close` is where a loop that crosses itself is refused, so
  a `Loop` becomes a `Drawing` without a failure
- `Part`, `Body`, `Seam`, a fit between two parts and a requirement are values. A `Design` is made from lists of them in one
  call, which checks that names are unique and that every fit and requirement names a part of this design
- A clearance of a number and one of a `Fit` class are both above zero, and the printer turns a class into a gap.
  `PartFit::of_class` takes any class, also a press fit, for a model whose fit is an input
- A gap is larger than what its measure may be off, so parts that touch never pass as a clearance. A length is refused
  where the fit is made, and a class by `Design::new`, which knows the printer
- The closest place cannot tell whether a lid sits in the middle, so `PartFit::on_sides` also asks for the way to each side.
  It is a proof like that of `play_along`, and a side that nothing is proven about does not pass
- A clearance with play is proven by one bound for all places: the gap as modeled, less the most that a `PlayEnvelope` moves any
  point. Extreme poses are only looked at where that is not enough. They can show that a gap does not hold, and `PlayEvidence`
  says `Sampled` where they do not, which never passes. A motion takes each pose as a `kernel::Motion` of its own
- `PartFit::press_by` takes an overlap that no printer changes. It is larger than what it may be off by, or parts that only
  touch would pass as pressed, and an overlap whose depth is not known does not pass
- `PartFit::rests_on_with` takes `RestOptions`: the way that the weight pulls, and how far the part may still go that way
- A fit is between two sides, each an object that prints or one body of a part that prints in place. `Part::body_at` finds the
  body by a point in it, and `Design::new` looks again in its own part of that name. Only whole objects press
- A `PartItem` is an object that prints: a whole part, or a piece or loose pin of a split one by its number. Only the cut tells
  how many there are, so a number that is too large fails when the design is judged, and never passes
- A volume or a mass is that of the facets that print. The answer says so, as a round shape has a little more or less
- Files such as fonts come in as bytes that the caller has read. Their content is part of the digest

## Faults

`Fault { code, subject, reason, place, measured, required, hints }`. `code` is an enum with a stable text form, `place` a
point in the part, `measured` and `required` are quantities. A limit that was computed goes through `AtMost` or `AtLeast`
(`Fault::at_most`, `at_least`), which round it to the side that works, so what a text names is not refused when somebody types
it. Every hint is something the reader can do. The language adds the span in the source and the chain of calls. JSON output has
the same fields.

A model can `match` on a fault by its code and go on. A fault of the budget is no such value: it ends the run, so no model can
hide that a limit was reached.

## From sizes to a file

```text
Inputs (declared sizes with ranges) + Printer
        │ build: no files, no clock, no network, no randomness
        ▼
      Design (named parts, fits, movements, requirements)
        │ verify, consumes the design
        ▼
   Verified (the design, its report, a digest of name + inputs + printer + geometry + requirements)
        │ export
        ▼
   3MF, STL, parts.json, report.json with the digest
```

- Only `Verified` can be exported, and it cannot be changed. Changing a part starts from a new `Design`. So a report about
  an older shape cannot travel with a newer one
- `Verified` also holds which piece lies on which plate. OrcaSlicer knows a part by its place in the list, so `part-order.json`
  remembers every part that a folder ever had, and a `LayoutPolicy` says how an export goes on from there. `Preserve` keeps the plates and
  refuses another order. `RepackKeepingIdentity` packs all parts again and keeps the place of each one in the list, also where that is no
  longer the order of the design, which `is_repacked` notes. `Regenerate` starts anew. In a folder without files all three write the same
- A project that somebody saved over `<design>.3mf` is only replaced by a repack. It reads the settings of single parts and bodies, writes
  them into the new project and keeps them in `part-order.json` for later exports. The saved file stays as `<design>-tuned-<hash>.3mf`,
  which is there before the new one takes its place. Names, filaments and what the slicer notes for itself are no settings
- A `BedMargin` is never below zero and always leaves room on the bed, which `Printer` checks for every bed and margin. Packing and the
  check of the bed share one `PrintArea`. An edge without a margin has none that a part or its brim could reach into
- The clearance bias of a material goes on top of each class of fit, and every body between two sides has a say in it, also one without a
  known material, which counts as zero. `Design::new` refuses a gap of which the bias leaves nothing
- `Verified` and `Refused` list every `PrintedPiece` with what its files ask of the slicer and its thinnest wall. That number comes
  from the exact search through all walls, measured on demand under an inner time limit so an early search yields `Walls::NotKnown`
  without refusing a verified design (while still honoring any outer budget's stop or shorter deadline without caching that stop)
- A part is printed or a reference, by `PartRole`. The setters refuse options about printing on a reference, so no check has to ask for
  them. The printed view of `PieceSet` supplies plates, print order, tips and print checks. The assembly view adds reference parts for
  overlaps, fits, certificates, `assembly.3mf`, STEP and the viewer. Playback uses the scene indices of all pieces of each part.
  A design without a printed part is refused in `Design::new`
- Pressed and seated parts share material, which a checker of the files alone cannot tell from a mistake. The check of the fits hands on which
  pairs may overlap and how deep, and `parts.json` has them as `overlaps`. The checker measures the depth on its own and only takes the limit
- An `Input` keeps its kind and its unit (whole counts as exact JSON integers), and a file puts its path in `value` and its SHA-256
  and byte size under `file` in `report.json` (version 2). File comparison also reads version 1. The digest still covers `"path sha256:..."` for files and ignores `is_default`
- `part-order.json` is new before any 3MF file is, and goes back after all of them, so it knows every part of a project on disk
  also when the program is killed. It may then know a part that no project has. A fresh export that is cut off is followed
  only by another one
- All files are made before the first one is written. Files that somebody changed are never replaced without a copy, two exports never mix,
  and one that is stopped leaves each file whole, old or new. A loss of power is not covered. The same design gives the same bytes
- 3MF files, STL files and `parts.json` are those of the reference, entry by entry, with the same sine and cosine in both. The one
  difference in the list is what the reference does not know: `role` of each part, `part_counts`, and `overlaps` when parts press or sit in a seat.
  Only the compressed bytes of an archive differ, as another library packs them. With its own sine and cosine, the reference has
  points in turned parts that lie up to 0.00001 mm elsewhere
- `Design::look` draws a design that no check has judged, for `feruscad look`. It takes the finished places of the pieces, so a picture never
  waits for a verdict and never gives one
- How far parts move apart is computed in `view/src/explode.rs` alone. The viewer gets the ways as data, so a picture and `viewer.html` show the same
  parts in the same places. A cut takes away the half before the viewer in both, and names of views are the same in both
- `viewer.html` reads and updates the hash of its address. The parser and writer live in `view/src/viewer/state.js`, which Node tests.
  Unknown keys and values are left out so that an older viewer can open a newer link
- An export draws the design too and writes a self-contained offline `viewer.html`. Both come from the same solids as the files, and what pictures show as wrong is a note and
  no answer: the checks decide. Neither pictures nor `viewer.html` stand in the way of the other files: they are `File::spare`, so one that cannot be
  built, has no room on the disk or was changed by somebody stays out alone, and the report does not count them
- The presets of `feruscad init` are in `cli/src/presets.rs`, and hold only what the maker of a printer says: its bed, and the first layer of
  the usual nozzle. Whatever stands in a profile counts as measured, so fits, holes and the spread of the first layer stay out of them, and
  the report goes on to name these as defaults
- `feruscad demo` is an export of `models/tube-clamp.fcad` like any other, with no way around a check. Only it starts another program, the
  browser, and only for somebody at a terminal
- `viewer.html` plays motions and assembly orders from data: axes, ways, places and steps, which `motion/playback.rs` reads from the requirements.
  No script of a design ever gets into the page, and `Viewer::render` refuses a track that would leave a part without a place. What the page
  computes without a screen is in `view/src/viewer/state.js`, which Node tests
- A preview has only `viewer.html` and a report with `is_preview`. That report replaces the one of an earlier export, so `Design::files_in` calls
  all older files stale rather than guess, but for those that somebody changed, which the hidden list tells apart. One that is gone does
  not count
- A folder of files holds the digest, and the hash of each file. `Design::files_in` compares them later. With
  the hidden list of the folder it tells files of another design or state, or that are gone, from files that somebody changed,
  and names them all. It refuses only a folder that nobody can judge
- The digest covers each field by its value and never by the text of the code, so new names in the code change none. A new field
  does not compile until it is part of the digest. An option that came later is written only when
  somebody sets it, so that older designs keep theirs. A digest that has to change gets another mark at its start
- An export compares its report with the one that it replaces, read under the lock of the folder, and `Export::delta` tells what grew. It
  is in no file, as the same design gives the same bytes whatever was there before. A report that cannot be read costs the comparison and
  nothing else. It shows growth and never limits it
- `SolidEstimate` is the mass of full parts and is always called rough. No verdict rests on it, so a density that is only read from the
  name of a filament is good enough there. `Requirement::mass_at_most` takes one from the model
- A verdict is `Holds(Basis)`, `Fails(Basis)`, `NotClear` (the check could not decide), `NotSupported` (outside the model),
  or `Skipped` (the design explicitly waived the check). The four bases are `Proof`, `Exhaustive`, `Bounded` and `Sampled`.
  `Evidence` exposes the same kinds and `None` for undecided or waived checks. There is no basis for constructing a hold without
  evidence. `is_proven()` requires `Holds(Proof)`. `holds_with(Evidence::Bounded)` accepts bounded, exhaustive and proven holds.
  The basis is for the statement the check makes under its assumptions. A proof for a beam model says nothing about the strength
  of a particular print. Export accepts holds at any evidence level and explicit waivers. Open answers require a named exception,
  which the report shows. An exception that is about nothing refuses the design, as it may be a slip of the pen. The builds
  at the edges of a size ask for the mild form, `Exceptions::IfThere`, as a part may be gone there
- What a tolerance stack knows has a type: `StackEvidence` is `Proven`, `Sampled` or `NotProven`, only the crate makes one, and
  `Holds` comes from a proven range alone. A distance between two solids changes by no more than their points move, so the
  proof takes the largest moves from the gap as modeled, with the error of the facets. Combinations that are tried can only
  break a limit, never keep one, and a fixed seed picks them. What a proof takes for granted, such as that a mesh is its
  triangles, is in the assumptions of its answer
- The error of a facet is a bound and no guess. A surface with a formula gives one for each facet, however little is left of the
  face. For a free wall the kernel records what the step promised that made it, as `Solid::chord_bound`. Moves and Booleans hand
  that on, a scale enlarges it, and another surface behind a face takes it away. A face without one proves nothing. Where two
  faces cross, the edge of the shape can be farther off than either of them, so its bound counts the angle between the two
- A tolerance of the first layer is about a solid of its own: a stack cuts the part at the top of that layer, and only what lies
  below moves. A value of the printer says whether somebody measured it
- No two answers of a report have the same ID, so an exception is for one answer. The ID tells the whole question: the subject, the
  parts, and behind a `/` which named body, body point or way of pulling it is about, as in `closed:sign/letters`,
  `clearance:base+lid/0,0,2` or `clearance:hinge+hinge/-5,0,2+5,0,2`. It never depends on what else the design asks, and has no numbers from a list. What a check finds in
  several places without a name, such as loose bodies that are too close, is one answer: `Answers::gather`, the only way into a
  report, takes the worst verdict with its number and place. A combined hold carries the weakest basis among its holds, and the
  text tells every other open answer or warning.
  A requirement supplies its answer keys when it binds to a design. A motion uses the participating parts in design order.
  A rigid group must move as one, so an insertion cannot move a single member of a group with other members.
  A design that asks the same question twice is refused, as is a part with a name that a piece or a loose pin of a split part could
  have
- An answer can carry a warning from any of its findings, even when another finding remains open. Check a thin wall or
  a tall part on a small foot. The verdict determines whether the design needs an exception
- A relief narrows the first layer before anything is judged, so checks, pictures, files and requirements are about the part that
  prints. Its step is no overhang, as the layer spreads over it again, and an explicit `least_width` checks the walls before the
  relief while the default slicer-line check warns on what actually prints. It takes the outline through the middle of the layer,
  as a slicer does, so a bevel or a round foot loses no more than an upright wall. The reference takes only what lies flat on the bed, and
  measures all thin walls before the relief
- `verify` looks at every part the way the files hold it, with points in single precision. Only thin walls and overhangs are
  looked for in the solid as it was made, since rounding tilts flat faces
- Two proofs that share no code tell whether the triangles of a part are closed and free of crossings, and whether bodies share
  material, in one file and between the files of the bodies of one part: that of the kernel and that of `check`. Both have to
  pass, and neither excuses the other. The report of `check` is taken apart field by field, so a new field does not compile until
  `verify` uses it or leaves it out by name. Gaps, fits, slides, sizes, volume and mass are the engine's own answers, and
  `check` stays a second opinion on them
- This has a cost. For closed triangles, crossings and bodies that overlap in one part, a later run of `feruscad-check` over the
  files repeats code that `verify` has run already. It finds faults of writing and of the files, but not a fault of `check`
  itself. The independent views there are the proof of the kernel and the comparison with the kept results of the reference
- `Verified::certificates` is asked for and never part of `verify`. Its search is free to take any shortcut, as `check` proves each
  witness again from the text of the certificate and the bytes of the files, and only what passes there is a `Certificate`. What has
  no witness is `Unsupported` with its reason and never a pass. [docs/certificates.md](docs/certificates.md) has the proof
- Bodies may share a film that rounding in the files makes. Whether what they share is thicker somewhere has three answers:
  a ball that fits, none that fits, or not known. What is not known is refused like an overlap
- The checks are those of the reference with the same limits, in `checks`. They judge the whole design in one go, so one
  run shows all faults. A plate layout that only an export makes is checked before the first file is written
- The sampled `body-width` check starts at the first layer, at cuts along broad sloping faces and at narrow places
  between those cuts. `Solid::thin_starts` finds candidate face pairs, inward corners and slim sections in a fixed order.
  A candidate can lie in air. The SDK checks the material and follows an inscribed disc up and down while contacts
  with the boundary hold it. The disc diameters and the way the track ends distinguish a wall on a thin foot from
  a tip in air. A known thin wall gives a warning or fails an explicit limit. Without such a wall, an incomplete
  candidate search, omitted levels, a tracking limit or an unresolved transition gives `NotClear`.
  [Width limits](docs/limits.md#wall-width) describe the exceptions
- Every answer gives its assumptions. No years of service from a static strength

## Continuous motion certificates

The opt-in motion certificate is a claim about the convex hulls of placed facet vertices over a
closed drive range. The kernel's checker recomputes each plane's midpoint separation and
conservative projected loss. Translation uses relative velocity, and rotation uses a checked
radius and arc length. Every pair must cover the full range. Finding planes and diagnosing
failed searches can use the usual kernel geometry queries, while the checker uses only the
claim, the bound witnesses and outward-rounded arithmetic. See the
[motion certificate coverage](docs/motion-certificates.md).

## The language

Files end in `.fcad` (existing `.bcad` files remain supported). A model declares inputs with ranges and rules between them, builds with functions, and returns a `Design`.

- **Language design principle:** prefer syntax and behavior that agents already know from mainstream languages. Every
  departure from familiar syntax should eliminate a class of errors, improve verification, or make CAD operations
  substantially easier to express. Use this rule when reviewing new language features
- Unit literals (`2.5mm`, `30deg`, `2kg`), arithmetic with dimensions, named arguments, immutable bindings, local
  inference with types at function borders, records, closed variants with payloads, `match` that has to be complete,
  `Result` with `?`, bounded `for`, no recursion without a bound
- A type with a condition gives a scalar a nominal type. Checked code keeps the scalar in its existing kind. Construction and input
  conversion set the scalar as `value` in a frame of its own and evaluate the typed condition within the budget. Using it as a base
  value needs no conversion at runtime. Operations that compute a new scalar give a base type
- Solids, drawings and designs are opaque values. The states above are types of the language too
- Fonts and other files are declared inputs. Nothing else reaches outside
- Limits on steps, depth, memory, list lengths, triangles and time, each with a clear error
- An error has a code, a span, what was found, what was expected, and a hint. `--json` prints the same

The language classifies each build as a design, broken input rules, a definite refusal or an incomplete run.
The CLI and model tests use this result before verification. A model test that expects `holds` needs a holding
verdict for every answer. A check that the design waived still permits export.

### Checking input ranges

The language checker supplies evaluated input domains and the resolved scalar guards to the range search. It compiles the concrete
program once and runs it at each assignment. The SDK defines the range report and still verifies every geometry sample through
the same checks as a single build. The CLI owns budgets from the command line and presents the results.

Discrete products are visited one case at a time, with a compact remainder on each axis. Continuous boxes split at a representable
midpoint. Each shared boundary belongs to one box. The scalar pass bounds the closed hull of each box and rounds arithmetic outward,
so it also encloses the evaluator's rounded results. A denominator whose hull contains zero, an unbounded operation or an unsupported
expression gives no bound. A guard proven false describes the condition if reached, and a failed region needs a concrete witness.
A continuous box can have proven scalar guards and sampled geometry. The whole report is proven only when every region has passed
exhaustive checking.

### Model tests

A test is a checked declaration beside the inputs and functions, outside the evaluator's build steps. The checker validates
overrides with the same types and ranges as caller sizes. The test runner compiles the file once, then starts a new machine
and a fresh budget for every selected case. The budget wraps input reading, building, verification and measurement.

The verifier runs with all checks enabled and supplies stable answer IDs for expected refusals. An unknown verdict or
exhausted budget gives `NotClear`. An expected refusal requires a definite failure. Passing builds can also be checked
against volume and bounds intervals and the modeled relation between two assembled parts. These measurements use the
modeled bodies before plate layout, cuts into printable pieces and first-layer relief.

## Automated design optimization

The language checks the model once and maps its declared inputs to the SDK's typed domains. The
SDK searches the default candidate, single-axis samples and a structured product grid. A bounded
pattern search reduces the step size around up to three scored feasible seeds. Candidate order and
tie resolution are deterministic. The evaluation and time limits apply across builds and checks.

Each candidate is built from its exact inputs. Print orientation is applied before making the
pieces and laying out the plates, with assembly transforms and explicit requirements retained.
`Design::verify` runs without exceptions before a candidate can become a finalist. A build or
check that ends before reaching a verdict stays unverified. Results keep the complete report and
any additional verdicts. A named strength requirement cannot hold without validated strength
evidence, regardless of the geometry or slicer result.

The built-in objectives use printed facet volume or height. The `Estimator` hook can supply a
print-time estimate, and the `SlicerCheck` hook can add a verdict and supply sliced mass and time
for the exact `Verified` build. Hook implementations receive the time remaining and must honor
it. The ranking uses a consistent measurement basis for each search. A timeout or a missing
sliced metric does not substitute a proxy when using the slicer for that objective. The result
keeps the metric basis and ends with a typed reason instead of certifying a global minimum.

## Comparing with the reference

A ported operation is done when its cases agree with the reference, its negative cases are refused for the same reason,
and an independent judge accepts the results. The same triangles are the aim where the method is the same. Where the method
is better on purpose, the volume, the bounds, the faces and the judge decide, and the difference is written down.

## Release

FerusCAD releases start at `0.1.0` and continue in the `0.x` series (`0.2.0`, `0.3.0`, and so on).

A tag such as `v0.1.0` makes a draft of a release on GitHub, and a person publishes it. Only then do crates.io and npm get it. `.github/workflows/release.yml` does the work with the
scripts in `release/`, which also run by hand from the root of the repository:

| Step | Does |
| --- | --- |
| `release/pack.sh TARGET SYSTEM` | builds the programs, and packs them with their papers into `target/pack` |
| `release/try.sh ARCHIVE FOLDER` | installs the archive as a user does, runs each program on the models, and leaves their files in a folder |
| `release/same.sh FOLDER` | compares these files with those of Linux x64, byte by byte, and names each one that differs |
| `release/sums.sh FOLDER` | writes `SHA256SUMS`, if there is one archive for each system |
| `release/draft.sh TAG FOLDER` | makes the draft, with the two installers in it. Only the workflow calls it, and only for a tag |
| `release/crates.sh [TAG]` | publishes the crates that crates.io does not have yet, each after those that it needs. With `DRY_RUN=1` it builds each one from its package and publishes none |

[npm/README.md](npm/README.md) says the same about the packages for npm.

To make one:

1. Run `node npm/scripts/npm.mjs version 0.2.0` at the root of the repository, which changes the version of all crates and packages, and write `release/notes.md` anew. Its first line is `# ` and that version, and a test refuses the text of
   another one
2. Get that commit onto master, and wait until its checks have passed. The workflow of the release does not repeat them
3. Start the workflow Release by hand on master. It publishes nothing, and keeps the archives with the run as `release` for 30 days. Try one
4. Tag the commit with `v` and the version, and push the tag. Another version in the tag stops the run before it builds
5. Look at the draft with its eight files, and publish it. The installers find it from then on. A version such as `0.2.0-rc.1` becomes a
   pre-release, which they only take by its name
6. Look at the jobs `publish-npm` and `publish-crates`, which begin then. If one stops halfway, run it again, or start the workflow by hand with the
   tag. What is out already stays as it is

Both registries only trust a workflow for a name that they know, so the first version of each crate and package goes there by hand, and the two jobs
fail until it is there:

1. Check out the tag of the release that is out. `cargo login`, and `release/crates.sh v0.1.0`. crates.io takes five new names at once and then one in
   ten minutes, so it stops in between. Run it again until nothing is left
2. Tell crates.io about the workflow for each crate: the repository, `release.yml` and the environment `crates-io`
3. Do the same for npm, as [npm/README.md](npm/README.md#the-first-version) says
4. Make the environments `npm` and `crates-io` on GitHub, only for tags `v*`, and for master if somebody is to publish again by hand. A person who has
   to agree there is one more look before something goes out that nobody can take back

What a release promises, and what sees to it:

- **It runs on older systems.** The programs for Linux have the C library inside, those for Windows the library of the compiler, and those for macOS are
  built for version 11. `try.sh` looks into each program for that
- **The same bytes everywhere.** `try.sh` exports four models on each system. No archive is kept before all systems have made the same files
- **One export at a time.** Two into one folder must not mix. Windows locks no folders, so there an empty file in the temporary folder stands for each,
  and the run tests that on Windows itself
- **Packages that build by themselves.** A crate only has files of its own folder. What `cli` takes from `docs` and `models` is there through links,
  which `cargo package` turns into files. Each published crate keeps a copy of the repository `LICENSE`. The checks of every push verify that copy
  is packaged and build each crate from its package
- **One version.** `npm.mjs check-versions` looks at all crates, what they ask of each other, the lock files and the packages for npm
- **Licences.** The crate `release` reads what Cargo knows about each dependency, also those that only build or test. A licence that is not in its list,
  or that it cannot read, fails its test, and so the checks of every push. The list is in `crates/release/src/licence.rs`
- **Papers.** Each archive has `LICENSE`, `NOTICES.md`, `LICENSES.txt` with the text for each package that goes into a program, and
  `RUST-LIBRARY.html`, which the Rust project makes for its standard library. A package without the text of its licence stops the release until somebody
  puts it into `release/texts`, where that of the C library for Linux is
- **Data of others.** `NOTICES.md` beside this file is for what is no package. If a package that goes into a program has a licence for work of others in
  its folder, `NOTICES.md` has to have the whole licence text. Keep the same file in `crates/cli/NOTICES.md` for the published CLI crate. When there is
  no such work and `NOTICES.md` is absent, the run and the archive say so

No job has a right that it does not need: all read the repository, only the one that makes the draft may write, and only the two that publish can say to
npm and crates.io who they are. There are no secrets, no cache that another run could fill, and no actions but those of GitHub, each by its full hash. Nothing is signed, since that needs keys.

The names of the product and its programs are in `release/names.sh` for all scripts but `release/install.sh` and `release/install.ps1`, which people run
without the rest and which have their own at the top, and those of `npm/`.
