# Tolerances

No size comes out as it is modeled. A tolerance stack adds up how far each size may be off, and says whether a gap, an axis or a step still
stays within its limits. It tells what is **proven for every combination** from what was only **tried**.

```fcad
//! A lid above a tray, with what may be off

fn build() -> Result<Design> {
    let tray = part("tray", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?)?
    let lid = part("lid", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 15.3mm))?)?
    let gap = clearance_stack("lid-gap", tray, lid, .AtLeast(0.1mm), tolerances: [
        part_tolerance("lid-size", lid, 0.05mm),
        part_tolerance("tray-layers", tray, printer_tolerance(.Layers)),
    ])?
    design(parts: [tray, lid], requirements: [tolerance_stack(gap)])
}
```

`feruscad check` then has one line for the stack:

```text
holds tolerance-stack:tray+lid/lid-gap: 0.15mm (should be at least 0.1mm) [PROVEN] the gap between tray and lid stays from 0.15 to 0.45 mm in every combination of the tolerances. ...
```

## What the mark says

| Mark | What it rests on | Verdict |
| --- | --- | --- |
| `[PROVEN]` | A range that no combination of the tolerances leaves | `holds` if the whole range is within the limits, or `fails` with a combination that breaks one |
| `[SAMPLED]` | Only the combinations that were tried. Others may be worse | `not_clear`, or `fails` if one of them breaks a limit. **Never `holds`** |
| `[NOT PROVEN]` | Nothing, or too little: the parts meet as modeled, a face is missing, or the budget was used up, or nobody knows how far the facets of a curve are off | `not_clear`, `fails` if parts that meet break a limit, or `not_supported` if a part lacks the face that the stack is about. **Never `holds`** |

A stack that fails names the combination, as in `it is 0 mm with lid-size = +0.2 mm, tray-layers = +0.1 mm`. After `[SAMPLED]` the text has both
the range that was tried and the wider one that is proven. More room or a tighter tolerance closes the distance between the two.
A proven gap that starts below zero, as in `-0.126 mm`, means that the parts may touch, and by how much the room falls short.

The estimate in the text (RSS, 3 sigma) takes each tolerance as independent, centered in its range and six standard deviations wide. It
shows what is usual, and no verdict comes from it.

## Lengths that add up

A chain is for sizes that no part of the model has, or that only a drawing names. Each contributor is a length that counts once, or as
often as `times` says. The chain adds them up along one direction, x unless `along` says otherwise.

```fcad
//! A block in a room, with washers on both sides

fn build() -> Result<Design> {
    let block = part("block", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?)?
    let play = tolerance_chain("end-play", [
        tolerance_contributor("room", 22.6mm, .Unilateral(plus: 0.2mm, minus: 0mm))?,
        tolerance_contributor("block", 20mm, 0.1mm, of: block, times: -1)?,
        tolerance_contributor("washer", 1mm, .Unilateral(plus: 0mm, minus: 0.05mm), times: -2)?,
    ])?
    design(parts: [block], requirements: [tolerance_stack(play, .Between(least: 0.3mm, most: 1mm))?])
}
```

- The worst range is exact: from the end of each tolerance, rounded outward. `[SAMPLED]` never comes up for a chain
- **Give a size that takes away as it is, with `times: -1`.** That turns its tolerance around too: a washer that is up to 0.05 mm
  thinner leaves up to 0.05 mm more room. A minus on the length alone, as in `-1mm`, runs it backward and leaves the tolerance as it
  is written, so `plus` still makes the sum larger. With the same number both ways, as in `0.1mm`, both come to the same
- `times: -2` takes one length away twice, so both washers are off the same way. For washers that differ, write two contributors
- A contributor `along` another direction counts with its part along the chain, and one at a right angle not at all
- `.Hole` and `.Shaft` are tolerances of a diameter. In a chain they count in full, and on a solid each wall moves by half

## Lengths between two parts

| Call | What it measures |
| --- | --- |
| `clearance_stack` | The gap where the two are closest. The limits `.Fit(.Sliding)` ask that it stays in that class, closer to its gap than to that of the next class. A gap is never below zero, so `.Fit(.Press)` and a most length below zero are refused |
| `coaxial_stack` | How far the axis of a round face of the second part gets from the axis of the first |
| `step_stack` | How much farther the second part reaches along a direction, as between two tops |

