# Mechanisms

Parts that go together, with proof that they fit.

## Assemblies

An `Assembly` holds parts and groups of parts. Mates put them in their places, so nobody has to work out where a lid goes.
Parts that screws or glue hold together move as one in a [rigid group](assemblies.md).

```rust
use feruscad::{Assembly, Direction, Mate, Part, Plane, Point3, Seat, Solid, faces, mm};

fn main() -> feruscad::Result<()> {
    // a tray with a pin on its floor, and a wheel that turns on the pin
    let floor = Solid::block(mm(60.0), mm(60.0), mm(4.0), Point3::ORIGIN)?;
    let pin = Solid::cylinder(mm(4.0), mm(12.0), Point3::ORIGIN)?;
    let tray = Part::new("tray", &floor.join(&pin)?)?;
    let hole = Solid::cylinder(mm(4.2), mm(8.0), Point3::new(mm(0.0), mm(0.0), mm(-1.0)))?;
    let wheel = Solid::cylinder(mm(20.0), mm(6.0), Point3::ORIGIN)?.cut(&hole)?;
    let wheel = Part::new("wheel", &wheel)?;

    // point at the faces that belong together
    let floor_top = Plane::facing(Point3::new(mm(0.0), mm(0.0), mm(2.0)), Direction::Z)?;
    let tray_solid = tray.bodies()[0].solid().clone();
    let top = tray_solid.find_face(&faces().on_plane(floor_top))?;
    let side = tray_solid.find_face(&faces().cylinder().with_radius(mm(4.0)))?;
    let wheel_solid = wheel.bodies()[0].solid().clone();
    let under = wheel_solid.find_face(&faces().facing(-Direction::Z))?;
    let bore = wheel_solid.find_face(&faces().cylinder().with_radius(mm(4.2)))?;

    let mated = Assembly::group("toy")?
        .with(Assembly::of(&tray)?)?
        .with(Assembly::of(&wheel)?)?
        .mated(
            &["tray"],
            &[
                Mate::concentric(&Seat::face(&tray, &side)?, &Seat::face(&wheel, &bore)?)?,
                Mate::distance(&Seat::face(&tray, &top)?, &Seat::face(&wheel, &under)?, mm(0.3))?,
            ],
        )?;
    // the wheel can turn, and nothing else
    assert_eq!(mated.freedom_of("wheel")?, 1);

    // every two parts keep 0.15 mm, and `parts` are ready for a design
    let toy = mated.assembly();
    toy.check_clearance(mm(0.15), &[])?;
    assert_eq!(toy.parts()?.len(), 2);

    // more than there is
    let fault = toy.check_clearance(mm(0.25), &[]).unwrap_err();
    assert_eq!((fault.code.as_str(), fault.subject.as_str()), ("too_close", "tray, wheel"));
    Ok(())
}
```

- `Seat::face` and `Seat::edge` read a plane or an axis from a part. `Seat::plane`, `Seat::axis` and `Seat::point` take one that you
  know. A round face needs at least 12 facets around it
- `Mate::coincident` lays planes in each other, or a point on a plane, an axis or another point. `concentric` lines up two axes,
  `distance` keeps a gap, and `angle` is between the ways that two planes face
- A gap from a plane counts along the way that it faces, so it can be negative
- Parts in `held` stay. So does everything that no mate moves, and a part of a group moves along with the group
- All mates hold at once, also in a loop. Where several places are right, a part ends near where it was. `with_place` gives a rough
  place first
- Mates that contradict each other are refused with the names of the two parts that miss each other by the most. The search
  can also miss a place that exists, above all in a loop. Then place the parts nearer to where they belong
- `check_clearance` measures the parts as they print, not as they are drawn. A facet lies up to 0.01 mm
  under a true cylinder and up to 0.02 mm under a true ball or ring, so two cylinders can be 0.02 mm farther apart than drawn and two balls
  0.04 mm. The facets of a hole reach into it by as much. Pairs that are meant to touch are named, and even those must not overlap

## Gears

Flanks are involutes, so gears turn evenly and a pair keeps its play all the way around. Sizes that cannot run are refused with
the size that would.

