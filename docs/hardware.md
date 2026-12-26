# Screws, motors, bearings and springs

Standard hardware comes with the sizes of its tables, so nobody looks up how wide the head of an M4 screw is. Each piece gives a solid for
an assembly, and most give the hole to cut for it. A screw or a spring that you check gives answers in the report like a fit does.

## A screw that holds two parts

```fcad lid.fcad
//! A lid that two countersunk screws hold on a base

fn build() -> Result<Design> {
    let s = screw(.Countersunk, .M3, 14mm)?
    let (lid_height, base_height) = (5mm, 18mm)
    // below the lid the hole is narrow, so that the screw cuts its thread there
    let hole = s.hole(grip: lid_height)?
    // a countersunk screw is measured from the top of its head, which lies in the face
    let seats = for x in [-15mm, 15mm] { (x, 0mm, base_height + lid_height) }
    let holes = for at in seats { hole.moved(s.place(at, into: -Z)?)? }

    let outline = rectangle(width: 50mm, height: 20mm)?
    let top = outline.extrude(lid_height)?.moved(Z * base_height)?
    let lid = part("lid", top.cut_all(holes)?)?
    let base = part("base", outline.extrude(base_height)?.cut_all(holes)?)?
    let held = for at in seats {
        check_fastener(s, at: at, into: -Z, under: lid, last: base, medium: .Plastic)?
    }
    design(parts: [base, lid], fits: [rests_on(lid, base)?], requirements: held)
}
```

The solids of a screw stand around z with the head up. The origin is where it is measured from: under the head, or at the top of a
countersunk one, whose `length` has the head in it. `place` moves them there, and `seat_below` finds that place from a point of the face.
`.SocketHeadCap`, `.ButtonHead` and `.HexBolt` get a counterbore, or lie on the face with `recessed: false`.

`check_fastener` gives these answers, each with its number, its limit and its place:

| ID | What has to hold |
| --- | --- |
| `fastener:../head` | The head rests on its face and has room, and it does not stand out of its counterbore or countersink. `may_stand_out: true` allows it. A countersink has 90 degrees |
| `fastener:../hole` | The screw goes freely through all parts that it clamps, which are all but the one with the thread |
| `fastener:../thread` | Enough of the thread holds: 1.5 diameters in plastic, 1 in metal, and all of an insert or a nut. `thread: 5mm` asks for another length. The core of the screw has to get into its hole, and the corners of a nut into its pocket |
| `fastener:../tip` | The hole ends a pitch or more below the tip, or `tip_room`, and gets nowhere too narrow for the screw. Else it stops before it clamps |
| `fastener:../wall` | 1.6 mm of material around the head, the hole and the thread, or `wall`. Around an insert it is as much as its maker asks for, from 1.3 mm at M2 to 4.5 mm at M8 |
| `fastener:../floor` | 1.6 mm under the head, or `wall`, and as much below a hole that ends in the last part. Under a countersunk head it counts at the edge of the hole, where the least is left |
| `tool-access:..` | A hex key or a socket comes straight to the head from 40 mm above it, or from `access`. The answer names each part in its way and where it starts |

- `under` is the part below the head and `last` the one with the thread. Both may be the same. Parts between them go into `through: [..]`
- All parts of the design count as obstacles for the tool. `without: [cover]` leaves out one that goes on later, and the screw itself if
  the design has it as a part
- The check knows no washer. Measure from the face below it, and take a screw whose thread is long enough with the washer
- `tool: .Round(25mm)` is for the handle of a driver
- The check measures the parts along straight lines from the axis of the screw, 48 ways around it and at 12 heights of each zone. It can
  miss a slit that lies between them. It says nothing about the force that a screw holds, or about how the screw gets to its hole

## Brass inserts and nuts

```fcad insert.fcad
//! A cover on a post with a brass insert

fn build() -> Result<Design> {
    let s = screw(.SocketHeadCap, .M3, 10mm)?
    let insert = heat_set_insert(.M3)?
    let (cover_height, post_height) = (4mm, 14mm)
    let top = Z * post_height

    // the post is as wide as the insert needs, and its hole deep enough for the tip of the screw
    let post = cylinder(radius: insert.boss_diameter() / 2 + 0.4mm, height: post_height, at: (0mm, 0mm, 0mm))?
    let foot = rectangle(width: 24mm, height: 24mm)?.extrude(3mm)?
    let base = post.join(foot)?.cut(insert.hole(spare: 2mm)?.moved(top)?)?

    // the head lies on the cover
    let at = (0mm, 0mm, post_height + cover_height)
    let hole = s.hole(recessed: false)?.moved(s.place(at, into: -Z)?)?
    let cover = rectangle(width: 24mm, height: 24mm)?.extrude(cover_height)?.moved(top)?.cut(hole)?

    let (base, cover) = (part("base", base)?, part("cover", cover)?)
    let held = check_fastener(
        s, at: at, into: -Z, under: cover, last: base,
        medium: .HeatSetInsert(insert, grip: cover_height),
    )?
    design(parts: [base, cover], fits: [rests_on(cover, base)?], requirements: [held])
}
```