Each takes `tolerances` of its two parts:

| Tolerance | What may happen |
| --- | --- |
| `0.1mm` or `.Bilateral(0.1mm)` | Every point of the surface lies up to 0.1 mm outside or inside of where it is modeled, as in a profile tolerance |
| `.Unilateral(plus:, minus:)` | The same with two numbers |
| `.Hole(plus:, minus:)`, `.Shaft(plus:, minus:)` | A diameter is off |
| `.Shifted(along:, plus:, minus:)` | The part sits farther along a direction |
| `.Position(radius, around:)` | The part sits anywhere in a circle. A true position of 0.2 mm on a drawing has the radius 0.1 mm |
| `.Angular(angle, around:)` | The part leans, by at most 45 degrees |

The proof takes the gap as modeled and takes away the most that both parts can move toward each other, along with what
facets hide of a curve. For flat walls that is exact. Two shifts of a round peg each count in full, though no single combination
uses both that way, so a round fit can be `[SAMPLED]` with a little room left. One `.Position` in place of two shifts often proves it.

What a proof takes for granted is in the `assumptions` of its answer:

- **A size moves each point of a surface, so a sharp corner grows round.** Two cubes whose corners face each other 1.73 mm apart keep at
  least 1.23 mm if one of them is up to 0.5 mm larger. Where whole flat faces move out by 0.5 mm, as in a model with larger sizes, the
  corner itself moves by 0.87 mm and leaves 0.87 mm. If two such corners are what comes closest, give the size 1.73 times as much
- **The triangles of a mesh are its exact shape** where nobody recorded a surface for them, up to the digits of its points. That goes for
  STL and 3MF files, and also for threads
- Curved faces that run into another one smoothly, as a round does, meet it where their facets do

How far facets are off comes from the surface that they follow. A free wall has what the step promised that made it, and
keeps it when it moves or scales. Where nobody knows it, as after a stretch or along most sweeps, the answer is `[NOT PROVEN]`.

## Tolerances from the printer profile

`printer_tolerance` reads the [profile of the printer](printers.md). It has no numbers of its own:

| Effect | From the profile | What it does |
| --- | --- | --- |
| `.Outline` | half of `fits_mm.snug` | A wall lies that far beside its place, across the bed |
| `.Layers` | half of `first_layer.height_mm` | A height is off by that much, along the way it prints |
| `.Hole` | `hole_allowance_mm` | A hole comes out narrower by up to that much |
| `.FirstLayer` | `first_layer.relief_mm` | The first layer is up to that much wider on each side, and all above it stays |

- **The report says whether somebody measured each number.** Without a profile they are defaults, and the text has `a default that nobody
  measured`. `report.json` has `"origin": "default"` or `"origin": "measured"` with the name of the `setting`
- The profile has gaps and allowances, and no spread of many prints. So half of a snug gap is a rule of thumb for `.Outline`. If you
  measured the spread, write it down: `manufacturing_tolerance(.Outline, plus: 0.06mm, minus: 0.04mm)`
- On a solid the bed and the layers are those of the way that the part prints, not of the finished object
- A reference part or a part split into pieces has no single print direction. A printer tolerance you assign to it applies in every direction
- A stack measures each part as it is modeled, without its `relief`, while a plain fit measures the narrowed part. So for a part that has
  one, `.FirstLayer` counts more than what is left of the spread: give the rest with `manufacturing_tolerance`

## Choosing by a stack

`check_tolerance_stack` takes the same as `tolerance_stack` and gives the numbers to the model. It asks nothing of the design, so hand the
stack to `requirements` too. `holds` is only true with a proof, and `told` has the text of a report.

```fcad
//! A lid that sits close to its tray if that is safe, and farther away if not

fn lid(gap: Length) -> Result<Part> {
    part("lid", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 15mm + gap))?)
}

fn between(tray: Part, lid: Part) -> Result<GeometricStack> {
    let off = part_tolerance("lid-size", lid, 0.1mm)
    clearance_stack("lid-gap", tray, lid, .AtLeast(0.1mm), tolerances: [off])
}

fn build() -> Result<Design> {
    let tray = part("tray", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?)?
    let close = check_tolerance_stack(between(tray, lid(0.15mm)?)?)?
    match close.evidence {
        .Proven(worst_min, ..) => dbg(worst_min)
        .Sampled(observed_min, ..) => dbg(observed_min)
        .NotProven(reason) => dbg(reason)
    }
    let gap = if close.holds { 0.15mm } else { 0.25mm }
    let lid = lid(gap)?
    design(parts: [tray, lid], requirements: [tolerance_stack(between(tray, lid)?)])
}
```

