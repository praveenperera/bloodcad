# Motion clearance certificates

`feruscad check model.fcad --certify-motion` asks for a certificate for each motion clearance
requirement. The command succeeds when the regular checks pass and every requested motion claim
is certified. Add `--json` to get the full proofs in `motion_certificates`. A design with no
motion requirements has an empty list. When checking variants or the ends of size ranges,
certification also applies to the builds that the command checks there.

A model can give one moving part and one stationary part to either requirement. Add the returned
requirement to the design's `requirements` list.

```fcad
slide_clearance(moving: drawer, still: guide, along: X, from: 0mm, to: 40mm, gap: 0.5mm)
turn_clearance(moving: lid, still: frame, around: Z, from: 10deg, to: 100deg, gap: 0.5mm)
```

For Rust models, call `Motion::certify_clearance(gap, Options::default())` for one motion or
`Design::certify_motion(Options::default())` for the design's motion requirements. The SDK
supports any number of participating parts and a signed drive ratio on each track. A certificate
accepted by `feruscad::motion_certificate::verify(&certificate)` proves the gap for its embedded
claim. To read a CLI proof into `motion_certificate::Certificate`, deserialize the `certificate`
field of a certified entry using `serde_json` with its `float_roundtrip` feature.

## What the proof covers

| Request | Coverage |
| --- | --- |
| A stationary part, one linear slide or one fixed-axis turn per part | All positions in the closed drive range, in either traversal direction. Each unordered pair is checked, including stationary and co-moving pairs |
| Positive clearance | The distance between the convex hulls of the listed facet vertices is at least the requested gap in mm |
| Zero clearance | The convex hulls are strictly separated throughout |
| Compound moves on one part, sampled paths or substituted bent shapes | Unsupported |
| Contact permissions, joined parts, press fits between distinct parts, rest and climb | Unsupported |
| Parts with interleaved convex hulls, including many pins in bores and nested bodies | The plane search can end without a proof even when the faceted bodies are clear |
| Exact curved surfaces, deformation, physical tolerances or exported file identity | Outside the claim |

The claim is about the vertices of the placed, modeled facets before export rounding. A convex
hull contains the whole faceted body, so a plane that separates the hulls also covers concave
parts whenever a plane exists. Compare the claim's vertices, part list, tracks, range and gap
with the intended model before relying on it. The verifier accepts a sound proof about the
geometry it receives and does not identify which geometry a model was meant to use.

## How a span is proved

Each subinterval supplies a plane normal. At its midpoint the verifier projects every vertex
of both moved hulls onto that normal. The lowest projection of the second hull minus the highest
of the first gives a separation lower bound. The verifier then subtracts the largest possible
loss from the midpoint to either end.

- A slide uses its signed rate times its direction. The loss for both slides is bounded by the
  magnitude of their relative velocity projected along the normal, times the drive distance.
- For a turn, the speed of each point is bounded by the largest vertex radius times the absolute
  angular speed in radians. The verifier recomputes that radius from cross products with the
  normalized axis. A point cannot move farther than its arc length, so its projected movement
  is at most the radius times the angle traveled times the normal's length.

The checker encloses every arithmetic result by rounding outwards in binary64. It encloses sine
and cosine by quadrant reduction and a Taylor series with an explicit remainder. It checks both
serialized bounds against its recomputation, subtracts the loss conservatively, and compares with
the gap times the normal's length. Span endpoints must exactly meet in ascending order and cover
both ends of the range for every pair. Missing pairs, holes, overlaps, invalid numbers and bad
witnesses are rejected. The checker performs no geometry search.

## When a proof cannot be made

`Unsupported` identifies a track, claim or numeric input outside the subset. The checker accepts
finite coordinates, drive endpoints, rates and nonnegative gaps bounded in magnitude by one
million in their respective units. The default search examines at most 4,096 subintervals per
motion across all pairs, and subdivides at most 24 times down any branch. A failed search returns
`NotClear`. It can report a drive value and a measured gap as a diagnostic when it finds a
possible violation. That diagnostic is separate from the independently verified clearance
proof. A time, work or precision limit also yields `NotClear`, so it never passes as certified.

The ordinary motion checks continue to use the existing geometry engine's whole-range search,
including support for types of motion and contact beyond this certificate format. That search
can supply a verdict without furnishing a proof that another program can replay.
