# Strength

A requirement can ask whether a part holds a load, in one filament, printed one way, for a given time.

The Rust SDK reports strength verdicts as `sampled`. The stress range is an estimate. It does not certify a printed part. The language and the optimizer do not yet accept these SDK load cases.

```rust
use std::sync::Arc;

use feruscad::strength::{
    Date, Known, Lasts, LineWay, Lines, Measurement, PrintSettings, Product, Profile, ProfileKind,
    Property, Pulled, Reading, Service, Source, Specimen, Temperature, Treated, Values, WhoseData,
};
use feruscad::{
    Basis, Color, Design, Direction, Exceptions, Filament, Force, Holding, Inside, Part, Point3, Positive,
    Pressure, Printer, Requirement, Solid, Subject, Touch, Verdict, mm,
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// what you measured yourself: three bars for each direction, and three for the stiffness
let bars = |property| Measurement {
    property,
    source: Source {
        document: "my own bars".into(),
        place: "notebook, page 12".into(),
        revision: Known::NotSaid,
        read: Reading::On(Date::new(2026, 12, 24).expect("a day")),
    },
    of: WhoseData::TheLine { grade: Known::NotSaid, revision: Known::NotSaid },
    specimen: Known::Is(Specimen::Printed(PrintSettings {
        filled_percent: Known::Is(100),
        ..PrintSettings::NOT_SAID
    })),
    method: Known::NotSaid,
    conditioning: Known::NotSaid,
    treated: Known::Is(Treated::No),
    water: Known::NotSaid,
    temperature: Known::Is(Temperature::ROOM),
    bars: Known::Is(3),
};
let each = |mpa: [f64; 3]| -> Result<_, feruscad::Fault> {
    let bars = mpa.map(|x| Positive::new(Pressure::mpa(x)));
    Ok(Values::Each(bars.into_iter().collect::<Result<_, _>>()?))
};
let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
let product = Product {
    maker: "Somebody".into(),
    line: "PLA Example".into(),
    grade: Known::NotSaid,
    variant: Known::NotSaid,
    sku: Known::NotSaid,
    revision: Known::NotSaid,
};
let profile = Arc::new(Profile::new(
    "my-pla",
    ProfileKind::Users(product),
    vec![
        bars(Property::Strength(crossed.clone(), each([44.0, 45.0, 46.0])?)),
        bars(Property::Strength(Pulled::AcrossLayers, each([28.0, 30.0, 32.0])?)),
        bars(Property::Stiffness(crossed, each([2400.0, 2500.0, 2600.0])?)),
    ],
)?);

// an arm on a wall, with 1 kg at its end
let filament = Filament::new(1, "White PLA", Color::rgb(255, 255, 255))?.with_profile(&profile);
let long = Solid::block(mm(40.0), mm(12.0), mm(8.0), Point3::ORIGIN)?;
let arm = Part::new("arm", &long)?.with_filament(&filament)?;
let inside = Inside {
    walls: 3,
    line_width: Positive::new(mm(0.45))?,
    lids: Positive::new(mm(1.0))?,
    filled: 1.0,
    lines: Lines::Crossed,
};
let end = Touch::around((mm(16.0), mm(0.0), mm(4.0)), mm(6.0))?;
let holding = Holding::load(
    Force::newtons(9.81),
    -Direction::Z,
    vec![end],
    Service::new(Lasts::Moment, Temperature::ROOM),
    inside,
)?
.held(Touch::face((mm(-20.0), mm(0.0), mm(0.0))));

let design = Design::new(
    &Printer::unmeasured(),
    vec![arm.clone()],
    vec![],
    vec![Requirement::holds(&arm, holding)?],
)?;
let verified = design.verify(&Exceptions::none())?;
let report = verified.report();
let answer = report.answers.iter().find(|a| a.subject == Subject::Strength);
let answer = answer.expect("the design asks for it");
assert_eq!(answer.verdict, Verdict::Holds(Basis::Sampled));
assert!(answer.strength.as_ref().unwrap().evidence.iter().any(|e| e.contains("notebook, page 12")));
# Ok(())
# }
```

## What to say

Only the safety has a default. It is 2, and every answer shows it.

