# Motion and assembly

Parts that turn, slide and go together, with proof in the model and playback in `viewer.html`. In Rust the same checks are those of
[mechanisms.md](mechanisms.md).

## Parts that one drive moves

A motion moves parts with one drive over a range that you name. The proof covers the whole way and not a few places of it, so nothing slips
through a thin wall between two of them.

```fcad
//! A crank that turns beside a post, and a carriage that it pushes

/// From one end of the crank to the other
input reach: Length = 20mm in 10mm..=30mm

fn build() -> Result<Design> {
    let base = part("base", box(width: 120mm, depth: 80mm, height: 4mm, center: (20mm, 0mm, -3mm))?)?
    let crank = part("crank", box(width: reach, depth: 4mm, height: 4mm, center: (reach / 2, 0mm, 2mm))?)?
    let post = part("post", box(width: 4mm, depth: 4mm, height: 8mm, center: (0mm, 35mm, 3mm))?)?
    let carriage = part("carriage", box(width: 16mm, depth: 10mm, height: 6mm, center: (0mm, -20mm, 3mm))?)?
    let turns = motion(0deg, 60deg)?
        .with_part(crank, [turn_around(Z)])?
        .with_part(carriage, [slide_along(X, per_turn: 120mm)])?
        .with_part(post)?
        .with_part(base)?
    design(
        parts: [base, crank, post, carriage],
        requirements: [turns.keeps_clear(0.5mm)?, turns.skips_rest("both hang on a shaft that nobody prints")?],
    )
}
```

- `motion(from, to)?` takes two angles for a drive that turns, such as a crank, or two lengths for one that slides. All parts are added where
  they are when the drive is at 0, and 0 does not have to be in the range
- `with_part(part, moves)?` adds a part of the design with how it follows the drive. Without moves it stays. `with_moving(part, moves)?` and
  `with_fixed(part)?` say which of the two they mean
- `not_in_design("screw", solid)` stands for something that you buy. It goes where a part goes, and the report names it
- Several moves go one after the other. They have to be those of the drive: an angle takes the first two, and a length the last two

| Move | Drive | What the part does |
|---|---|---|
| `turn_around(axis, ratio: 1)` | angle | It turns around an `Axis` that stays, or around `X`, `Y` or `Z` through the origin. A `ratio` below zero turns it the other way |
| `slide_along(direction, per_turn)` | angle | It slides by that length for each whole turn, as on a screw |
| `pushed_slide(direction, ratio: 1)` | length | It slides along |
| `pushed_turn(axis, per_turn)` | length | It turns once for each of that length |

`per_turn` has no default, since no pitch is more usual than another.

## What a motion has to hold

Three calls each give one requirement, which goes into the `requirements` of the design. One that gets lost on the way is an error:

- `keeps_clear(gap)?` asks that all parts that move against each other keep this gap over the whole range. The answer says the smallest gap, or
  which parts meet and where the drive is then: `crank and post meet when the drive is at 25.718deg`
- `stays_down(held: [base], ways: [way_up("standing", up: Z)], climb: 0.1mm)?` asks that every loose part lies on another one all the way, and
  climbs by no more than that. `ways` names each way up in which the object is used, and `held` the parts that something holds
- `skips_rest("a reason")?` leaves that out, and puts the reason into the report as a warning. A motion with only `keeps_clear` says nothing
  about how parts rest

Each clearance requirement needs its own answer ID. Two motions with the same design parts would share an ID such as
`motion:arm+guide`. The design refuses them with `asked_twice`, even if their axes or limits differ. A rest check on the same motion
has a separate ID for each named way up.

Two more change the motion itself, before you ask it for any of these:

- `with_touching(first, second, deep: 0.02mm)?` lets two parts touch that slide on each other
- `with_joined(first, second)?` has two that something holds together

`first` and `second` are parts or names.

## Whether one part is free

These move one part, or a few, and all others stay where they are:

- `part.slides_free(Z)?` asks that it comes all the way out. `without: [screw]` leaves out what somebody took off before, and
  `together_with: [knob]` moves other parts along
- `part.stops_at(1mm, along: X)?` asks that something stops it within 1 mm, and `part.stops_at(5deg, around: Z)?` within a turn of 5 degrees
- `part_play(part, along: Z, at_least: 5mm)?` asks for at least so much. The others are `at_most`, `locked` for both ways of a line or a turn,
  and none of them for a part that has to be free. It takes `along` or `around`, `together_with` and `without`