- `grip` is the way from where the screw is measured to the top of the insert, or to the face of the nut that the screw reaches first. It
  begins below a countersunk head
- No standard has heat-set inserts. The table has the common lengths of one maker (ruthex) from M2 to M8, with their hole, their knurls and
  the wall that they need. Compare them with yours
- `nut(.M4).pocket(gap: 0.15mm, height: 4mm)?` is the room for a nut. In `check_fastener` it needs its room, and a face to pull on. A nut is lower
  than the screw is thick, and holds with all of its height

## Motors and bearings

```fcad motor.fcad
//! A plate for a NEMA 17 motor with room for its screws

fn build() -> Result<Design> {
    let motor = nema_motor(.Nema17, body: 34mm)
    let thick = 5mm
    let holes = motor.mount(plate: thick, fit: .Coarse)?
    let plate = rounded_rectangle(width: 50mm, height: 50mm, radius: 4mm)?.extrude(thick)?
    design(parts: [part("plate", plate.cut(holes)?)?])
}
```

- The width, the screws and the pilot of a motor follow NEMA ICS 16. How long the body and the shaft are is up to the maker, so name `body`
  and `shaft`
- `ball_bearing("608")?` knows 608, 623 to 626, 6000 to 6004 and 6800 to 6805. `inner()`, `outer()` and `width()` are its sizes

## Springs that buckle

```fcad spring.fcad
//! A base with a post for a long spring

fn build() -> Result<Design> {
    let spring = standard_spring(outer: 8mm, wire: 0.8mm, length: 40mm, turns: 12)?
    let foot = rectangle(width: 24mm, height: 24mm)?.extrude(4mm)?
    // the post leaves 0.3 mm to the coil, and the last 12 mm of the spring stay free
    let post = cylinder(radius: 2.9mm, height: 28mm, at: (0mm, 0mm, 4mm))?
    let base = part("base", foot.join(post)?)?
    design(parts: [base], requirements: [check_spring(spring, at: (0mm, 0mm, 4mm), on: base)?])
}
```

A compression spring that is more than 4 times as long as the middle of its coil is wide bends out to the side. `check_spring` looks for a
post inside of it or a channel around it, and counts only the longest piece without either. A guide may be off the coil by a tenth of its
diameter, or by `play`.

Nothing may be in the room of the coil itself, so a post that is too wide and a channel that is too narrow do not hold. Only a flat face may
end that room, such as a cover that holds the spring under load. The spring counts with its free length then, and its coils may not touch.
`without: [part]` leaves out the spring itself if the design has it as a part.

## In a Rust program

The same is there as `Fastener`, `FastenerInstall`, `HexNut`, `Washer`, `HeatSetInsert`, `NemaMotor`, `BallBearing`, `StandardSpring` and
`SpringInstall`. An install becomes a `Requirement` of a `Design`.

```rust
use feruscad::{Fastener, FastenerKind, HoleFit, HoleOptions, MetricSize, mm};

fn main() -> feruscad::Result<()> {
    let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M4, mm(16.0))?;
    assert_eq!(screw.head().height, mm(4.0));
    assert_eq!(MetricSize::M4.clearance_hole(HoleFit::Medium), mm(4.5));
    let hole = screw.hole(&HoleOptions::default())?;
    assert!(hole.volume() > screw.solid()?.volume());
    Ok(())
}
```

## Where the sizes come from

| Piece | Standard |
| --- | --- |
| Socket head cap, button head and countersunk screws | ISO 4762, ISO 7380-1 from M3 on, ISO 10642 |
| Hex bolts | ISO 4014, and ISO 4017 when `thread` goes up to the head |
| Nuts and washers | ISO 4032, ISO 7089 |
| Clearance holes, pitches | ISO 273, ISO 262 |
| Sockets | ISO 2725-1 for a drive of 6.3 mm |
| Motors | NEMA ICS 16 |
| Ball bearings | ISO 15 |

Sizes go from `.M2` to `.M10`, with `.M2_5` for M2.5. Heads and nuts have the largest size that their standard allows, so a real one has a little more room. A real
countersunk head has no sharp edge and ends a little below the face.
