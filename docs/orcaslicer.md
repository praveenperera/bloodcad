# Changing a part after you set it up in OrcaSlicer

You can change a part in your program and bring the new shape into a saved
OrcaSlicer project. Walls, infill, support settings, modifier blocks, names and
positions stay. Painted supports and painted seams do not, so check them and
paint them again.

All of this was tried in OrcaSlicer 2.5.4.

## Steps

1. Open the 3MF file in OrcaSlicer and choose your printer, filament and
   process. If the file has several filaments, choose the filament and color of
   each added one, too. [printing.md](printing.md) shows how to write one.
2. Set up the parts, and save the project in the same folder as the 3MF file,
   under another name.
3. Change the program and run it again. Keep the name of the 3MF file and the
   order of the parts and of their bodies in it. Add new parts at the end.
4. Open the project, right-click an empty spot of the plate and choose
   **Reload All**. This updates every part on every plate.
5. Look at modifier blocks and painted areas, fix them, slice, and look at the
   preview.
6. Save under a new name if you want to keep the old version.

If OrcaSlicer cannot find the 3MF file, it asks for it. Pick the new file once,
and all parts from it are updated.

## What survives

| | Reload All, or Reload from disk | Replace 3D file |
| --- | --- | --- |
| Walls, infill and support settings of a part | Kept | Kept |
| Name and position on the plate | Kept | Kept |
| Filament that you chose for a part or a body | Kept | Not tried |
| Place of the bodies of one part against each other | Kept in files from `print` | Not tried |
| Modifier block and its settings | Kept, same spot on the plate | Kept, same spot on the plate |
| Where the changed part grows | From its middle, both ways | From its own origin, as in your program |
| Colors of faces that your program gave | Taken from the changed file | Not tried |
| Colors that you painted in OrcaSlicer | Lost | Not tried |
| Painted supports and seam | Lost | Lost |
| Painted supports and seam, with "keep painting" on | Partly kept, may be misplaced | Partly kept, may be misplaced |

- **Modifier blocks do not follow the part.** We made one arm of a bracket 10 mm
  longer. After a reload, the bracket had moved 5 mm on the plate, because its
  middle stays where it was. The block no longer sat on the end of the other
  arm. After "Replace 3D file" that arm had not moved, and the block still fit.
- **Lost paint gives no message.** Supports stay switched on, but supports that
  only go where you painted disappear. The bracket went from 1,339 mm³ of
  support to none.
- **Filament slots in the changed file are ignored.** Your project keeps the slots that
  it has. To take new ones from the file, open the file as a new project.
- **Bodies of one part stay together only in files that `print` wrote.** OrcaSlicer keeps
  the middle of each body where it was. We made the plate of a badge 10 mm longer on one
  side, and the letters ended 5 mm off. `print` therefore gives each body two more points,
  at the corners of the box around the whole part. No triangle uses them. All bodies then
  have one middle, and in the same test every letter kept its place on the plate. The
  G-code is the same with and without these points. Look at an inlay after a reload all
  the same, above all if your project came from another program.
- **A new body is not added, without a message.** If a body is gone, OrcaSlicer says
  "Unable to reload" and keeps the old one. In both cases, delete the part and add it
  again from the new file.
- **Colors of faces follow your program, not your brush.** We painted the top of a cube
  with another filament, made the cube larger and reloaded. The top had the filament
  from the file again, and the other sides kept theirs.
- **"Keep painted feature after mesh change"** is in Preferences, under
  experimental features, and is off by default. With it on, 83% of the painted
  support area on the bracket was left, 5 mm away from where it belonged. On a
  round knob that went from 128 to 1,024 triangles, 28% of the painted seam was
  left. On a larger part whose wall moved 5 mm, 2% of the support area and none
  of the seam were left. Leave it off if your program colors faces: with it on, a cube
  that went from 20 to 32 mm lost the colors of all its faces.
- **A renamed part** keeps its settings and its old name in the list. Only the
  shape inside takes the new name.
- **Changing the order of the parts silently puts one part's shape under another
  part's settings.** OrcaSlicer finds a part by the file name and its place in the
  file, not by its name. When we wrote the same three parts in another order, each
  object got the shape of a different part, without a message.

"Replace 3D file" is under **More** when you right-click a part. If the object
has a modifier block, open the object in the list and right-click the part
inside it. The new file must hold only one part, or OrcaSlicer says "Unable to
replace with more than one volume".

## Several filaments

We loaded one filament and opened files with slots up to 4.

- OrcaSlicer added filaments up to the highest slot, and every part and body had the
  slot from the file. The filament and color that were there before stayed. The added
  ones had the same preset and one color, so choose them yourself.
- A project file needs a mark for this, or OrcaSlicer moves every body to the first
  filament when the others are missing. `print` writes this mark only for slots above 1.
  It lists as many colors as there are slots. OrcaSlicer counts them and does not use
  them.