```rust
use feruscad::{FaultCode, Gear, GearOptions, PlanetaryOptions, StepDriveOptions, degrees, mm};

fn main() -> feruscad::Result<()> {
    // 20 teeth of 2 mm with 0.2 mm of play, and a wheel with twice as many
    let size = GearOptions::new(20, mm(2.0), mm(0.2));
    let small = Gear::external(&size, mm(6.0), Some(mm(5.0)))?;
    let large = small.mate(40, Some(mm(5.0)))?;
    let pair = small.mesh(&large)?;
    assert!((pair.center_distance - mm(60.0)).abs() < mm(1e-9));
    assert!(pair.gap > mm(0.18) && pair.contact > 1.2);
    let beside = large.solid().moved(pair.place)?;
    assert!(beside.bounds().low().x > mm(15.0));

    // a ring for the same gear, and the rack that it could move
    let ring = small.ring_around(50, mm(3.0))?;
    small.mesh(&ring)?;
    small.rack(12, mm(4.0))?.assembly("lift")?.check_clearance(mm(0.15), &[])?;

    // a sun, three planets and their ring
    let slow = PlanetaryOptions::new([18, 18], 3, mm(1.5), mm(6.0), mm(3.0)).make(mm(0.2), None)?;
    assert!((slow.reduction - 4.0).abs() < 1e-9);

    // a wheel that moves on by a sixth for each turn of the crank
    let steps = StepDriveOptions::new(6, mm(40.0), mm(5.0), mm(0.3)).make()?;
    assert!((steps.wheel_turn(degrees(360.0)) - degrees(-60.0)).abs() < degrees(1e-9));

    // too few teeth lose a part of their flanks, and `required` is the shift that saves them
    let few = GearOptions::new(10, mm(2.0), mm(0.2));
    let fault = Gear::external(&few, mm(6.0), None).unwrap_err();
    assert_eq!(fault.code, FaultCode::Undercut);
    assert!(fault.required.is_some());
    Ok(())
}
```

- `backlash` is the gap on either side of a tooth, half of it taken off each gear. Printed gears need 0.1 to 0.3 mm
- `mesh` tells where the second gear goes, how close both come to each other over a whole turn (`gap`), and how many teeth touch on
  average (`contact`). From 1.2 on they run evenly, and below 1 they are refused
- `gap` is that of smooth teeth. Facets of helical teeth and of round corners take up to 0.02 mm of it
- `mate` makes a gear with teeth that lean the other way, and `ring_around` a ring whose tips pass the feet of the gear inside
- A rim of less than 0.8 mm is refused, between the teeth and a hole as well as behind the teeth of a ring or rack
- `BevelOptions` is for axes that meet, and `WormOptions` for a worm and its wheel. Both give a `GearDrive`: two parts, the place of the
  second one and how it follows. `StepDrive` holds its wheel still between the steps. Its pin ends
  one `gap` below the far side of the wheel, to clear a plate there, and a wheel that the pin would hold by less than 0.8 mm is refused
- `throated: true` in `WormOptions` lets the teeth of the wheel grow toward its faces, where they wrap around the worm in a round
  throat. At half its thickness the wheel stays the same, and the usual one has straight tips. The flanks are those of a helical gear
  in both, so the teeth still touch in points, and such a wheel goes in from the side of the worm and not along its own axis
- `PlanetarySetOptions` makes a planetary gear that prints in one go, with a gap that all gears keep. `part` gives it as one part with
  the number of pieces that it falls into
- `Torque` on a sun tells how much the teeth bend, to compare sizes. It is no promise that a printed tooth holds

## Motion

A model in `.fcad` asks for the same, as in [motion.md](motion.md).

A `Motion` moves parts with one drive, such as the angle of a hinge, and proves that nothing is in the way. The proof covers the whole
range and not some places of it, so a thin part never slips through a thin wall.

