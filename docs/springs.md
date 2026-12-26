# Springs and threads

A spring is wound from its sizes. `wind` checks that they fit together and tells the lengths that it can have, and `solid` makes the body.
Threads come as a rod, or as the solid to cut from a part for its hole.

```rust
use feruscad::{
    CompressionSpring, ExtensionSpring, FaultCode, Point3, Solid, SpringEnds, SpringRise, SpringWire, ThreadOptions,
    ThreadSize, mm,
};

fn main() -> feruscad::Result<()> {
    // 2 mm wire on a coil of 16 mm, with 5 turns that move and ends that stand flat
    let wire = SpringWire::Round(mm(2.0));
    let sizes = CompressionSpring::new(wire, mm(16.0), 5.0, SpringRise::Length(mm(40.0)));
    let spring = sizes.wind()?;
    assert_eq!(spring.free_length(), mm(40.0));
    // pushed together, all of its turns lie on each other
    assert!(spring.solid_length() < mm(16.0));
    let solid = spring.solid()?;
    assert!((solid.bounds().size().z - mm(40.0)).abs() < mm(0.001));

    // coils that would touch are refused, and the fault says how far apart they have to be
    let short = CompressionSpring { rise: SpringRise::Length(mm(12.0)), ..sizes };
    let fault = short.wind().unwrap_err();
    assert_eq!(fault.code, FaultCode::CoilsTouch);
    assert!(fault.measured.is_some() && fault.required.is_some());

    // ends that run out, for a spring that sits in two holes, and one with a hook at each end
    let open = CompressionSpring { ends: SpringEnds::Open, ..sizes }.wind()?;
    assert!(open.pitch() > mm(5.0));
    let pulled = ExtensionSpring::new(mm(1.6), mm(12.0), 8.0).wind()?;
    assert!(pulled.free_length() > pulled.solid_length());

    // a printed M12 screw, and a plate with the hole for it
    let size = ThreadSize { diameter: mm(12.0), pitch: mm(1.75), length: mm(10.0), clearance: mm(0.4) };
    let options = ThreadOptions::default();
    let screw = Solid::threaded_rod(size, &options)?;
    let plate = Solid::block(mm(30.0), mm(30.0), mm(10.0), Point3::new(mm(0.0), mm(0.0), mm(5.0)))?;
    let nut = plate.cut(&Solid::thread_cutter(size, &options)?)?;
    // screwed in, they do not touch
    assert_eq!(nut.common(&screw).unwrap_err().code, FaultCode::NothingLeft);
    Ok(())
}
```

- The diameter of a coil goes from the middle of the wire to the middle of the wire. Wire is round or `Flat`, and `SpringShape` makes a
  cone or a barrel
- Closed ends add one turn each that lies on its neighbor and is joined to it
- Printed coils that touch fuse. Extension and torsion springs start with 0.4 mm between them, so they do not pull themselves together as
  wound steel does
- A torsion spring has two straight legs. Its turns decide the angle between them: after 5.25 turns they stand at a right angle
- Give the rod and the cutter the same `clearance`. Each takes half of it. It counts from crest to groove, and between the flanks of an ISO
  thread half of it is left: 0.2 mm for a clearance of 0.4 mm. A rod and a hole on the same place are in step
- `ThreadSize::with_flank_gap` sets the `clearance` for a gap between the flanks, measured square to them, also for a thread with a
  `depth` of its own. `thread_flank_clearance` is the same for an angle that you know: the gap over the sine of the half angle
- Threads print best with a pitch of 1.5 mm or more, upright
- `lead_in` slopes the ends of a thread, so that a nut finds its way
- `thread_ridge` is only the ridge, for a thread on a cap or a jar. Join it to a round wall, or cut it with `inward`
