# Roadmap of the language

What the [language](language.md) may get after the first release. Nothing here works yet, and the order can change.

## Next

- **Manufacturing tolerance stack analysis.** Check clearance, alignment and fit across combinations of part and manufacturing tolerances,
  clearly distinguishing sampled combinations from proven bounds
- **Mechanical play and displacement verification.** Check motion and clearance with bearing play, shaft clearance and load-induced
  displacement, including off-center positions
- **Standard hardware and fastener checks.** Verified standard hardware variants (fasteners, motors, bearings, springs) with head geometry,
  countersink depth, thread engagement, minimum surrounding material and tool-access clearance for screws and hex keys, alongside thread
  flank-clearance helpers, bore and feature size summaries (`check --features`) and optional throated worm wheels
- **Rigid assembly groups.** Subassemblies that bind attached pins, screws, brackets and moving components together so transforms, motion
  checks, insertion checks and tests move the whole group as one unit
- **Print plate layout and margins.** Configurable minimum bed-edge margins and explicit options to preserve or regenerate plate layout while
  retaining part identity and slicer settings, alongside extended `printer.json` profiles for nozzle diameter (minimum wall), max overhang
  angle, max bridge length and material clearance bias (PLA, PETG, ABS, ASA)
- **Non-printed reference parts.** First-class purchased or existing hardware (motors, bearings, springs, fasteners, rails) declared separately
  from printed parts. Reference parts participate in assembled clearance checks, fits, motion checks, assembly exports and `viewer.html`, while
  staying excluded from printability checks, plate layout, printable files and the printed overview limit
- **Motion and assembly playback in `.fcad` and `viewer.html`.** Expose the engine's `Motion` and `PartPlay` checks directly in `.fcad`,
  covering continuous travel ranges and ordered piece-by-piece `assembly_order` insertion checks, and emit declarative play/scrub and
  step-explode tracks in `viewer.html`
- **Headless slicer integration.** Starting with OrcaSlicer and the user's printer, filament and process profiles, returning structured estimates
  of filament mass, cost, print time and support use, along with slicer warnings and the profile details used
- **Rules between inputs.** Today each input has a range of its own, and `ensure` refuses sizes that do not go together once the model runs. A rule
  such as `require diameter > 2 * wall` beside the inputs would be known before anything is built, so that a caller sees which sizes are allowed
- **Types with a condition.** A `Length` that is always above zero, or a wall that is never thinner than 0.8 mm, checked once where the value
  is made. Functions could then ask for it by its type
- **Tests inside of a model.** Sizes to try and what has to come out, beside the model and run by one command. A test asks for volumes, places,
  gaps and refusals, never for numbers of faces
- **Kinds of evidence.** Each answer of a report would say by its type what it rests on: a proof, a check of every case, a bound on a
  number, samples, or nothing. An answer from samples can never pass for a proof, and an unknown never for a yes
- **Geometry certificates for stationary checks.** An opt-in mode that produces an independently checkable certificate for supported clearance
  and contact claims, returning an explicit unsupported result outside that set so standard checks stay fast
- **Frames.** A point belongs to the frame of its part or its assembly, and points of two frames do not mix without a move between them. That is
  the mistake that units cannot find

## Later

- **Motion verification over whole ranges.** [Continuous clearance certificates](motion-certificates.md) cover fixed-direction
  slides and fixed-axis turns of faceted hulls. Extending coverage to interleaved hulls, compound tracks and contact claims remains open.
- **All sizes at once.** `check --ends` tries both ends of each range. A check over whole ranges would go through all cases of whole numbers,
  and use bounds and proofs for lengths. It has to say which part of the range is proven, which is only sampled, and which is open
- **Automated design optimization.** Exploring bounded model parameters and print orientation to minimize weight, print time or cost while
  every explicit geometry, fit and printability requirement holds. Finalists are built and checked with slicer results, uncertain or
  unsupported strength constraints stay visible and never count as passes, and the search says when its limit ended it
- **Language ergonomics.** Convenience helpers such as `Drawing.with_holes`, nominal press-fit exemptions for touching reference hardware and
  rough filament mass estimates alongside solid volume
- **Names of faces where a wall vanishes.** When a wall thinner than 0.00002 mm goes away between two flush faces, a triangle can cover both
  and have the name of only one, up to some millimeters away from it. The shape is right. The old border would have to be drawn into
  the face when it is filled again

## To decide first

How to show in a function what it may touch. Four kinds seem enough: pure functions that only compute, reads of files and of the printer
that are recorded with the design, checks, and the export. Models are pure apart from their named files and the printer today, so this
is worth its price only if models are to call checks or tools by themselves.

## What we will not add

- **Hard caps on part count, mass or complexity scores.** Real assemblies vary widely; FerusCAD surfaces part counts, sizes, volumes and diffs
  since the last export so the designer can judge against the budget without forcing unrelated parts into unprintable blobs
- **Mandatory planning wizards or approval gates.** Simple parts stay one-shot; extra layout steps apply only to moving or open-ended
  mechanisms through guidance, never by blocking the CLI
- **Built-in AI reviewers or arbitrary JavaScript plugins in `viewer.html`.** The viewer stays declarative and driven by model data (axes,
  ghost/x-ray, sections and motion tracks), not embedded user scripts
- **Weaker overlap, clearance or export-order checks.** Real clash refusals catch real physical interference; false noise from non-printed
  hardware is solved by first-class reference parts, not by loosening geometric checks
- **Uncalibrated strength promises.** Strength checks stay honest about what the evidence covers and report `NotClear` rather than handing out
  synthetic passes