```rust
use feruscad::{
    Axis, Direction, FaultCode, Follow, Motion, Point3, Pushed, Solid, StepDriveOptions, degrees, mm,
};

fn main() -> feruscad::Result<()> {
    // a flap of 30 mm on an axis along y, and a shelf above it
    let flap = Solid::block(mm(30.0), mm(20.0), mm(2.0), Point3::new(mm(15.0), mm(0.0), mm(0.0)))?;
    let shelf = Solid::block(mm(10.0), mm(20.0), mm(2.0), Point3::new(mm(25.0), mm(0.0), mm(15.0)))?;
    let hinge = Axis { through: Point3::ORIGIN, direction: -Direction::Y };
    let open = |to: f64| {
        Motion::new(degrees(0.0), degrees(to))?
            .with_moving("flap", &flap, &[Follow::around(hinge)])?
            .with_still("shelf", &shelf)
    };
    open(20.0)?.check(mm(0.5))?;
    let fault = open(90.0)?.check(mm(0.5)).unwrap_err();
    assert_eq!((fault.code, fault.subject.as_str()), (FaultCode::Collides, "flap, shelf"));

    // how far it can go, without a guess
    let way = flap.play_around(&[("shelf", &shelf)], hinge)?;
    assert!(way.travel > degrees(24.0) && way.travel < degrees(35.0));
    assert_eq!(way.stop.expect("the shelf is in the way").part, "shelf");

    // a sled lies on its table, and may touch it all the way
    let table = Solid::block(mm(100.0), mm(30.0), mm(4.0), Point3::new(mm(0.0), mm(0.0), mm(-2.0)))?;
    let sled = Solid::block(mm(10.0), mm(10.0), mm(4.0), Point3::new(mm(-40.0), mm(0.0), mm(2.0)))?;
    let slide = Motion::new(mm(0.0), mm(80.0))?
        .with_moving("sled", &sled, &[Pushed::along(Direction::X)])?
        .with_still("table", &table)?
        .with_touching("sled", "table", mm(0.0))?;
    slide.check(mm(0.2))?;
    slide.check_rest(&["table"], Direction::Z, mm(0.05))?;

    // drives know how they move, and take your own parts too
    let steps = StepDriveOptions::new(6, mm(40.0), mm(5.0), mm(0.3)).make()?;
    let housing = Solid::block(mm(80.0), mm(4.0), mm(20.0), Point3::new(mm(20.0), mm(50.0), mm(10.0)))?;
    steps.motion(degrees(0.0), degrees(360.0))?.with_still("housing", &housing)?.check(mm(0.2))?;
    Ok(())
}
```

- The drive is an angle or a length. After an angle, a part follows by `Follow`: a turn by a ratio, or a slide by so much `per_turn`. After a
  length it follows by `Pushed`. A screw needs both moves, and a planet turns around its own axis first
- A positive turn goes counterclockwise when the axis points at you. Around z, x goes to y. Around y, z goes to x
- `check` asks for a gap, `closest` gives the smallest one, and `collisions` the first contact of every pair. A fault names both parts,
  the place, and where the drive is
- `with_path` takes a function for a part that no even turn or slide moves, such as a connecting rod. The function is looked at
  in 4,000 even steps of the range, and in more where it bends, and the part is followed to within 0.004 mm at those places. The proof is
  for the path as it was looked at: a bump that is shorter than 1/1000 of the range may stay unseen, so give such a stretch a `Motion` of
  its own over a shorter range
- `with_assembly` adds all parts of an `Assembly` under their names
- Parts that slide on each other need `with_touching`, with how deep they may press into each other. That is proven for the whole way
  as well, and also for two parts that stand still or move alike. A rib that is thinner than this depth is never too deep. `with_joined` is
  for glue, screws and press fits, and nothing is compared between the two
- `play_along` and `play_around` tell how far a solid can go before another one stops it. It may slide along those that it touches
- `check_rest` lets loose parts sink onto each other and proves for the whole way that none climbs by more than you allow, and that
  something is always under each of them, however narrow a hole or a rib is. Parts go straight down. They do not tilt or roll, as the
  planets of a gearbox on its edge do. The climb is that of the facets. Each round part puts it off by up to 0.01 mm, and a ball or a
  ring by up to 0.02 mm
- Parts are rigid. Nothing here tells about forces or wear
- `GearDrive`, `StepDrive` and `PlanetaryGears` have a `motion` over the range that you tell, for your own parts beside them. What is
  proven holds for that range and no farther: a rack or a part on a wheel may meet something a turn later. `turn_for` tells the turn that
  moves a rack so far, and `PlanetaryBase` whether the ring or the carrier stands still. Their `check` proves the gap of the teeth alone,
  for all of them
- `PlanetarySet::check` also proves that its teeth hold it together

### Motion in a design

A design can ask for a motion as it asks for a fit. The report then says the gap that was found, and there are no files without it:

