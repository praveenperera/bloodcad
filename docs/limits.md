# Limits

What a printer can do, and what FerusCAD does not know. **The checks look at the shape only.** A part that passes them can still break, or
not do its job.

## What no check tells you

| Nobody warns you | What to do |
| --- | --- |
| A part, a hook or a clip is too weak | Print it, and load it with care. Parts split most easily between two layers, so let the load run along the layers |
| A clip does not bend far enough, or breaks | Print the clip alone first |
| A spring is too soft or too stiff | Print it and try |
| A hinge, a slide or a lid jams on its way | Check `clearance` in more than one position, which you model yourself. The check looks at the position in the model and at no other |
| A floor or a lid is too thin | At least 0.8 mm. A floor of 0.1 mm passes every check, so look at the cut in the picture |
| A hole is in the wrong place, or missing | Compare the volume, and look at the picture |
| A cutter ended just below the surface | Let it stick out by 1 mm. The skin that stays is as thin as you left it, and passes |
| A screw, a bearing or a motor has no room | Add it as a [reference part](reference-parts.md), and `overlap` finds what is in its way |
| The plastic gets soft in a hot car | Choose another material |

As far as we know, nobody has printed a part that FerusCAD made yet. The numbers on this page come from the program, or are common rules
where the page says so.

## What the checks warn about

For a nozzle of 0.4 mm. A warning does not stop the export, and stands in a line that starts with `warns`:

