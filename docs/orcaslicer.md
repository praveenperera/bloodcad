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
- **Supports and a brim that the changed file asks for are ignored.** Opening the file for the first
  time gives each part what it asks for. From then on the project has its own settings, and a reload
  changes only shapes: if you add `supports` to the model later, switch them on in the project too, or
  open the new file as a new project. This is from reading the source of OrcaSlicer, not from a test
  in the window.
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

## From the command line

OrcaSlicer also slices without a window. `blood run orca.main -- check FILE.3mf` does it for the files of `print`, in Docker, and
`./bloodcad.sh ready` calls it for you. The grams and the time that it tells are for 2 walls, or as many as in `--walls 3`, which `ready`
takes too. For another bed than 256 x 256 mm, pass it as in `--bed 220x220x250`, or plates after
the first one lie in the wrong place.

With your own call of OrcaSlicer, `--arrange` decides where a part goes. We sliced a part around the origin, as an STL file from
`parts/` is:

| | Result |
| --- | --- |
| `--arrange 0` | Refused: "The plate has nothing to slice: it is empty, or no object on it is both printable and fully inside the print volume." The part keeps its place, and an origin at its middle is the front left corner of the bed, so most of the part is off it |
| `--arrange 1`, or without `--arrange` | Sliced. OrcaSlicer moves the part onto the bed itself |

So give OrcaSlicer the 3MF file, whose parts lie on the bed already and which needs `--arrange 0` to keep them there. For an STL
file, leave `--arrange` out.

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

We also sliced parts in two filaments with both loaded, and compared the G-code of every layer
with the bodies: letters set into a plate, raised letters, a painted cube, and a cube
with only slot 2. Every body was printed by the filament of its slot, and by no other. These
things are good to know:

- **Strokes that are not wider than a line are left out, without a message.** With "Classic" walls,
  which most of the profiles use, an inlay 20 mm long needs more than the width of the outer
  line. That is 0.42 mm in the Bambu profiles for a 0.4 mm nozzle, 0.5 mm on their first layer, and
  0.45 mm without a setting. The filament around the inlay stays where it is, so an empty groove
  remains. Small islands, below about 7 mm², get a line of 0.38 mm. The same happens to
  thin raised ribs in one filament.
- "Arachne" walls and "Detect thin wall" print strokes from 0.2 mm on. Arachne makes them 0.4 mm wide,
  over the filament beside them. Both leave out 0.1 mm.
- `kit` therefore warns with `body-width` about any wall or stroke below 0.5 mm, and below 0.55 mm where
  it starts on the bed. This also holds for parts in one filament. `least_width` allows a thin wall that you want.
- Paint on a level top goes about four layers deep. On a wall it goes to the middle of the part,
  with the infill, but the lowest layer of the wall keeps the color of the bottom. The two layers above that are
  colored only 0.6 and 1.4 mm deep.
- From the command line, load as many filaments as there are slots. With one, everything prints in
  that one, without a message.

From reading its source (not tested): in the window, on a single-nozzle printer without a filament
changer, slicing may prompt you to assign the added filaments first. The command line did not.

## Supports and a brim from the file

A part of a model can [ask for supports and a brim](models.md#supports-and-a-brim). We sliced five parts on one plate that
ask for different things, and read the lines around each one from the G-code:

- Every part got what it asks for, and nothing that it did not ask for: supports everywhere with a brim of 3 mm,
  supports from the bed only, no supports and no brim, and an automatic brim.
- This holds against the process too. With supports and a brim on for everything, the part with `.Off` got none, and only
  the part that says nothing followed the process.
- **With a manual support type in the process, a file cannot turn supports on.** We tried "tree (manual)". OrcaSlicer then prints
  only painted ones, and does not say that a part gets none. Choose an automatic type.
- Supports reach beyond their part. Two parts that both have "normal (auto)" ones needed 5.25 to 6 mm between them, with
  layers of 0.08 to 0.28 mm. With less, OrcaSlicer reports a conflict in the G-code. `kit` leaves 10 mm there. An expansion of the supports or a style
  "tree slim" needed up to 12 mm, so move the parts apart if you choose those. A brim ends at the next part and at the edge of the bed,
  so `kit` leaves room for the width that a part asks for.
- "Normal (auto)" supports take the place of a brim. A table on a stem got none, since the supports stand right beside the stem. With "tree
  (auto)" it got one.
- Which type, angle and pattern the supports have stays as in your process. An automatic brim may be none, when
  OrcaSlicer finds the foot wide enough.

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
  grip hangs between its feet, got none.
- Once supports are on, most edges and points that start in the air get one, though no face there faces down enough. "Normal (auto)" left out
  edges between steep sides, and "tree (auto)" an edge of 6 mm held at both ends. `check` still names them all, so look
  at them in the preview.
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

`blood run orca.main -- check` automates the headless checks. It needs Docker and
downloads about 500 MB on the first run. It opens and slices sample files in
OrcaSlicer and checks names, sizes, positions, filament slots, face colors, plates,
settings, a modifier block, paint, and the supports and the brim that each part asks for. It also reads the G-code and
finds bodies that their filament leaves out by 1 mm² or more on a layer. That takes seconds for most parts, and can
take a few minutes for a high one that fills the bed.

The G-code names the object that each line belongs to, so every object is judged by its own layers. Lines of supports,
brims and ironing do not count. A part on a raft is looked for on top of it. A face in the exact middle of a layer,
where OrcaSlicer cuts, may start with this layer or the next one. A sheet of one layer between two such heights can get
lost altogether, which the check reports.

A place that is narrower than a line of plastic and missing in one layer only is a note and no failure. Roundings and slopes
often end in such a sliver. The same place in two layers in a row, or a place as wide as a line (0.42 mm), fails the check.

For your own files, notes pass on what OrcaSlicer warns about, such as a part that needs supports, and how much plastic
supports and rafts take. Notes do not fail the check. Each plate gets a line with its grams of PLA, its layers and a time.
The time is for made-up slow speeds, so use it only to compare two versions of a part. Files from other programs work too, such as OpenSCAD and build123d.

The samples verify that a wrong size, wrong slot, missing part, stroke that is too narrow, or lost setting is caught.
Pass your own files to check them instead:

```sh
. scripts/env.sh
blood run orca.main -- check
blood run orca.main -- check part.3mf
```

The check uses a 256 mm bed, so it refuses files made for a larger one.

Reload and replace exist only in the window, so the table above was tested by hand
and has to be tested again for another version. The slots were tested the same way, with
one filament loaded, and with other slots and another face color put into the saved project.

Not tested: other versions, Windows and macOS, height ranges, several copies of one
object, and cut objects. Nothing was printed.
