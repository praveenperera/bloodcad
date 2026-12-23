# Text

`Font.draw` turns a text into flat areas, and `Drawing.extrude` raises them
to a solid that `union` adds to a part or `cut` takes out of it. The areas are a
[drawing](drawings.md), so offsets, sheets and sweeps take them too.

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

`size` is the size of the font in mm, as in brepjs, and not the height of a
letter. Capitals of most fonts reach about 0.7 of it. `Font.metrics` gives the
heights that hold for every text, and `Font.measure` the width of one.

For a nozzle of 0.4 mm, strokes and gaps need at least 0.4 mm. Bold letters
without serifs, such as Inter Bold, need a size of about 7 mm for that. Two
lines per stroke hold better, so 10 mm and more is a good start.

## Fonts

TTF and OTF files work, with TrueType or CFF outlines. Kerning comes from the
GPOS table, by its rules for Latin, or from the older `kern` table when there is
no other. Text in other scripts gets the same rules. A variable font gives its
default style.

These are refused with an error:

- WOFF, WOFF2 and collections (TTC), CFF2 outlines, and CFF glyphs that calculate
  or that put accents on
  letters by character codes
- Characters without a glyph, tabs, and other control characters
- Scripts whose letters join, stack or run from right to left, such as Arabic,
  Hebrew and Devanagari, and accents that stand on their own. Type é as one
  character

There are no ligatures, as in brepjs.

Fonts are treated as hostile input. Every offset and count is checked, and
there are limits on nesting, points and steps.

## Areas

Letters are filled where their contours wind around a place, so parts of a
letter that overlap become one area. Points lie on a grid of 0.00006 mm. Where
parts touch in a single point, they come apart by 0.004 mm, because a solid
cannot have an edge with four walls. Areas thinner than about 0.001 mm are
dropped.

Curves become straight lines within the `tolerance` of the text, 0.01 mm unless
you say otherwise. A gap below 0.0001 mm is refused, because points on the grid
cannot keep it, and so is a curve that needs more than 10,000 lines. Bends
within 0.0005 mm stay corners. Letters may reach 8,000 mm from the origin.