| | From where on | What to do |
| --- | --- | --- |
| `overhang` | More than 1 mm2 of a part looks down, is within 40 degrees of level, and is none of the short places below | [The table below](#does-it-need-supports) |
| `mid-air` | An edge or a tip starts with nothing below it | Turn the part, connect it with a slope, or ask for supports |
| `body-width` | A wall or a stroke of a letter is narrower than 0.5 mm, or 0.55 mm on the bed, seen from above | Make it wider. A wall that carries something needs 1.2 mm or more |
| `foot` | A part is tall for what it stands on, see below | Lay it down with `print:`, or give it `brim: .Width(5mm)` |
| `foot` | The weight of a part higher than 25 mm is not over its foot | Turn it, or use the brim that the warning names |
| `hollows` | A hollow is closed on all sides | Cut an opening, or leave it when nothing has to come out |

A part of 25 mm height needs a foot about 5 mm wide, one of 50 mm a foot of 10 mm, and one of 130 mm a foot of 15 mm.

These stop the export:

| | What it means |
| --- | --- |
| `bodies` | The part falls into pieces |
| `contact` | Less than 10 mm2 of the part lies on the bed. Turn it onto a flat side |
| `overlap` | Two parts are in the same place |
| `clearance` | The gap between two parts is more than 0.02 mm away from what you asked for |
| `tolerance-stack` | A gap, an axis or a step may leave its limits over [the tolerances that you gave](tolerance.md), or nothing proves that it stays |
| `bed` | The part is larger than the bed. It has to lie along the sides of the bed, so a long bar that would fit from corner to corner is refused too. [Cut it into pieces](recipes.md#longer-than-the-bed) |

## Wall width

`body-width` checks each body in its print position. It measures across the wall at several heights, including
narrow places between holes or beside grooves. The default widths scale with nozzle diameter. A positive
`least_width` replaces both limits and stops export if a wall is too narrow. It applies before first-layer
relief. A value of zero skips the check.

A thin foot on solid material counts. So do blunt raised letters and thin bars with pointed tops.
The check leaves out floor and roof thickness, including webs less than 45 degrees from level.
It also leaves out these features.

- A tip that widens steadily from air into a wider body
- A sharp bump that tapers to zero in less than 0.4 mm on solid material
- A tapered rib that projects at most 1 mm from a wide wall
- A steep V-shaped transition within 0.2 mm and seams less than 0.005 mm high

If the check cannot finish the search or follow a stroke to both ends, it reports `NotClear` unless
it has already found a thin wall. Check the wall and the letters in the slicer.

## What the evidence covers

Mesh checks and direct face counts can cover all discrete cases in the represented mesh. Size, gaps and continuous slide or turn
checks use geometric or numerical bounds within their documented tolerances. The support classifier, bridge reach, mid-air starts
and the `body-width` check use finite probes. A failed packing attempt says what the layouts the packer tried could fit. The separate optional thinnest-wall summary searches all wall candidates in the modeled
solid. If it runs out of time, it reports no measurement. A path supplied as a function is sampled, even when clearance is bounded
on the interpolation. `check --ends` samples the input space.

Printer defaults are assumptions. A geometric result against a default bed or fit uses that value as its limit, and the report
does not supply evidence that the physical printer has that bed size or makes that fit.

## Does it need supports?

These places print without supports, and `overhang` does not warn about them:

- A flat roof between two walls that are up to 20 mm apart
- A ledge that is held at one side and reaches 0.6 mm out, or 1 mm when it is no longer than 10 mm
- A round hole from the side, up to about 8.5 mm wide
- A round edge on the bed, up to 2 mm radius

For all others, the first row that fits says what to do. **These are common rules for PLA and a nozzle of 0.4 mm, and no tests of this
project:**

| What hangs | What it needs |
| --- | --- |
| A round hole from the side, up to 20 mm wide | Nothing, if a rough top is fine. Otherwise [a roof of 45 degrees](recipes.md#a-large-hole-from-the-side) |
| A round hole from the side, wider than 20 mm | A roof of 45 degrees, or supports |
| A round edge on the bed, up to 5 mm radius | Nothing, but its lowest part gets rough. A bevel of 45 degrees stays clean |
| A round edge on the bed, more than 5 mm radius | A bevel of 45 degrees below it, or supports |
| A ledge that is held at one side, up to 3 mm wide, such as the hook of a clip | A slope of 45 degrees below it |
| The same, wider than 3 mm | A slope of 45 degrees, another way up, or supports |
| A flat roof that is longer than 20 mm from wall to wall | Supports, or another way up |
| The ceiling of a closed hollow | An opening, since supports cannot be taken out. Or make the ceiling a cone |

When a place is fine as it is, say so in the model. `part("jar", jar, most_reach: 2mm)?` takes what reaches up to 2 mm out from the wall that
holds it, where a flat roof between two walls counts with half its length. `most_overhang: 60mm2` takes so much area. **Anything larger
then stops the export.** For supports, write `supports: .Everywhere`.

## Checks over input ranges

A [range check](command.md#all-sizes-at-once) visits discrete products within a build budget. For continuous sizes, scalar bounds cover
supported expressions in explicit guards. A possible zero divisor in a straight-line scalar division or remainder leaves a box
open, as does a division whose result may overflow. A computed measurement, a guard inside a helper or loop, and an unsupported
scalar function can leave a guard open. Dependency matters: two reads of the same input are bounded independently, so a narrow
range can require further splits.

Mesh validity, geometry requirements and dimensional relationships calculated from the finished geometry are checked at sample points.
A narrow interval of bad geometry can fall between all the samples. Text inputs leave their character-count domain open.
External file contents are held at the declared defaults when checking ranges.

## What the program cannot do

- **Curves are flat pieces.** They stay within 0.01 mm of the true curve on a cylinder or a cone, up to 0.02 mm on a ball or a ring,
  which curves both ways, and further off at rounded corners. So a round part has slightly less volume than the formula says, and no
  setting makes the pieces finer
- **Rounds need room.** `fillet` and `chamfer` refuse a size that does not fit. Choose all edges that meet at a corner in one step, since a
  second round across the first one is often refused
- **`shell` refuses some shapes.** `any_shell` tries it too, and then builds the wall on a grid. Its `.way` says how far off that is
- **No joints and movements.** There is no call for a hinge, a clip or a ball joint yet, so you draw them, as in [recipes.md](recipes.md). No check
  moves a part. Only `mesh` proves that two gears turn
- **The program stops a model** that builds for more than 120 seconds, makes a solid of more than 4 million triangles or needs more than
  4 GB of memory. The error says which limit it was
- **A design has at most 36 plates**, since OrcaSlicer opens no more in one file

Gaps, holes and the bed are guesses until you [measure your printer](start.md#measure-your-printer).
## Optimization limits

The optimizer samples continuous quantities and large integer ranges. A narrow feasible region can
fall between samples, and local refinement can finish near a local minimum. The result names the
best feasible build actually found. With a time cutoff, faster and slower runs can complete different
numbers of candidates, even though the candidate order is deterministic.

Geometry-based mass and cost assume a solid print in one uniform material. They omit infill
settings, support material, waste, and other costs. The time proxy is a height in mm and cannot
predict extrusion, travel, or processing time. A slicer measurement depends on its settings.
Strength requirements need independent evidence, including calibration where relevant. An
unsupported or uncertain requirement blocks feasibility.

## Continuous motion certificates

`check --certify-motion` covers clearance between convex hulls of modeled facets for stationary
parts, straight slides and fixed-axis turns. The [motion certificate guide](motion-certificates.md)
lists unsupported claims, numeric limits and what happens when the search reaches its budget.