```rust
use feruscad::{Axis, Design, Direction, Exceptions, Follow, Motion, Part, Point3, Printer, Solid, degrees, mm};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let flap = Solid::block(mm(30.0), mm(20.0), mm(2.0), Point3::new(mm(15.0), mm(0.0), mm(0.0)))?;
    let wall = Solid::block(mm(2.0), mm(20.0), mm(20.0), Point3::new(mm(-4.0), mm(0.0), mm(10.0)))?;
    let (flap, wall) = (Part::new("flap", &flap)?, Part::new("wall", &wall)?);
    let hinge = Axis { through: Point3::ORIGIN, direction: -Direction::Y };
    let opens = Motion::new(degrees(0.0), degrees(90.0))?
        .with_part(&flap, &[Follow::around(hinge)])?
        .with_part(&wall, &[])?;
    let rules = vec![opens.keeps_clear(mm(0.5))?];
    let design = Design::new(&Printer::unmeasured(), vec![flap, wall], vec![], rules)?;
    let done = design.verify(&Exceptions::none())?;
    // motion:flap+wall: 2mm (should be at least 0.5mm) from 0deg to 90deg, flap and wall come closest at 90deg
    assert!(done.report().answers.iter().any(|a| a.id() == "motion:flap+wall"));
    Ok(())
}
```

- `with_part` adds a part of the design where it goes in the finished object. A motion that has another solid under the name of a part is
  refused, so a proof is never about another shape than the one in the files
- `keeps_clear` asks for a gap as `check` does, and `stays_down` for a climb as `check_rest` does. Exceptions name them `motion:flap+wall` and
  `rest:sled+table/lying`
- `stays_down(&["base"], &[("standing", Direction::Z), ("on its back", Direction::Y)], mm(0.05))` looks at each way up in which the object is
  used, and gives an answer for each. `skips_rest("the planets roll")` leaves that out, and its reason is a warning in the report
- Parts with a `press` fit in the design are one in its motions, so they have to move alike. Say `with_touching` for two that slip
- `with_bent` gives a part another shape for one motion, such as a box whose latch a finger holds open. Most of the part has to stay where it
  is, and what bends keeps its volume
- The report names the parts of the motion that are not in the design, such as a screw that you buy, and the parts of the design that the
  motion does not have

### How far a part can go

How far a part can go is a requirement too:

```rust,no_run
use feruscad::{Direction, Part, PartPlay, Reach, Requirement, SnapLatch, mm};

fn rules(lid: &Part, screw: &Part, front: &Part, latch: &SnapLatch) -> Result<Vec<Requirement>, feruscad::Fault> {
    Ok(vec![
        // the screw holds the lid, which comes off without it and shifts by 0.5 mm at most to the side
        PartPlay::along(lid, Direction::Z, Reach::AtMost(mm(1.0)))?.into(),
        PartPlay::along(lid, Direction::Z, Reach::Free)?.without(&[screw])?.into(),
        PartPlay::along(lid, Direction::X, Reach::Locked(mm(0.5)))?.without(&[screw])?.into(),
        // the report says how hard a finger has to pull
        latch.in_part(front),
    ])
}
```

- `Reach::Free` means that nothing stops the part: a slide takes it out of the object, and a turn goes all around. `AtMost` and `AtLeast` are a
  limit for how far it goes, and `Locked` is one for both ways, which gives two answers
- `PartPlay::around(part, axis, reach)` turns it. `with` names parts that go along, and `without` parts that were taken out before. All others
  are in the way and stay where they are. A part that a `press` fit holds goes nowhere without the other one
- It goes from where it is modeled, straight or in a circle. A part that has to tilt on its way out is not free here. Parts are rigid, so a
  snap fit stops where its hook meets the edge

### What counts as in the way

What the proof counts as in the way:

- Parts that may not touch: everything that comes nearer than 0.0001 mm, and a part that lies wholly inside another one. That near counts
  as touching from the first moment on, so it does not matter whether a place was written as 0.3 or summed from 0.1 and 0.2. Only a gap
  between 0.00009 and 0.0001 mm may count as either. The gap that you ask for is a hard limit between the facets, which lie up to 0.01 mm
  inside of round parts and up to 0.02 mm inside of balls and rings
- Parts that move alike: what reaches 0.02 mm deep into both
- Parts that may touch, and a part on its way in `play_along` and `play_around`: what reaches 0.02 mm deep into both. Anything thinner than
  that is contact, since facets of round parts reach into each other by about half as much. Something up to a tenth thinner can count
  as well
- When two parts stay closer than the proof can part them for too long, the fault is `undecided` and says from where on. That is no
  proof that they are free. A little more room helps
