# What to look up for a task

`scripts/guide.sh` prints the answer from any of these, such as `scripts/guide.sh models.md#fits`, which is shorter than the file. In a folder of your own it is
`./bloodcad.sh guide`, and the folders below are inside of `bloodcad/`.

| Task | Look up |
| --- | --- |
| Commands of a folder with your own designs, from the first one on | [start.md](start.md) |
| A folder of your own designs beside a clone of BloodCAD that is there already | [start.md](start.md#by-hand) |
| Steps from a request to a checked part: sizes, side on the bed, tests, pictures, warnings | [working.md](working.md) |
| What a printer can do: walls, floors, overhangs, gaps, holes, letters | [limits.md](limits.md) |
| Error messages, failed checks, warnings | [errors.md](errors.md), of the compiler [blood.md](blood.md) |
| Dimensions, also text, switches and choices | [models.md](models.md#dimensions) |
| Options of a part: plate, print side, supports, brim, bodies | [models.md](models.md#parts), [models.md](models.md#supports-and-a-brim) |
| Fits, clearance and gaps between parts | [models.md](models.md#fits), joints with gaps of their own [joints.md](joints.md) |
| Variants, JSON reports | [models.md](models.md#variants), [models.md](models.md#the-report) |
| Checking a model at both ends of the range of each size, with `check --ends` | [models.md](models.md#the-ends-of-the-ranges) |
| Many holes in one cut, a honeycomb, a grille | [recipes.md](recipes.md#many-holes-at-once) |
| Slots, round parts, a bevel on one end, a countersunk screw hole, exact sizes | [recipes.md](recipes.md) |
| Comparing exported parts with the numbers of the request, without a program | [facts.md](facts.md) |
| Comparing a new version of a part with an STL file of the old one | [start.md](start.md#a-new-version-of-an-old-part) |
| Measuring a bend, a thread or a groove, or a curved surface against a formula | [recipes.md](recipes.md#measure-along-a-bend), [recipes.md](recipes.md#compare-a-curved-surface-with-its-true-shape) |
| Overhangs, bridges, edges in the air | [recipes.md](recipes.md#is-this-overhang-fine) |
| Warping: a large flat part whose corners lift off the bed | [recipes.md](recipes.md#a-large-flat-part-whose-corners-lift) |
| A holder for something round on a rod: a spool, a roll, a reel, a wheel | [recipes.md](recipes.md#something-round-on-a-rod) |
| Tests, and sizes that have to be refused | [models.md](models.md#test) |
| Hinges, chains and gears that print in place, linked in one piece, also as separate files | [models.md](models.md#parts-that-print-linked-in-one-piece) |
| Fits, holes and the bed of the person's own printer | [printers.md](printers.md) |
| A part larger than the bed, in pieces | [models.md](models.md#parts-larger-than-the-bed), `models/channel/` |
| Anything that turns, folds or slides: hinges, cranks, drawers, knobs, lids that swing. Describe how it moves, since parts that fit in the model can still jam | [models.md](models.md#parts-that-move), `models/crank/` |
| Outlines with arcs, holes, offsets, rounded corners, patterns | [drawings.md](drawings.md) |
| Rounded and beveled edges, also where two shapes meet, with a radius for each edge, or the largest that fits | [features.md](features.md#edges) |
| Hollow parts, shells, wall thickness | [features.md](features.md#walls), where those fail [fields.md](fields.md#walls-that-the-exact-way-refuses) |
| Lofts, sweeps along a path, twist, taper | [features.md](features.md#sweeps) |
| Screws and threads | [features.md](features.md#screws) |
| Frames, trusses, round bars between points | [features.md](features.md#frames-and-trusses) |
| Springs, bent handles, ducts and pipes with branches | [features.md](features.md#springs-handles-and-pipes-to-copy) to copy from, `models/duct/` |
| A dome or a domed top, on a round part or on any other | [recipes.md](recipes.md#a-domed-top), a dome of another shape [freeform.md](freeform.md#rings-and-tips) |
| Smooth surfaces through points, outlines or curves: grips, mice, dishes, lampshades, caps | [freeform.md](freeform.md), `models/handle/` |
| Lattices, infill inside a wall, smooth joins between solids (`blend`), also where a rounding does not fit | [fields.md](fields.md) |
| Sizes, walls, gaps and distances in numbers, picking faces and edges, repair, scans, colors | [inspect.md](inspect.md) |
| Find holes, slots, pockets, bosses and rounds with their sizes, also in an STL or 3MF file | [inspect.md](inspect.md#features-of-a-part) |
| Change one thing in a finished part, also in an STL or 3MF file: another hole size, a hole or boss moved, a wall moved, a round or chamfer changed or taken away | [inspect.md](inspect.md#change-a-finished-part) |
| Letters, numbers and signs | [text.md](text.md), `models/nameplate/` |
| Letters, grips, textures and pictures on curved faces, also all around a vase | [surface-detail.md](surface-detail.md), `models/vase/` |
| Two or more colors in one part | [models.md](models.md#several-filaments), `models/nameplate/` with `lettering=inlaid` |
| A box with a lid on a hinge: deep, with the lid printed beside it, or flat and in one piece | [joints.md](joints.md#box_hinge), `models/batterybox/`, `models/cardbox/` |
| Hinges, also between the flat bars of a clamp, snap fits, latches for lids that open often, slides, ball joints, lids with threads, and pockets for nuts, inserts and bearings | [joints.md](joints.md) |
| Gears, racks and worms, mates that place parts, and movements in a test | [mechanisms.md](mechanisms.md) |
| Step drives, also known as Geneva drives, which turn a wheel by even steps | [mechanisms.md](mechanisms.md#step-drives) |
| Whole parts to copy from | `models/ladder/`, `models/starter/`, `models/crank/`, `models/cardbox/`, `models/batterybox/`, `models/handle/`, `models/vase/`, `examples/bassinet/` |
| Logos and parts from SVG, DXF, STL, OBJ or 3MF files | [README](../README.md#print) |
| A model from a scan app or a 3D generator, as a GLB file | [inspect.md](inspect.md#models-from-scan-apps-and-3d-generators) |
| Pictures: other sides, cuts, zoom, marks | [pictures.md](pictures.md) |
| The files that `export` writes | [printing.md](printing.md#the-files) |
| A STEP file for a CAD program, with `export --step` | [step.md](step.md) |
| A motor, bearing or sensor from its STEP file: sizes, holes and shafts, with `step` | [step.md](step.md) |
| Updating a part in an existing OrcaSlicer project | [orcaslicer.md](orcaslicer.md) |
| How far to trust a result, and whether something works at all | [kernel.md](kernel.md), [parity.md](parity.md) |