- **Loads**: `Holding::load`, and `and_load` for more. Each force is spread evenly over the places that it touches. A clip that is bent by a known distance is `Holding::opened`
- **Supports**: `held` for what is screwed, glued or clamped. `against` for what lies on something stiff, which pushes and never pulls
- **Service**: how long the load stays, and how warm the part gets. Also whether it stays dry, was annealed, or prints in a way that you know
- **Inside**: walls, lids and filling, as the slicer is set. Walls and lids carry everything. What the filling may add only widens the range
- **Which way is up** comes from `Part::with_print`

## Answers

| Verdict | Meaning |
|---|---|
| `holds` | The whole range of the stress, times the safety, stays below the careful end of the limit |
| `fails` | Even the low end is above what bars took on average |
| `not_clear` | The range crosses a limit, or the evidence is too weak to decide |
| `not_supported` | The model does not cover the part, or a measurement is missing. The text names it |

`report.json` has the verdict, the range, the weakest place, the assumptions, the filament as its profile names it, each measurement with its source, each gap, and what to know about the filament before it prints. Such a warning changes no verdict: the maker may sell another recipe in its place, or editions of its data sheet contradict each other. The text has it too. The digest covers the load and the profile.

## What counts as evidence

- Printed bars of the same product, tested like the part is used. A test that was colder, of another variant or of molded bars never carries a `holds`, but still counts against the part
- The careful end is the lowest of the weakest bar, the average divided by 1.5, and the average less three times the `±`. A `±` that nobody explains counts as the error of an average too, which hides a wider spread. One bar or two show no spread
- A pull between layers needs bars that were pulled between layers. Bars that were pulled in their layers never carry it, and a low one counts against it
- A value that nobody found in its source only counts against the part
- A load that stays needs bars that held one for as long and as warm, and only that long. Strength for a moment says nothing about years. If you do not say how the part prints, it has to hold in every way that is known for the product. A way is known as soon as any source names it, whatever else is wrong with that source. If no bar printed in it held long enough, that is a gap
- `Filament` tells people what to load, and its profile tells what the numbers were measured on. The two may have different names, and the report shows both

## How it works

Tetrahedra lie behind the part in a turned lattice and are cut exactly at its surface, so no mesh has to follow it. The two sides of a slit move on their own. Held places are held at every spot.

The stress of a place has two ends, by two rules:

- **The low end** is the most that the balance of forces asks of any cut that parts the material in two: an even pull and an even bending, as in the formulas for bars and arms. These formulas are made for bars. In a section of an odd shape they would ask far too much of a thin tip, so only the least that the balance proves counts there. Cuts are tried all along the part and through its worst places. One through a held place does not count, as it may meet a peak alone. A push, shear between layers and the lines of a wall do not count either, as no bars were tested like that. Only this end can end in `fails`, so no peak at a hole, a corner or a held face does
- **The high end** is the pull and the bending along a line straight into the material, up to 4 mm long, multiplied by how sharply the surface turns inward around that place across every distance out to 11 mm. Smooth roundings and tight faceted arcs grow toward their surface up to the sharp-edge cap (matching or safely above closed-form tension fields: 1.00–1.18× across layers at millimeter radii, conservatively up to ~1.5× within layers, rising toward ~2× for 0.1 mm holes on a 4 mm line); sharp inner edges, kinks inside gentle curves, and coarsely faceted bends stop at the evening distance (0.25 mm within layers, 0.0025 mm across layers) while still counting their overall curve, and nothing counts for more than a sharp edge of the same total turn at that place. Surface walks are computed once per part after the thin-wall check and scale with the number of curved facets on very fine meshes. The rim of a held face counts by the same 0.25 mm rule

Nobody has published bars whose notch opens the layers. Where a load pulls layers apart, a sharp inner edge therefore counts with ten times the stress beside it, and the answer names the place. A rounding there helps, or another way to lay the part.

The solver compares two successive lattices. It keeps both stress intervals and widens the result if extrapolation of the change in peak stress goes farther. The low and high ends can come from different places. A new lattice can reveal a peak that both earlier lattices missed.

For buckling, each cut cell uses the mean stress over its material. The geometric stiffness uses the full displacement gradient. The solver estimates the largest loss of stiffness and increases the upper stress estimate to account for this loss.