## The order of assembly

A part can fit where it is and still never get there. `assembly_order` starts from what lies on the table and puts in one part with each step:

```fcad
//! A box with a block that the lid keeps inside

/// From left to right, inside
input room: Length = 36mm in 20mm..=80mm

fn build() -> Result<Design> {
    let outer = room + 4mm
    let hollow = box(width: room, depth: room, height: 19mm, center: (0mm, 0mm, 11.5mm))?
    let base = part("base", box(width: outer, depth: outer, height: 20mm, center: (0mm, 0mm, 10mm))?.cut(hollow)?)?
    let inner = part("inner", box(width: room - 1mm, depth: room - 1mm, height: 10mm, center: (0mm, 0mm, 7.2mm))?)?
    let lid = part("lid", box(width: outer, depth: outer, height: 3mm, center: (0mm, 0mm, 21.7mm))?)?
    let order = assembly_order(base: [base], steps: [insert_step(inner, -Z, 40mm)?, insert_step(lid, -Z, 40mm)?])?
    design(parts: [base, inner, lid], requirements: [order, inner.stops_at(10mm, along: Z)?])
}
```

- `insert_step(part, approach_direction, distance)?` slides a part in a straight line from `distance` away to its place. The direction is the
  way that the part goes, so a lid that comes from above has `-Z`
- Each step is proven against all parts that are there already, over the whole way. The answer names the first step that does not work, the part
  in the way and the place: `step 2 does not work: inner goes toward -z and meets lid`
- Parts that touch or press against each other in their places may do so on the way too, by as much as there
- A start that is not clear of the others, with something farther out in the way, holds with a warning. Take a longer `distance` then
- Parts that no step names are in the answer as `Not in the order`, and nobody looked at how they get there. A step goes one straight way, so
  a part that has to tilt or turn into its place has no step that works

## Playback in the viewer

`viewer.html` plays each motion that a requirement asks something of, and each assembly order. Nothing has to be added for it, and no script
gets into the page: it has the axes, the ways and the steps as data.

- Both the full export and `--viewer-only` show moving reference parts. All pieces of a split part move together
- The controls below the part appear when there is something to play. They choose the motion or the order, play and pause (or press Space), go to
  any place with the slider, change the speed, and put all parts back
- A motion goes back and forth, and one that ends where it began goes around. An assembly goes in step by step and ends when all parts are in
- A model whose checks fail has no export, and so no viewer. The answer says the place of the drive or the step at which parts meet

Other controls help to look into a mechanism:

- **Z up** changes to **Y up** for something that hangs on a wall
- **Ghost** beside a part makes it a faint skin with its edges, so that gears, slides and springs inside show. **Only** hides all others
- The page fits a frame of any size, such as an `<iframe>` in a page of yours

## A link to a view

The address behind the `#` says what the page shows, and follows what you do. All parts of it can be left out:

| Part | Example | What it does |
|---|---|---|
| `view` | `view=front`, `view=plate-2,top` | `assembled` or `plate-` with a number, and one of `iso`, `front`, `back`, `left`, `right`, `top` and `bottom` |
| `up` | `up=y` | Which axis points up |
| `cut` | `cut=x:50%`, `cut=-z:30` | Use `%` or a signed axis for percent. An unsigned axis with a bare number gives a position in mm. A `-` keeps the lower side, and a `+` the upper one |
| `explode` | `explode=40` | How far the parts are apart, in percent. Bare numbers from 0 to 1 are fractions |
| `track` | `track=1:25` | The number of what plays, and where it is, in percent |
| `hide`, `ghost` | `hide=lid,base` | Names of parts with commas between them. A comma inside of a name is `%2C` |

For example, `viewer.html#view=front&cut=y:50%&ghost=base` looks into a box from the front.

## A quick look

```sh
feruscad export box.fcad --viewer-only
```

This checks the model as always, and writes only `viewer.html` and `report.json`. It leaves out what takes long: files for a slicer, STL files,
pictures and the search for thin walls. It takes no part in the places of parts in `part-order.json`, so it is never refused with `order_changed`
because a part is new or gone. Files of an earlier export stay, and `check` calls them stale until you export again. Do that before you print.
Those that you changed by hand are `changed`, as no export replaces them.
