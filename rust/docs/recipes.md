# Recipes

35 things that parts often need, each with a short program that is complete. Copy the one that comes closest, and change it.
If you have not made a part yet, begin with [quick.md](quick.md).

Save a program under the name of its part, and run it:

```sh
bloodcad check tray.bcad
bloodcad export tray.bcad
```

`bloodcad calls shell` shows what a call takes, here for `shell`.
The numbers for screws and magnets are the usual ones: measure yours first.
A program with `input file`, `font` or `logo` reads a file that lies beside it. Put yours there, and its name into the program.

- **Boxes and lids:** [a tray with round corners](#a-tray-with-round-corners), [a round box with a lid](#a-round-box-with-a-lid), [a lid that clicks](#a-lid-that-clicks), [a lid that screws on](#a-lid-that-screws-on)
- **Screws, nuts and magnets:** [a hole for a flat head screw](#a-hole-for-a-flat-head-screw), [a hole for a cap screw](#a-hole-for-a-cap-screw), [pockets for a magnet and a nut](#pockets-for-a-magnet-and-a-nut), [a bolt and a nut](#a-bolt-and-a-nut), [hang it on a screw](#hang-it-on-a-screw), [a plate for a motor](#a-plate-for-a-motor)
- **Many of the same:** [rows of holes](#rows-of-holes), [holes in a circle](#holes-in-a-circle), [a honeycomb](#a-honeycomb), [a left and a right one](#a-left-and-a-right-one)
- **Round and bent shapes:** [turned from half of a section](#turned-from-half-of-a-section), [a round at the top, a bevel at the foot](#a-round-at-the-top-a-bevel-at-the-foot), [from square to round](#from-square-to-round), [a bent tube](#a-bent-tube), [a spring](#a-spring)
- **Strong, light, and easy to print:** [a bracket with a round inside](#a-bracket-with-a-round-inside), [a large hole from the side](#a-large-hole-from-the-side), [a slot below a bridge](#a-slot-below-a-bridge), [a light panel](#a-light-panel), [a limit for weight and size](#a-limit-for-weight-and-size), [longer than the bed](#longer-than-the-bed)
- **Letters, pictures and colors:** [a sign](#a-sign), [letters around a cup](#letters-around-a-cup), [a picture from an SVG file](#a-picture-from-an-svg-file), [two colors](#two-colors)
- **Parts that go together:** [a rail and a slide](#a-rail-and-a-slide), [a hinge with a pin](#a-hinge-with-a-pin), [two gears](#two-gears)
- **More from one file:** [two kinds of one part](#two-kinds-of-one-part), [a knob with a grip](#a-knob-with-a-grip), [change a part from a file](#change-a-part-from-a-file)

## Boxes and lids

### A tray with round corners

`shell` hollows a block out and leaves the wall, and since the round at the foot is larger than the wall, the inside gets one too.

```bcad tray.bcad
//! An open box that is round inside and outside

/// Along x
input width: Length = 80mm in 40mm..=200mm
/// Thickness of the walls and the floor
input wall: Length = 2mm in 1.2mm..=2.2mm

fn build() -> Result<Design> {
    let block = rounded_rectangle(width, height: 50mm, radius: 10mm)?.extrude(25mm)?
    // the round at the foot is larger than the wall, so that the inside gets one too
    let block = block.fillet(edges().beside(faces().facing(-Z)), radius: 2.5mm)?
    let tray = block.shell(open: faces().facing(Z), wall)?
    design(parts: [part("tray", tray)?])
}
```

### A round box with a lid

Two cups fit over each other, and `fit_of` proves that the room between them is right for the fit that you ask for.

```bcad lid.bcad
//! A round box with a lid that goes over it

/// Outside, across the box
input across: Length = 50mm in 20mm..=150mm
/// How tight the lid sits
input fit: Fit = .Sliding

let wall = 2mm
let height = 30mm

fn build() -> Result<Design> {
    let outer = across / 2
    let box = cup(outer, height)?
    // the lid is a cup too, wider by the wall and the gap, and turned over
    let cap = cup(outer: outer + printer.gap(fit) + wall, height: 12mm)?
    let cap = cap.moved(turn(180deg, around: X))?.moved((0mm, 0mm, height + wall))?

    let box = part("box", box)?
    let lid = part("lid", cap, print: turn(180deg, around: X))?
    design(parts: [box, lid], fits: [fit_of(box, lid, fit, pulled: Z * 1mm)?, rests_on(lid, box)?])
}

/// A cylinder with a floor, open at the top
fn cup(outer: Length, height: Length) -> Result<Solid> {
    let room = cylinder(radius: outer - wall, height, at: (0mm, 0mm, wall))?
    cylinder(radius: outer, height, at: (0mm, 0mm, 0mm))?.cut(room)
}
```

### A lid that clicks

Two arms bend inward and their hooks jump into windows in the walls; **no check tells whether an arm bends far enough or breaks**, so print it and try.

```bcad snap.bcad
//! A box with a cover whose two arms click into windows

/// Along x
input width: Length = 50mm in 30mm..=120mm

let wall = 2mm
let height = 30mm
/// Between the cover and the box
let gap = 0.3mm

fn build() -> Result<Design> {
    let block = box(width, depth: 30mm, height, center: (0mm, 0mm, height / 2))?
    let body = block.shell(open: faces().facing(Z), wall)?
    // one cutter goes through both walls
    let window = box(width: width + 2mm, depth: 8mm + 2 * gap, height: 5mm, center: (0mm, 0mm, 12.5mm))?
    let body = body.cut(window)?

    // an arm from the side. Its hook is slanted below, to slide in, and flat on top, to hold
    let inner = width / 2 - wall - gap
    let side = [
        (inner - 1.6mm, height + 1mm),
        (inner - 1.6mm, 10mm),
        (inner, 11mm),
        (inner + 1mm, 13mm),
        (inner + 1mm, 15mm - gap),
        (inner, 15mm - gap),
        (inner, height + 1mm),
    ]
    let arm = polygon(side)?.extrude(8mm, on: FRONT.moved((0mm, 4mm, 0mm))?)?
    let plate = box(width, depth: 30mm, height: wall, center: (0mm, 0mm, height + gap + wall / 2))?
    let cover = plate.join_all([arm, arm.moved(turn(180deg, around: Z))?])?

    let body = part("body", body)?
    let cover = part("cover", cover, print: turn(180deg, around: X))?
    design(parts: [body, cover], fits: [clearance(body, cover, gap)?])
}
```

### A lid that screws on

A ridge on the neck and one in the lid run in each other's gaps, and `most_reach` accepts that each ridge hangs out a little.

```bcad jar.bcad
//! A jar with a lid that screws on

/// Across the inside of the neck
input across: Length = 40mm in 25mm..=80mm

/// Of the jar, up to its rim
let height = 50mm
let wall = 2.4mm
/// From one turn of the thread to the next
let pitch = 4mm

fn build() -> Result<Design> {
    let neck = across / 2 + wall
    let jar = cup(outer: neck, height)?.join(ridge(neck, inward: false)?)?

    // the lid is wider by the ridge and half a millimeter. It hangs over the jar with 0.4 mm of air above the rim
    let inner = neck + 2mm
    let lid = cup(outer: inner + wall, height: 14mm)?.moved(turn(180deg, around: X))?
    let lid = lid.moved((0mm, 0mm, height + wall + 0.4mm))?
    // half a turn further, so that its ridge lies in the middle between two turns of the other one
    let lid = lid.join(ridge(inner, inward: true)?.moved(turn(180deg, around: Z))?)?

    let jar = part("jar", jar, most_reach: 1.6mm)?
    let lid = part("lid", lid, most_reach: 1.6mm, print: turn(180deg, around: X))?
    design(parts: [jar, lid], fits: [clearance(jar, lid, 0.4mm)?])
}

/// A cylinder with a floor, open at the top
fn cup(outer: Length, height: Length) -> Result<Solid> {
    let room = cylinder(radius: outer - wall, height, at: (0mm, 0mm, wall))?
    cylinder(radius: outer, height, at: (0mm, 0mm, 0mm))?.cut(room)
}

/// One and a half turns of the thread, 1.5 mm high, on a round wall
fn ridge(wall: Length, inward: Bool) -> Result<Solid> {
    let turns = thread_ridge(radius: wall, pitch, height: 1.5 * pitch, depth: 1.5mm, half_width: 1.3mm, crest: 0.4mm, inward)?
    turns.moved((0mm, 0mm, height - 9mm))
}
```

## Screws, nuts and magnets

### A hole for a flat head screw

`drill` starts at `at` and goes the way of `way`, all the way through when it gets no `depth`, and `head` makes the cone.

```bcad countersink.bcad
//! A plate with a hole for a flat head screw of 4 mm

/// Thickness of the plate
input thick: Length = 5mm in 3mm..=20mm

fn build() -> Result<Design> {
    let plate = box(width: 30mm, depth: 30mm, height: thick, center: (0mm, 0mm, thick / 2))?
    let hole = printer.hole(4.3mm) / 2
    let plate = plate.drill(at: (0mm, 0mm, thick), way: -Z, radius: hole, head: .Countersink(4.2mm, 90deg))?
    design(parts: [part("plate", plate)?])
}
```

### A hole for a cap screw

`.Counterbore` makes room for the whole head.

```bcad capscrew.bcad
//! A block with a hole for a cap screw, whose head goes in

/// Height of the block
input height: Length = 20mm in 10mm..=60mm

fn build() -> Result<Design> {
    let block = box(width: 24mm, depth: 24mm, height, center: (0mm, 0mm, height / 2))?
    // an M4 screw, whose head is 7 mm wide and 4 mm high
    let hole = printer.hole(4.3mm) / 2
    let head = printer.hole(7.4mm) / 2
    let block = block.drill(at: (0mm, 0mm, height), way: -Z, radius: hole, head: .Counterbore(radius: head, depth: 4.4mm))?
    design(parts: [part("block", block)?])
}
```

### Pockets for a magnet and a nut

`drill` with a `depth` makes a round pocket, and `pocket` presses any drawing into a face.

```bcad magnet.bcad
//! A plate with a pocket for a round magnet and one for a nut

/// Across the magnet
input magnet: Length = 8mm in 4mm..=20mm

let thick = 8mm

fn build() -> Result<Design> {
    let plate = box(width: 60mm, depth: 30mm, height: thick, center: (0mm, 0mm, thick / 2))?
    // 0.2 mm deeper than the magnet is high, which is 3 mm
    let room = printer.hole(magnet) / 2 + printer.gap(.Snug)
    let plate = plate.drill(at: (-15mm, 0mm, thick), way: -Z, radius: room, depth: 3.2mm)?

    // an M4 nut is 7 mm wide between its flat sides and 3.2 mm high, and its screw comes from below
    let nut = regular(sides: 6, across: 7mm + 2 * printer.gap(.Snug))?.moved((15mm, 0mm))?
    let plate = plate.pocket(faces().facing(Z).on_plane(GROUND.moved((0mm, 0mm, thick))?), nut, depth: 3.4mm)?
    let plate = plate.drill(at: (15mm, 0mm, 0mm), way: Z, radius: printer.hole(4.3mm) / 2)?
    design(parts: [part("plate", plate)?])
}
```

### A bolt and a nut

`threaded_rod` and `thread_cutter` take the same sizes, so the nut fits on the bolt.

```bcad bolt.bcad
//! A bolt with a six-sided head, and its nut

/// Of the thread
input length: Length = 20mm in 10mm..=60mm

let across = 12mm
let pitch = 1.75mm
/// Between the bolt and the nut on each side. The flanks of the thread lean, so half of it is left between them
let room = 0.4mm

fn build() -> Result<Design> {
    let hexagon = regular(sides: 6, across: 19mm)?
    // the thread begins 1 mm inside of the head
    let rod = threaded_rod(diameter: across, pitch, length: length + 1mm, clearance: room)?.moved((0mm, 0mm, 6mm))?
    let bolt = hexagon.extrude(7mm)?.join(rod)?

    // the same sizes as the rod, so that both fit
    let hole = thread_cutter(diameter: across, pitch, length: 10mm, clearance: room)?
    let nut = hexagon.extrude(10mm)?.cut(hole)?
    // four turns along the thread, where the nut fits
    let nut = nut.moved(Z * (6mm + 4 * pitch))?
    let bolt = part("bolt", bolt, most_overhang: 22mm * length)?
    let nut = part("nut", nut, most_reach: 1mm)?
    design(parts: [bolt, nut], fits: [clearance(bolt, nut, room / 2, within: 0.03mm)?])
}
```

### Hang it on a screw

The head of the screw goes in at the round opening, and the slot above holds it.

```bcad keyhole.bcad
//! A plate that hangs on the head of a screw

/// Across the head of the screw
input head: Length = 8mm in 6mm..=12mm

fn build() -> Result<Design> {
    let opening = circle(radius: head / 2 + 0.5mm)?
    let slot = rounded_rectangle(width: 4.5mm, height: head + 12mm, radius: 2.2mm, at: (0mm, head / 2 + 3mm))?
    let keyhole = opening.join(slot)?
    let plate = rounded_rectangle(width: 40mm, height: 60mm, radius: 4mm)?.cut(keyhole)?
    design(parts: [part("plate", plate.extrude(3mm)?)?])
}
```

### A plate for a motor

The plate finds the screw holes in the STEP file of the motor, so you copy no numbers from a drawing.

```bcad motor.bcad
//! A plate for a motor, whose holes come from the STEP file of its maker

/// The motor, from a file beside the model
input file: File = "motor.step"
/// Thickness of the plate
input thick: Length = 4mm in 3mm..=10mm

fn build() -> Result<Design> {
    let motor = file.read_step()?.body("motor")?.solid()?
    // the screw holes of the motor are 2.5 mm wide, for screws of 3 mm
    let holes = motor.find_features(features().holes().with_radius(1.25mm))?
    let screws = for hole in holes { circle(radius: printer.hole(3.2mm) / 2, at: (hole.at().x, hole.at().y))? }
    // the ring around the shaft is 22 mm wide
    let ring = circle(radius: 11mm + 0.3mm)?
    let plate = rounded_rectangle(width: 50mm, height: 50mm, radius: 4mm)?.with_holes([screws, [ring]].flat())?
    design(parts: [part("plate", plate.extrude(thick)?)?])
}
```

## Many of the same

### Rows of holes

Put all holes into one drawing and make it solid once.

```bcad perforated.bcad
//! A plate with rows of holes

/// How many holes stand side by side
input columns: Int = 7 in 1..=20
/// How many rows there are
input rows: Int = 4 in 1..=20

/// From the middle of one hole to the next
let pitch = 10mm

fn build() -> Result<Design> {
    let holes = for i in 0..columns {
        for j in 0..rows { circle(radius: 2.5mm, at: ((i + 0.5) * pitch, (j + 0.5) * pitch))? }
    }
    let (width, height) = (columns * pitch, rows * pitch)
    let outline = rounded_rectangle(width, height, radius: 3mm, at: (width / 2, height / 2))?
    let plate = outline.with_holes(holes.flat())?.extrude(3mm)?
    design(parts: [part("plate", plate)?])
}
```

### Holes in a circle

`polar` gives a point by its distance from the middle and its angle.

```bcad flange.bcad
//! A round flange with screw holes in a circle

/// How many screws hold it
input screws: Int = 6 in 2..=12

fn build() -> Result<Design> {
    let holes = for i in 0..screws { circle(radius: printer.hole(5mm) / 2, at: polar(radius: 25mm, angle: 360deg * i / screws))? }
    let ring = circle(radius: 32mm)?.with_holes(holes)?.cut(circle(radius: 12mm)?)?
    design(parts: [part("flange", ring.extrude(5mm)?)?])
}
```

### A honeycomb

Every second row moves by half a step, and `.turned(90deg)` puts a corner of each hole on top.

```bcad honeycomb.bcad
//! A grille with holes that have six sides

/// How many holes stand side by side
input columns: Int = 6 in 2..=20
/// How many rows there are
input rows: Int = 5 in 2..=20

/// From one flat side of a hole to the other
let hole = 8mm
/// From the middle of a hole to that of the next
let step = hole + 1.6mm

fn build() -> Result<Design> {
    // `regular` stands on a flat side, so a quarter turn puts a corner up
    let one = regular(sides: 6, across: hole)?.turned(90deg)?
    let holes = for j in 0..rows {
        // every second row is half a step further
        for i in 0..columns { one.moved(((i + 0.5 * (j % 2)) * step, j * step * cos(30deg)))? }
    }
    let width = (columns + 0.5) * step + 6mm
    let height = (rows - 1) * step * cos(30deg) + hole + 10mm
    let middle = ((columns - 0.5) * step / 2, (rows - 1) * step * cos(30deg) / 2)
    let grille = rectangle(width, height, at: middle)?.with_holes(holes.flat())?
    design(parts: [part("grille", grille.extrude(3mm)?)?])
}
```

### A left and a right one

`mirror` turns the finished part into its mirror image, with everything that is in it.

```bcad pair.bcad
//! Two feet, one for the left and one for the right side

/// Along the foot
input length: Length = 60mm in 40mm..=120mm

fn build() -> Result<Design> {
    let outline = polygon([(5mm, 0mm), (length, 0mm), (length, 8mm), (13mm, 8mm), (5mm, 25mm)])?
    let right = outline.extrude(15mm)?.drill(at: (length - 8mm, 8mm, 7.5mm), way: -Y, radius: 2.1mm)?
    let left = right.moved(mirror(through: SIDE))?
    design(parts: [part("left", left)?, part("right", right)?])
}
```

## Round and bent shapes

### Turned from half of a section

Draw the right half of the section with `path`, and `revolve` turns it around the axis.

```bcad sleeve.bcad
//! A knob turned from half of its section, with a hole for a shaft

/// Of the shaft
input shaft: Length = 6mm in 3mm..=10mm

fn build() -> Result<Design> {
    let hole = printer.hole(shaft) / 2
    // x is the distance from the axis, and y the height
    let half = path(from: (hole, 0mm))?
        .line(to: (12mm, 0mm))?
        .line(to: (12mm, 4mm))?
        .arc(through: (10mm, 9mm), to: (12mm, 14mm))?
        .line(to: (12mm, 18mm))?
        .line(to: (hole, 18mm))?
        .close()?
    design(parts: [part("knob", half.revolve(around: Z, on: FRONT)?)?])
}
```

### A round at the top, a bevel at the foot

Pick the edges by the face that they lie beside, and the bevel at the foot prints without supports.

```bcad oneend.bcad
//! A disk with a round at its top and a bevel at its foot

/// Of the round
input round: Length = 3mm in 1mm..=6mm

fn build() -> Result<Design> {
    let disk = cylinder(radius: 18mm, height: 14mm, at: (0mm, 0mm, 0mm))?
    let disk = disk.fillet(edges().beside(faces().facing(Z)), radius: round)?
    let disk = disk.chamfer(edges().beside(faces().facing(-Z)), size: 1mm)?
    design(parts: [part("disk", disk)?])
}
```

### From square to round

`loft` joins a drawing at the bottom with another one at the top.

```bcad adapter.bcad
//! A funnel that goes from a square opening to a round one

/// Across the round opening
input across: Length = 20mm in 10mm..=30mm

let height = 40mm

fn build() -> Result<Design> {
    let outside = funnel(grow: 2mm, from: 0mm, to: height)?
    design(parts: [part("funnel", outside.cut(funnel(grow: 0mm, from: 0mm, to: height)?)?)?])
}

/// The shape between the square and the round opening, larger on every side by `grow`
fn funnel(grow: Length, from: Length, to: Length) -> Result<Solid> {
    let square = rounded_rectangle(width: 40mm + 2 * grow, height: 40mm + 2 * grow, radius: 4mm + grow)?
    let round = circle(radius: across / 2 + grow)?
    loft([section(square, on: level(from)?), section(round, on: level(to)?)])
}

/// The level plane at a height
fn level(z: Length) -> Result<Plane> { plane(at: (0mm, 0mm, z), facing: Z) }
```

### A bent tube

`sweep` takes a drawing along a path, and `supports` asks the slicer to hold up what hangs over.

```bcad hose.bcad
//! A bent tube with an open end on each side

/// Inside, across the tube
input bore: Length = 16mm in 6mm..=30mm

fn build() -> Result<Design> {
    let path = wire_bent([(0mm, 0mm, 0mm), (0mm, 0mm, 50mm), (60mm, 0mm, 50mm)], radius: 30mm)?
    let tube = circle(radius: bore / 2 + 2mm)?.with_holes([circle(radius: bore / 2)?])?.sweep(path)?
    design(parts: [part("tube", tube, supports: .Everywhere)?])
}
```

### A spring

`compression_spring` makes the shape, but no check knows how strong it pushes.

```bcad spring.bcad
//! A spring that can be pressed together

/// Without a load
input height: Length = 40mm in 25mm..=60mm

fn build() -> Result<Design> {
    let spring = compression_spring(wire: 2.4mm, coil: 20mm, turns: 6, rise: .Length(height), ends: .ClosedGround)?
    ensure(spring.free_length() > 1.3 * spring.solid_length(), "the spring has hardly any way to go")?
    design(parts: [part("spring", spring.solid()?, supports: .Everywhere)?])
}
```

## Strong, light, and easy to print

### A bracket with a round inside

Name two shapes before you join them, and `named_edges` finds the edge where they meet at every size.

```bcad shelfbracket.bcad
//! A bracket with a wall on a plate, and a round where they meet

/// Along the wall
input width: Length = 60mm in 30mm..=200mm

fn build() -> Result<Design> {
    let plate = box(width, depth: 40mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?.named("plate")?
    // it begins 1 mm inside of the plate, so that both become one body
    let wall = box(width, depth: 5mm, height: 36mm, center: (0mm, 17.5mm, 22mm))?.named("wall")?
    let bracket = plate.join(wall)?
    let foot = bracket.named_edges("wall".side(0, of: 4), "plate".end())?
    let bracket = bracket.fillet(foot, radius: 8mm)?
    design(parts: [part("bracket", bracket, print: turn(90deg, around: Y))?])
}
```

### A large hole from the side

A round hole gets a roof of 45 degrees, so that nothing hangs over far enough to need supports.

```bcad teardrop.bcad
//! A block with a large hole from the side that prints without supports

/// Across the hole
input hole: Length = 14mm in 8mm..=40mm

fn build() -> Result<Design> {
    let radius = hole / 2
    // a square on its corner, whose upper sides leave the circle at 45 degrees
    let half = radius * sin(45deg)
    let roof = polygon([(0mm, 0mm), (half, half), (0mm, 2 * half), (-half, half)])?
    let outline = rectangle(width: hole + 16mm, height: hole + 20mm)?
    let block = outline.cut(circle(radius)?.join(roof)?)?
    // seen from the front, with the y of the drawing going up
    design(parts: [part("block", block.extrude(20mm, on: FRONT)?)?])
}
```

### A slot below a bridge

A flat roof between two walls prints without supports when it is short, and `most_reach` says that you know about it.

```bcad bridge.bcad
//! A rail with a slot below it, whose roof is a short bridge

/// Between both walls of the slot
input slot: Length = 12mm in 5mm..=20mm

fn build() -> Result<Design> {
    let rail = box(width: slot + 16mm, depth: 60mm, height: 20mm, center: (0mm, 0mm, 10mm))?
    let room = box(width: slot, depth: 62mm, height: 24mm, center: (0mm, 0mm, 0mm))?
    // the roof reaches half of the slot from each wall
    design(parts: [part("rail", rail.cut(room)?, most_reach: slot / 2 + 0.1mm)?])
}
```

### A light panel

`infilled` puts a lattice into a block, and the check warns about the closed hollows, since no support gets out of them.

```bcad panel.bcad
//! A light panel: a lattice between two closed skins

/// Along x
input width: Length = 40mm in 20mm..=60mm

fn build() -> Result<Design> {
    let block = box(width, depth: 30mm, height: 15mm, center: (0mm, 0mm, 7.5mm))?
    let light = block.infilled(lattice(.Gyroid, period: 8mm, wall: 1mm)?, wall: 1.2mm, cell: 0.4mm)?
    design(parts: [part("panel", light)?])
}
```

```sh
bloodcad check panel.bcad
```

```text
..
holds hollows:panel: 2 (should be at most 0) warning: sealed, so nobody sees them and no support can leave. ..
..
```

### A limit for weight and size

`mass_at_most` and `fits_in` hold no matter which size somebody asks for, and `ensure` refuses sizes that make no sense.

```bcad light.bcad
//! A tray that has to fit into a drawer and to weigh little

/// Along x
input width: Length = 80mm in 40mm..=150mm
/// Of the walls
input height: Length = 20mm in 10mm..=45mm

fn build() -> Result<Design> {
    ensure(width <= 6 * height, "a tray that is so long needs higher walls")?
    let block = box(width, depth: 60mm, height, center: (0mm, 0mm, height / 2))?
    let tray = part("tray", block.shell(open: faces().facing(Z), wall: 1.6mm)?)?
    let light = mass_at_most(tray, 60g, density: 1.24g/cm3)?
    design(parts: [tray], requirements: [light, fits_in(tray, (160mm, 70mm, 45mm))?])
}
```

### Longer than the bed

`split` cuts a part into pieces that fit on your printer, with holes for pins that hold them together.

```bcad longrail.bcad
//! A rail that is longer than the bed, in pieces with pins

/// The whole rail
input length: Length = 600mm in 100mm..=1200mm

fn build() -> Result<Design> {
    let rail = box(width: length, depth: 40mm, height: 20mm, center: (0mm, 0mm, 10mm))?
    let joint: Joint = .Pins(diameter: 6mm, depth: 12mm, count: 2)
    let pieces = printer.pieces_for(length, joint)?
    let seams = rail.seams(along: X, pieces, joint)?
    design(parts: [split("rail", rail, seams)?])
}
```

## Letters, pictures and colors

### A sign

`draw` turns a text into a drawing, and the plate gets as wide as the words.

```bcad nameplate.bcad
//! A plate with a raised text on it and an engraved one below

/// The raised text
input text: Text = "Workshop" in 1..=16
/// For the letters. Copy a font file beside the model
input font: Font = "letters.ttf"

let thick = 3mm

fn build() -> Result<Design> {
    let words = font.draw(text, size: 14mm)?.centered()?.moved((0mm, 6mm))?
    let small = font.draw("No 7", size: 9mm)?.centered()?.moved((0mm, -8mm))?
    let plate = rounded_rectangle(width: words.bounds().width + 12mm, height: 36mm, radius: 4mm)?.extrude(thick)?
    // raised letters begin inside of the plate, and engraved ones end outside of it
    let plate = plate.join(words.extrude(1.8mm, on: level(thick - 1mm)?)?)?
    let plate = plate.cut(small.extrude(1.8mm, on: level(thick - 0.8mm)?)?)?
    design(parts: [part("plate", plate)?])
}

/// The level plane at a height
fn level(z: Length) -> Result<Plane> { plane(at: (0mm, 0mm, z), facing: Z) }
```

### Letters around a cup

`skin_at` finds a place on the wall, and `raised` bends the letters around it.

```bcad roundtext.bcad
//! A cup with a text around its wall

/// On the cup
input text: Text = "TEA" in 1..=6
/// For the letters. Copy a font file beside the model
input font: Font = "letters.ttf"

fn build() -> Result<Design> {
    let cup = cylinder(radius: 35mm, height: 60mm, at: (0mm, 0mm, 0mm))?
    let cup = cup.cut(cylinder(radius: 32mm, height: 60mm, at: (0mm, 0mm, 3mm))?)?
    // a place on the front of the cup, where the letters stand upright
    let front = cup.skin_at(at: (0mm, -35mm, 30mm), up: Z)?
    let cup = cup.raised(font.draw(text, size: 16mm)?.centered()?, on: front, height: 0.6mm)?
    design(parts: [part("cup", cup)?])
}
```

### A picture from an SVG file

`read_svg` reads the drawing, and `scaled` makes it as large as the part allows.

```svg logo.svg
<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40">
  <path d="M5 35 L20 8 L30 26 L36 16 L55 35 Z"/>
  <circle cx="46" cy="9" r="5"/>
</svg>
```

```bcad logo.bcad
//! A coaster with a drawing from an SVG file pressed into it

/// The drawing, from a file beside the model
input logo: File = "logo.svg"
/// Across the coaster
input across: Length = 90mm in 50mm..=150mm

fn build() -> Result<Design> {
    let drawing = logo.read_svg()?.drawing()?.centered()?
    // as large as it can be with 10 mm of space around it
    let size = drawing.bounds()
    let drawing = drawing.scaled((across - 20mm) / hypot(size.width, size.height))?
    let coaster = cylinder(radius: across / 2, height: 4mm, at: (0mm, 0mm, 0mm))?
    let coaster = coaster.cut(drawing.extrude(2mm, on: GROUND.moved((0mm, 0mm, 3mm))?)?)?
    design(parts: [part("coaster", coaster)?])
}
```

### Two colors

`inlaid` gives the button with a pocket and the star that fills it, and each one gets its own filament.

```bcad twocolors.bcad
//! A button with a star of a second color, flush with its face

/// Across the button
input across: Length = 30mm in 20mm..=80mm

fn build() -> Result<Design> {
    let points = for i in 0..10 { polar(radius: across * if i % 2 == 0 { 0.4 } else { 0.17 }, angle: 90deg + 36deg * i) }
    let button = cylinder(radius: across / 2, height: 4mm, at: (0mm, 0mm, 0mm))?
    let top = button.skin_at(at: (0mm, 0mm, 4mm), up: Y)?
    let both = button.inlaid(polygon(points)?, on: top, depth: 0.8mm)?
    let white = filament(slot: 1, name: "white", color: rgb(240, 240, 240))?
    let red = filament(slot: 2, name: "red", color: rgb(200, 30, 30))?
    let button = part_of_bodies("button", [body("base", both.body, white)?, body("star", both.inlay, red)?])?
    design(parts: [button])
}
```

## Parts that go together

### A rail and a slide

Draw the rail once, and the slot is the same drawing, larger by the gap on every side.

```bcad dovetail.bcad
//! A holder that slides onto a rail from the end

/// Along the rail
input length: Length = 40mm in 20mm..=100mm

fn build() -> Result<Design> {
    let gap = printer.gap(.Sliding)
    let tail = polygon([(-6mm, 3mm), (6mm, 3mm), (10mm, 9mm), (-10mm, 9mm)])?.drawing()
    let ground = box(width: 50mm, depth: length, height: 4mm, center: (0mm, 0mm, 2mm))?
    let rail = ground.join(along(tail, by: length)?)?
    // the slot is larger by the gap on every side, and sticks out at both ends
    let block = box(width: 50mm, depth: length, height: 10mm, center: (0mm, 0mm, 9mm + gap))?
    let holder = block.cut(along(tail.offset(gap)?, by: length + 2mm)?)?

    let rail = part("rail", rail)?
    let holder = part("holder", holder, print: turn(180deg, around: X))?
    design(parts: [rail, holder], fits: [clearance(rail, holder, .Sliding)?])
}

/// A drawing seen from the front, as a bar along y around the middle
fn along(drawing: Drawing, by: Length) -> Result<Solid> {
    drawing.extrude(by, on: FRONT.moved((0mm, by / 2, 0mm))?)
}
```

### A hinge with a pin

Knuckles of the two leaves take turns along the pin; the checks prove the gaps in the position that you modeled, and not that the hinge turns.

```bcad hinge.bcad
//! A hinge of two leaves with a loose pin

/// Along the axis
input length: Length = 50mm in 30mm..=120mm

/// From the axis to the outside of the barrel
let barrel = 5mm
/// Of the pin
let pin = 2mm
/// Between two knuckles
let gap = 0.4mm

fn build() -> Result<Design> {
    let left = leaf([0, 2], way: -1)?
    let right = leaf([1], way: 1)?
    // the pin has a head, and goes through all knuckles
    let head = cylinder_along(from: (0mm, -3mm, barrel), to: (0mm, -gap, barrel), radius: 4mm)?
    let pin = cylinder_along(from: (0mm, -1mm, barrel), to: (0mm, length + 1mm, barrel), radius: pin)?.join(head)?

    let left = part("left", left)?
    let right = part("right", right)?
    let pin = part("pin", pin, print: turn(90deg, around: X), brim: .Width(5mm))?
    let fits = [clearance(left, pin, .Loose)?, clearance(right, pin, .Loose)?, clearance(left, right, gap)?]
    design(parts: [left, right, pin], fits)
}

/// A plate to one side of the axis, with some of the three knuckles
fn leaf(knuckles: List<Int>, way: Int) -> Result<Solid> {
    let plate = box(width: 20mm, depth: length, height: 3mm, center: (way * (barrel + 11mm), length / 2, 1.5mm))?
    let each = (length - 2 * gap) / 3
    let knuckles = for i in knuckles {
        let start = i * (each + gap)
        // eight sides in place of a circle, so that it lies flat and nothing hangs over
        let round = regular(sides: 8, across: 2 * barrel, at: (0mm, barrel))?
            .extrude(each, on: FRONT.moved((0mm, start + each, 0mm))?)?
        // from the axis into the plate
        round.join(box(width: 8mm, depth: each, height: 3mm, center: (way * 4mm, start + each / 2, 1.5mm))?)?
    }
    let hole = cylinder_along(from: (0mm, -1mm, barrel), to: (0mm, length + 1mm, barrel), radius: pin + printer.gap(.Loose))?
    plate.join_all(knuckles)?.cut(hole)
}
```

### Two gears

`mate` makes the second gear for the first one, and `mesh` tells how far apart they go.

```bcad gears.bcad
//! Two gears that turn on the pins of a plate

/// Of the larger gear
input teeth: Int = 30 in 20..=60

let bore = 6mm

fn build() -> Result<Design> {
    let small = gear(teeth: 18, module: 2mm, backlash: 0.2mm, thickness: 6mm, bore)?
    let large = small.mate(teeth, bore)?
    // this proves that both turn, and tells where the second one goes
    let mesh = small.mesh(large)?
    let far = mesh.center_distance
    let up: Point3 = (0mm, 0mm, 3mm)

    let pins = for x in [0mm, far] { cylinder(radius: bore / 2 - printer.gap(.Loose), height: 10mm, at: (x, 0mm, 0mm))? }
    let plate = box(width: far + 16mm, depth: 16mm, height: 3mm, center: (far / 2, 0mm, 1.5mm))?.join_all(pins)?
    let plate = part("plate", plate)?
    let small = part("small", small.solid().moved(up)?)?
    let large = part("large", large.solid().moved(mesh.place)?.moved(up)?)?
    design(parts: [plate, small, large], fits: [rests_on(small, plate)?, rests_on(large, plate)?])
}
```

## More from one file

### Two kinds of one part

An `enum` names the kinds, and `match` gives each one its own numbers.

```bcad kinds.bcad
//! A hook for one screw or for two

/// How the hook is held
enum Hold { OneScrew, TwoScrews }

/// One screw or two
input hold: Hold = .OneScrew

fn build() -> Result<Design> {
    let height = match hold {
        .OneScrew => 30mm,
        .TwoScrews => 50mm,
    }
    let places = match hold {
        .OneScrew => [8mm],
        .TwoScrews => [-17mm, 17mm],
    }
    let holes = for y in places { circle(radius: printer.hole(4.3mm) / 2, at: (0mm, y))? }
    let plate = rounded_rectangle(width: 24mm, height, radius: 4mm)?.with_holes(holes)?.extrude(4mm)?
    // the hook begins 1 mm inside of the plate
    let hook = cylinder(radius: 4mm, height: 20.5mm, at: (0mm, -5mm, 3mm))?
    // it gets wider at 45 degrees, which prints without supports
    let tip = cone(bottom: 4mm, top: 7mm, height: 3mm, at: (0mm, -5mm, 23mm))?
    design(parts: [part("hook", plate.join_all([hook, tip])?)?])
}
```

### A knob with a grip

`gripped` cuts grooves for the fingers all around, and the flat side of the hole takes the shaft along.

```bcad knob.bcad
//! A knob with grooves for the fingers and a hole for a flat shaft

/// Across the knob
input across: Length = 24mm in 16mm..=60mm

fn build() -> Result<Design> {
    let knob = cylinder(radius: across / 2, height: 16mm, at: (0mm, 0mm, 0mm))?
    let knob = knob.chamfer(edges().beside(faces().facing(Z)), size: 1mm)?
    let side = knob.skin_at(at: (0mm, -across / 2, 8mm), up: Z)?
    let knob = knob.gripped(on: side, length: 10mm)?.solid
    // the shaft is 6 mm wide and has a flat side, 4.5 mm from the other one
    let shaft = circle(radius: printer.hole(6mm) / 2)?.cut(rectangle(width: 10mm, height: 10mm, at: (0mm, 6.6mm))?)?
    let knob = knob.cut(shaft.extrude(12mm, on: GROUND.moved((0mm, 0mm, -1mm))?)?)?
    design(parts: [part("knob", knob)?])
}
```

### Change a part from a file

`read_stl` takes a part from somebody else, and `resize_feature` makes one of its holes wider.

```bcad drilled.bcad
//! A part from somebody else with a wider hole and two new ones

/// The part, from a file beside the model
input file: File = "bracket.stl"
/// Across the hole in the middle
input hole: Length = 8mm in 5mm..=12mm

fn build() -> Result<Design> {
    let given = file.read_stl(unit: .Millimeter)?.solid()?
    // the only round hole that goes through
    let old = given.find_feature(features().holes().through())?
    let wider = given.resize_feature(old, radius: printer.hole(hole) / 2)?
    // from the top, wherever the file has it
    let top = wider.bounds().high().z
    let middle = wider.bounds().center()
    let new = for x in [-20mm, 20mm] with new = wider {
        new.drill(at: (middle.x + x, middle.y, top), way: -Z, radius: printer.hole(3mm) / 2)?
    }
    design(parts: [part("bracket", new)?])
}
```