The cells get finer until the answer is clear or the solver reaches its work limit. If the first clear result comes at the node target or later, the solver allows one more refinement to confirm it within the limit on levels. A `holds` needs a second lattice, turned another way, that says the same. Three checks can only take an answer away: no range may end below what the forces ask of any cut through the part, the cells have to tell nearly all of it, and no held place may move.

### Why this method

| Method | Verdict | Reason |
|---|---|---|
| Tetrahedra cut at the surface | taken | No mesher that can fail. Volume, thin walls and slits are exact in any cell size |
| Cubes, each full or empty | no | Used before. A slit thinner than a cell was glued, and the stress came out at 0.45 to 0.99 of the formula |
| TetGen, Gmsh, CGAL meshes | no | AGPL and GPL do not fit Apache-2.0 |
| Netgen, Mmg | no | LGPL in C++, which every user would have to build and link |
| fTetWild | no | Its surface may be off by a tolerance, which closes thin slits. C++ and GMP |

One system of 57,684 numbers, on one thread with the same order of elimination:

| Library | License | Time | Memory | Rest |
|---|---|---|---|---|
| faer 0.24.4 | MIT | 0.9 s | 0.5 GB | 6e-14 |
| faer, column by column | MIT | 29 s | 0.7 GB | 1e-13 |
| sprs-ldl 0.10 | LGPL-2.1 | 37 s | 0.9 GB | 2e-13 |
| nalgebra-sparse 0.12 | Apache-2.0 | 47 s | 1.2 GB | 2e-13 |

CHOLMOD and UMFPACK were not measured, as their fast parts are under the GPL.

### How sure the range is

- **By mathematics**: the volume in every cell, and that a coarse lattice never makes the part softer than it is, as long as every place that is held stays held
- **By comparison only**: how far off a stress is. It comes from the jumps between cells and from the pull on walls that a cell glues, each weighed by a second solve for that place. The factors were set on parts with known answers and are no proof

### Checked parts

An earlier calibration run covered 448 parts of 14 kinds (grooves, rounded and sharp-bottom grooves, hair-thin slits, hairpins, ribs, strips, plates, holes, notches, propped arms, L-corners, tubes and hollow arms, turned in space and with weaker layers). In that run, no part above its limit came out `holds`. These counts describe the calibration run. They do not measure the accuracy of the current solver.

| Load as a share of the formula | `holds` | `fails` | `not_clear` | `not_supported` |
|---|---|---|---|---|
| 0.25 to 0.50 | 71 | 0 | 40 | 1 |
| 0.50 to 0.95 | 19 | 0 | 89 | 4 |
| 1.02 to 1.40 | 0 | 4 | 108 | 0 |
| 1.42 to 1.49 | 0 | 2 | 54 | 0 |
| 1.51 to 1.65 | 0 | 15 | 41 | 0 |

The five `fails` below 1.49 on corners and hairpins had weaker layers than the lines in them, so the load was above the average of the layers. The one remaining `fails` at 1.49 was a propped arm whose clamped-wall bending moment in 3D was 1% above the idealized knife-edge beam formula.

How often it gives `holds` depends on sharp inner edges pulled across the layers: at 0.25 to 0.50 of the formula, plates, strips, propped arms and rounded grooves held in 32 of 32 cases, while sharp L-corners and hairpins held in 0 of 16 because the tenfold rule for unmeasured sharp inner edges across layers turned sharp-edge cases into `not_clear`. Rounding the groove restored `holds` (12 of 16 below the limit against 9 of 16 for sharp twins).

## Not covered

- A part that turns by more than 14 degrees under its load, or that may jump aside like a thin rod
- Walls thinner than two printed lines
- Round holes under pure shear (equal opposite biaxial stress, such as a perforated shaft in pure torsion or a pure-shear panel): the surface-rise curve is calibrated to tension and bending fields and can read up to ~12% below the exact pure-shear peak at a smooth round hole (covered by the default safety factor of 2, but not guaranteed at safety 1)
- Parts in pieces or with several bodies, wear, shocks, loads that come and go many times, light and chemicals
- Layers that hardly hold together. The rule for sharp edges across layers is safe down to a bond of about 0.004 kJ/m², more than ten times less than the weakest that anybody published a number for. Some prints were too weak to be measured at all
- What the slicer does in fact: seams, gaps, supports, or a print that is worse than the bars were