- Colors in the way of the 3MF standard, beside the slots, changed nothing. OrcaSlicer
  uses the slots.
- Faces with a filament of their own were read as painted, each with the right
  filament. OrcaSlicer has this in an attribute of its own on each triangle, and `print`
  writes it only in the file with all plates.

We also sliced parts in two filaments with both loaded, and compared the G-code of every layer
with the bodies: letters set into a plate, raised letters, a painted cube, and a cube
with only slot 2. Every body was printed by the filament of its slot, and by no other. These
things are good to know:

- **Strokes that are not wider than a line are left out, without a message.** With "Classic" walls,
  which most of the profiles use, an inlay 20 mm long needs more than the width of the outer
  line. That is 0.42 mm in the Bambu profiles for a 0.4 mm nozzle, 0.5 mm on their first layer, and
  0.45 mm without a setting. The filament around the inlay stays where it is, so an empty groove
  remains. Small islands, below about 7 mm², get a line of 0.38 mm. The same happens to thin raised ribs in one filament.
- "Arachne" walls and "Detect thin wall" print strokes from 0.2 mm on. Arachne makes them 0.4 mm wide,
  over the filament beside them. Both leave out 0.1 mm.
- `kit` therefore warns with `body-width` below 0.5 mm, and below 0.55 mm for a body on the bed.
- Paint on a level top goes about four layers deep. On a wall it goes 2 to 3 mm deep, but the lowest layer
  of the wall keeps the color of the bottom, and the second one is colored only 0.6 mm deep.
- From the command line, load as many filaments as there are slots. With one, everything prints in
  that one, without a message.

From its source, but not tried: in the window, on a printer with one nozzle and without a unit that
changes filament, slicing may ask you to assign the added filaments first. From the command line it did not.

## Supports and starts in the air

We sliced the parts of the [ladder](ladder.md) and of `models/`, 92 pieces the way they print, and compared
the G-code with what `check` says:

- What starts in the air is the same in both, piece by piece. "Floating regions" comes up exactly
  where `check` finds a piece that nothing holds.
- With supports from 40° on, also under bridges, only pieces with a face or an edge that `check` names
  got any, and they end there. In a few other places a slanted wall grows into a support and ends it.
- `check` also names what gets no support: overhangs so close to the bed that nothing fits below them,
  and with the usual settings short bridges.
- **No warning does not mean that no support is needed.** Three parts that need them, such as a handle whose
  grip hangs between its feet, got none. An edge held at its ends gets none either, and `check` warns about it.
- `support_volume` counts whole columns below an overhang. OrcaSlicer fills supports loosely, so its
  numbers are different ones. Use the first to compare ways to lay a part, not to know how much plastic goes.

## Opening files

- A 3MF file with only names, shapes and positions opens without questions. Every
  part is a separate object with its own name and size. OrcaSlicer centers the
  parts on the plate as a group.
- To put a second file on another plate, click **Add plate** first, then **Add**,
  and keep "Import geometry only".
- One file can fill several plates. It opens as a new untitled project, and the
  chosen printer, filament and process stay. If you have unsaved changes to a
  process, OrcaSlicer first asks whether to keep them. Choose Save, and the
  changed value stays.

## Is a tool needed that updates saved projects?

Not for now. Reloading keeps everything except paint, and a modifier block is
quick to move. A tool would only pay off if you often repaint the same parts. It
would have to match parts by name, shift blocks and paint together with the
feature they belong to, and read and write a project format that OrcaSlicer can
change in any release. It should always write a copy.

## How this was tested

The official Linux app ran offline with a window, using the profiles for a Bambu
Lab P1S, 0.20 mm layers and PLA. We set up three small parts, saved, closed,
opened, changed the shapes, and compared the saved projects and the sliced
G-code before and after. The new wall counts, infill and supports were checked in
the G-code. The larger part and the file with two plates were a doll bassinet.

`verify/orca/check.sh` repeats what works without a window. It needs Docker and
downloads about 500 MB the first time. It opens and slices sample files with the
real app, and checks names, sizes, positions, filament slots, colors of faces, plates,
settings, a modifier block and paint. In files with several filaments, it reads the G-code and finds bodies
that their filament leaves out by 1 mm² or more on a layer. It also makes sure that a wrong size, a wrong slot,
a missing part, a stroke that is too narrow and a lost setting are caught. Give it your own files to check those instead:

```sh
verify/orca/check.sh
verify/orca/check.sh part.3mf
```

The check uses a 256 mm bed, so it refuses files made for a larger one.

Reload and replace exist only in the window, so the table above was tested by hand
and has to be tested again for another version. The slots were tested the same way, with
one filament loaded, and with other slots and another face color put into the saved project.

Not tested: other versions, Windows and macOS, height ranges, several copies of one
object, and cut objects. Nothing was printed.
