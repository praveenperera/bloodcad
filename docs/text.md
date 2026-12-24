# Text

`Font.draw` converts text into flat 2D regions, and `Drawing.extrude` raises them
into a solid that `union` adds to a part or `cut` subtracts from it. The result is a
[drawing](drawings.md), so offsets, sheets, and sweeps work on it too.

```blood
let font = cad.Font.parse(std.sys.Fs.read("Inter-Bold.ttf")?)?
let words = font.draw("LEFT\nSIDE", .{ size: 8.0, align: .Center })?.centered()?
let top = cad.Plane.named(.Xy, 3.0)?
// 0.8 mm deep, and out of the face by the same amount so that no skin stays
let tool = words.extrude(1.6)?.moved(cad.Affine.shift(cad.v3(0.0, 0.0, -0.8)).then(cad.Affine.onto(top)))?
let engraved = cad.cut(plate, tool)?
```

[examples/label](../examples/label) is a whole program. It makes a raised and an
engraved sign, and refuses letters that a nozzle of 0.4 mm cannot draw.
`cad.Nozzle` makes that [check](surface-detail.md#what-a-nozzle-can-print).

For a name around a knob or in a hole, see [surface-detail.md](surface-detail.md).

## Sizes

`size` is the font's em-size in mm (matching brepjs), not the cap height.
Capitals in most fonts reach about 0.7 of `size`. `Font.metrics` returns font-wide
vertical metrics, and `Font.measure` measures the width of a specific string.

For letters of an exact height, ask the font for the corresponding size:

```blood
let size = font.size_for_capitals(10.0)?          // H is 10 mm high, and so are B and X
let sign = font.draw("BOX 8", .{ size, round_letters: .Level })?
```

O, S, and 8 print slightly taller than B and X (by 0.3 mm here, half of it below the
baseline) because fonts add overshoot so round letters do not look visually smaller.
`round_letters: .Level` scales them to match flat letters' height while leaving accents and descenders
unchanged.

For a 0.4 mm nozzle, gaps and strokes need to be at least 0.5 mm: with many
profiles, OrcaSlicer leaves out long raised strokes that are not wider than its line of
0.42 to 0.45 mm. Capitals and digits of a bold sans-serif font such as Inter Bold need a size of about
9 mm for that, and small letters about 11 mm; two lines per stroke print more reliably, which takes about 15 mm.

## Strokes and gaps

`Drawing.widths` measures any drawing, and tells where it is narrow:

```blood
let w = sign.widths()?
// w.thinnest_stroke.width is 1.12 mm, around w.thinnest_stroke.at
```

| Width | What it is |
| --- | --- |
| `thinnest_stroke` | The narrowest circle that touches two edges of a stroke which face each other |
| `widest_stroke` | The largest circle that fits into the letters |
| `narrowest_gap` | Like the thinnest stroke, but between letters, between parts of a letter and in holes |
| `smallest_opening` | The hole that fills up first, by the largest circle that fits into it |

At a joint, the circle has to fit too. The bowl of a bold d gets thin where it meets
the stem, and that is often the thinnest place of a text. A joint is also wider than its
strokes, so the widest stroke is usually at one. Corners and notches that close to a point
do not count, because every circle fits somewhere on the way to the point. A stroke that
ends in a point counts up to the place where it begins to close.

Strokes of one font vary a lot. In Inter Bold they are this wide in mm, for every 10 mm of
the height of a capital:

| Letters | Thinnest stroke | Widest place |
| --- | --- | --- |
| A to Z | 1.12 in B, 1.4 to 2.05 in the others | 2.04 in J to 2.68 in N |
| 0 to 9 | 0.90 in 6 and 9 to 1.69 in 0 and 7 | 2.04 in 5 to 2.54 in 2 and 4 |
| a to z | 0.64 in m to 2.01 in i and l | 1.98 in v to 2.58 in k |

So a name in capitals 12 mm high has strokes of about 1.3 to 3.2 mm. The bar of I is
2.05 mm wide, and thinner places are mostly joints.

To ask only whether a stroke is too thin, `Drawing.stroke_below(0.5)` gives the thinnest one below that
width, or nothing. It is much faster for a drawing with many holes.

`Nozzle.legibility` gives the same widths, next to its answer whether a nozzle can draw the
letters.

For bolder letters, offset the drawing. An offset adds twice its distance to every
stroke, but also to the height, and takes it from the gaps. `letter_spacing` gives the gaps
between the letters back. For capitals of 10 mm with strokes of 2.4 mm:

```blood
let (height, stroke) = (10.0f64, 2.4f64)
let plain = font.draw(text, .{ size: font.size_for_capitals(height)?, round_letters: .Level })?
let share = plain.widths()?.thinnest_stroke.width / height
let start = (height - stroke) / (1.0 - share)
let by = (stroke - share * start) / 2.0
let size = font.size_for_capitals(start)?
let bold = font.draw(text, .{ size, round_letters: .Level, letter_spacing: 2.0 * by })?.offset(by)?
```

An offset rounds outer corners, and junctions can thicken faster than straight strokes.
Measure `bold` again afterward, including its counters, which shrink.

## Fonts

`fonts/inter/Inter-Bold-subset.ttf` comes with BloodCAD. It has the letters, digits and signs of ASCII, the accented letters of Latin-1 and Latin Extended-A
(`é ß ø ł š ő ž`, which covers most languages of Europe, without the old `ŉ`), signs such as `€ £ § ° ± × ÷ ½ ² µ ©`, and the arrows `← ↑ → ↓ ↔ ↕ ↖ ↗ ↘ ↙`.
It has no Greek, no Cyrillic, no `™ Ω ✓ …` and no curly quotes. For those, put another font next to your model.

A letter that the font lacks is never left out. `check` stops with `cad.TextError.Missing, as the font has no "Ω" (U+03A9)`, and in a program
`font.has(character)` tells beforehand.

TTF and OTF files work, with TrueType or CFF outlines. Kerning comes from the
GPOS table (using its Latin rules) or falls back to the older `kern` table.
Other scripts use the same rules. Variable fonts render at their
default style.

These are refused with an error:

- WOFF, WOFF2, and font collections (TTC), CFF2 outlines, and CFF glyphs that use
  computed expressions or deprecated seac accents by character code
- Characters without a glyph, tabs, and other control characters
- Scripts whose letters join, stack, or run right to left, such as Arabic,
  Hebrew, and Devanagari, as well as standalone combining marks (use precomposed é)

There are no ligatures, matching brepjs.

Fonts are treated as untrusted input. Every offset and count is bounds-checked, with
hard limits on nesting, points, and steps.

## Areas

Letters are filled by contour winding, so overlapping parts of a
letter merge into one region. Points snap to a 0.00006 mm grid. Where
regions touch at a single vertex, they are separated by 0.004 mm, because a manifold solid
cannot have a non-manifold edge shared by four walls. Regions thinner than about 0.001 mm are
dropped.

Curves become straight segments within the text's `tolerance` (0.01 mm by
default). Gaps below 0.0001 mm are refused because the grid cannot
preserve them, as is any curve needing more than 10,000 segments. Bends
within 0.0005 mm stay sharp corners. Letters may extend up to 8,000 mm from the origin.