## In Rust

```rust
use feruscad::{
    Contributor, Design, Exceptions, Fit, GeometricStack, ManufacturingTolerance, Part, PartTolerance, Point3, PrintEffect, Printer,
    Requirement, Solid, StackEvidence, StackLimits, ToleranceChain, mm,
};

fn main() -> feruscad::Result<()> {
    let printer = Printer::unmeasured();
    let cube = |name: &str, x: f64| {
        let middle = Point3::new(mm(x), mm(0.0), mm(5.0));
        Part::new(name, &Solid::block(mm(10.0), mm(10.0), mm(10.0), middle)?)
    };
    let (tray, lid) = (cube("tray", 0.0)?, cube("lid", 10.5)?);
    let wall = ManufacturingTolerance::of(PrintEffect::Outline, &printer);
    let gap = GeometricStack::clearance("lid-gap", &tray, &lid, StackLimits::at_least(mm(0.1))?)?
        .tolerance("lid-size", &lid, PartTolerance::bilateral(mm(0.1))?)?
        .tolerance("tray-wall", &tray, wall)?;
    let design = Design::new(&printer, vec![tray, lid], vec![], vec![Requirement::tolerance_stack(gap)])?;
    assert!(design.verify(&Exceptions::none()).is_ok());

    // a chain can also be looked at by itself
    let chain = ToleranceChain::new("play", vec![
        Contributor::new("room", mm(20.4), PartTolerance::bilateral(mm(0.1))?)?,
        Contributor::new("block", mm(20.0), PartTolerance::bilateral(mm(0.1))?)?.times(-1.0)?,
    ])?;
    let report = chain.judged(StackLimits::at_least(mm(0.1))?, &printer);
    assert!(report.verdict().is_proven());
    assert!(matches!(report.evidence(), StackEvidence::Proven { .. }));
    let _class = StackLimits::from(Fit::Sliding);
    Ok(())
}
```

## In `report.json`

An answer about a stack has the field `tolerance_stack`, and `feruscad check --json` has the same one. What is not known is `null`.
The answer itself has `evidence` set to `proof` when a bound settles the check, `sampled` for a failure found at a single combination,
and `none` for an inconclusive or unsupported check.

| Field | What it has |
| --- | --- |
| `name` | The name of the stack |
| `evidence` | `proven`, `sampled` or `not-proven` |
| `method` | How the range was proven: `interval-sum`, `triangle-inequality` or `separating-plane` |
| `reason` | Why nothing is proven |
| `nominal_mm`, `worst_min_mm`, `worst_max_mm` | The length as modeled, and the proven range |
| `estimate` | `mean_mm`, `rss_sigma_mm` and `rss_3sigma_mm` |
| `samples` | `observed_min_mm`, `observed_max_mm`, `corners_checked` and `random_samples`, where the proven range settles nothing. `unclear_samples` is how many more came to no length |
| `contributors` | Each tolerance with its `name`, `part`, `tolerance` as a person reads it, `origin`, the `setting` of the printer that it comes from or `null`, `least_mm`, `most_mm`, `share` and `variance_share`, the largest first |
| `witness` | The combination that breaks a limit: `length_mm`, `is_at_most` if that is only the most that it can be, and the `values` of all tolerances |

## Good to know

- The combinations are always the same ones for the same model, as `seed` picks them and nothing random does. `samples` is 64 unless you
  say otherwise, and at most 10,000. All corners are tried if there are up to 128 of them, and otherwise those that close
  and open the gap most, with a choice of the others
- Parts that meet as modeled have no gap to start from. Use `press` for those
- A length counts as within a limit up to 0.000001 mm past it, as sizes such as 0.1 mm have no exact number in a computer
- A size tolerance does not move an axis, so a `coaxial_stack` counts only shifts, positions and angles
- A stack is about two parts. For more, add up a chain
- Tolerances of a load, of heat or of play in a bearing are not in here
