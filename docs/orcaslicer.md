# Changing a part after you set it up in OrcaSlicer

You can change a part in your program and bring the new shape into a saved
OrcaSlicer project. Walls, infill, support settings, modifier blocks, names and
positions stay. Painted supports and painted seams do not, so check them and
paint them again.

All of this was tested in OrcaSlicer 2.5.4.

## Steps

1. Open the 3MF file in OrcaSlicer and choose your printer, filament, and
   process. If the file uses multiple filaments, choose the filament and color for
   each added slot as well. [printing.md](printing.md) shows how to write one.
2. Configure the parts, and save the project in the same folder as the 3MF file
   under a different name.
3. Update the program and run it again. Keep the 3MF file name and the
   order of the parts and their bodies unchanged. Add new parts at the end.
4. Open the project, right-click an empty spot on the plate, and choose
   **Reload All**. This updates every part on every plate.
5. Inspect modifier blocks and painted areas, fix them, slice, and check the
   preview.
6. Save under a new name if you want to keep the previous version.

If OrcaSlicer cannot find the 3MF file, it prompts for it. Pick the new file once
to update all parts from it.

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

- **Modifier blocks do not follow the part.** We lengthened one arm of a bracket by 10 mm.
  After reloading, the bracket shifted 5 mm on the plate because its
  center stayed fixed, leaving the modifier block off the end of the other
  arm. With "Replace 3D file", that arm did not move and the block still aligned.
- **Lost paint gives no warning.** Supports stay enabled, but supports restricted
  to painted areas vanish. The bracket dropped from 1,339 mm³ of
  support to none.
- **Filament slots in the updated file are ignored.** Your project keeps its existing
  slots. To pull in new ones from the file, open it as a new project.
- **Bodies of one part stay aligned only in files written by `print`.** OrcaSlicer keeps
  each body's center fixed. When we lengthened a badge plate by 10 mm on one
  side, its letters ended up 5 mm off. `print` therefore adds two extra vertices to each body
  at the corners of the whole part's bounding box (unused by any triangle). All bodies then
  share one center, and in the same test every letter stayed aligned on the plate. The
  sliced G-code is identical with and without these points. Still inspect inlays after a reload,
  especially if your project came from another program.
- **A new body is silently skipped.** If a body is removed, OrcaSlicer reports
  "Unable to reload" and keeps the old mesh. In either case, delete the part and re-add it
  from the new file.
- **Face colors follow your program, not your brush.** We painted the top of a cube
  with another filament, resized the cube, and reloaded. The top reverted to the filament
  from the file, while the other sides kept theirs.
- **"Keep painted feature after mesh change"** is under Preferences >
  experimental features, and is off by default. With it on, 83% of the painted
  support area on the bracket remained, shifted 5 mm from where it belonged. On a
  round knob that went from 128 to 1,024 triangles, 28% of the painted seam
  remained. On a larger part whose wall moved 5 mm, 2% of the support area and none
  of the seam remained. Leave it off if your program colors faces: with it on, a cube
  resized from 20 to 32 mm lost all its face colors.
- **A renamed part** keeps its settings and old list name; only the
  shape inside takes the new name.
- **Reordering parts silently pairs one part's shape with another
  part's settings.** OrcaSlicer matches parts by file name and index in the
  file, not by name. When we exported the same three parts in a different order, each
  object received a different part's mesh with no warning.

"Replace 3D file" is under **More** when you right-click a part. If the object
has a modifier block, open the object in the list and right-click the part
inside it. The new file must hold only one part, or OrcaSlicer says "Unable to
replace with more than one volume".

## Several filaments

We loaded one filament and opened files with slots up to 4.

- OrcaSlicer added filaments up to the highest slot, and every part and body kept the
  slot from the file. Existing filaments and colors stayed unchanged; added
  slots inherited the same preset and one color, so pick them yourself.
- A project file needs a marker for this, or OrcaSlicer reassigns every body to slot 1
  when higher slots are missing. `print` writes this marker only for slots above 1,
  listing as many colors as there are slots; OrcaSlicer counts them and ignores the colors
  themselves.
- Standard 3MF base-material colors alongside slots had no effect; OrcaSlicer
  uses the slots.
- Faces with their own filament imported as painted faces with the right
  filament. OrcaSlicer stores this in a custom attribute per triangle, which `print`
  writes only in the all-plates file.

From reading its source (not tested): on a single-nozzle printer without a filament
changer, slicing may prompt you to assign the added filaments first.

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

`verify/orca/check.sh` automates the headless checks. It needs Docker and
downloads about 500 MB on the first run. It opens and slices sample files in
OrcaSlicer and checks names, sizes, positions, filament slots, face colors, plates,
settings, a modifier block, and paint. It also verifies that a wrong size, wrong slot,
missing part, or lost setting is caught. Pass your own files to check them instead:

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
