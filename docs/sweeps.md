# Sweeps, lofts and leaning walls

A drawing that moves along a path gives a handle, a hose or a duct. Between drawings on planes a loft goes from one outline to the next. Walls
that lean come from `extrude_shaped`, `punch` and `draft`.

```rust
use feruscad::{
    Direction, DrawingAt, ExtrudeOptions, FaultCode, LoftOptions, Loop, PipeArm, Plane, Point3, PunchOptions, Solid,
    SweepChange, SweepOptions, SweepWall, Wire, degrees, faces, mm,
};

fn main() -> feruscad::Result<()> {
    let at = |x: f64, y: f64, z: f64| Point3::new(mm(x), mm(y), mm(z));
    let level = |height: f64| Plane::ground().moved(at(0.0, 0.0, height));

    // a handle: a round bar along a bent path, with an arc of 12 mm at each corner
    let corners = [at(0.0, 0.0, 0.0), at(0.0, 0.0, 30.0), at(80.0, 0.0, 30.0), at(80.0, 0.0, 0.0)];
    let bar = Loop::circle(mm(5.0))?.drawing();
    let handle = bar.sweep(&Wire::bent(&corners, mm(12.0))?, &SweepOptions::default())?;
    assert_eq!(handle.bounds().low().z, mm(0.0));

    // a bend that is too tight is refused, and the fault says where, and which radius works
    let fault = bar.sweep(&Wire::bent(&corners, mm(4.0))?, &SweepOptions::default()).unwrap_err();
    assert_eq!(fault.code, FaultCode::BendTooTight);
    assert!(fault.place.is_some() && fault.required.is_some());

    // a duct with a wall of 1.2 mm that goes from a square to a round hose
    let stops = [
        DrawingAt { part: 0.0, drawing: Loop::rectangle(mm(40.0), mm(40.0))?.drawing() },
        DrawingAt { part: 1.0, drawing: Loop::circle(mm(16.0))?.drawing() },
    ];
    let way = Wire::bent(&[at(0.0, 0.0, 0.0), at(0.0, 0.0, 60.0), at(60.0, 0.0, 60.0)], mm(40.0))?;
    let tube = SweepOptions { wall: SweepWall::Inside(mm(1.2)), ..SweepOptions::default() };
    let duct = Solid::sweep_between(&stops, &way, SweepChange::Eased, &tube)?;
    assert!(duct.volume().in_mm3() < 25_000.0);

    // a foot with a square bottom and a round top
    let sections = [
        (Loop::rectangle(mm(30.0), mm(30.0))?.drawing(), level(0.0)?),
        (Loop::circle(mm(8.0))?.drawing(), level(12.0)?),
    ];
    let foot = Solid::loft(&sections, &LoftOptions::default())?;
    assert_eq!(foot.bounds().size().z, mm(12.0));

    // a tee with one passage and a round of 3 mm in its crotch
    let run = Wire::lines(&[at(-30.0, 0.0, 0.0), at(30.0, 0.0, 0.0)])?;
    let branch = Wire::lines(&[Point3::ORIGIN, at(0.0, 0.0, 25.0)])?;
    let arms = [PipeArm { path: run, bore: mm(10.0) }, PipeArm { path: branch, bore: mm(6.0) }];
    let tee = Solid::rounded_pipe(&arms, mm(1.5), mm(3.0))?;
    assert_eq!(tee.topology()?.find_faces(&faces().flat())?.len(), 3);

    // a tray whose walls lean by 5 degrees, inside and out
    let plan = Loop::rounded_rectangle(mm(60.0), mm(40.0), mm(6.0))?.drawing();
    let lean = ExtrudeOptions { taper: degrees(-5.0), ..ExtrudeOptions::default() };
    let block = plan.extrude_shaped(Plane::ground(), mm(20.0), &lean)?;
    let hollow = PunchOptions { depth: Some(mm(18.0)), draft: degrees(5.0) };
    let tray = block.punch(&plan, level(20.0)?, &hollow)?;
    assert!(tray.volume() < block.volume() * 0.25);

    // a post that ends on whatever is over it
    let roof = Solid::cylinder(mm(30.0), mm(80.0), at(0.0, 0.0, 0.0))?;
    let roof = roof.moved(feruscad::Move::turn(degrees(90.0), Direction::X))?.moved(at(0.0, 40.0, 60.0))?;
    let post = Loop::circle(mm(4.0))?.drawing().extrude_to(Plane::ground(), &roof, mm(0.2))?;
    assert!(post.bounds().high().z > mm(30.0) && post.bounds().high().z < mm(31.0));
    Ok(())
}
```

## Paths

- A `Wire` is the path. `bent` puts an arc at every corner, as a tube is bent. `helix` climbs around an axis, `through` is a smooth curve,
  and `along` takes the places that a function gives. `Path::on` lays a drawn path on a plane, and `joined` makes one path from several
- The origin of the drawing runs on the path. `up` says where its y points at the start, and `SweepFrame` how it turns from there:
  `Steady` for pipes and handles, `Upright` for ramps and rails that must not tip
- `SweepTwist` turns it on top of that, and `SweepSize` lets it grow, by factors or until it touches other paths
- A sharp corner of the path gets a miter. A closed path gives a ring without ends
- Beside a sharp corner an outline that twists or changes its size needs some room to turn into the miter, about as much as the miter
  reaches. It is refused where a corner has less. `bent` puts an arc there, which needs none
- A drawing with several areas is refused. Sweep each area on its own and join the solids

## Tubes and pipes

- `SweepWall::Inside` takes the outline as the outside of a tube, and `Outside` as its passage. The wall is measured square to the surface
- `Solid::pipe` joins arms, and leaves one passage through all of them. An arm has to start inside of another one, or end with it.
  `rounded_pipe` also rounds the crotches

## Leaning walls and lofts

- `extrude_shaped` twists, scales and leans a prism, and `extrude_beveled` takes the edges off both ends
- `punch` cuts a drawing into a part, with walls that lean by `draft`. The hole gets narrower on the way down, or wider for a negative angle
- `draft` tilts faces that are there, for a mold. They turn around the line where they meet the neutral plane, and keep their names
- `Solid::loft` goes through drawings on planes, such as `Plane::level(mm(25.0))`, with straight walls unless you ask for smooth ones. It
  finds which corners belong together. Smooth walls may swell past the outlines by as much as you allow, and are refused
  beyond that. [surfaces.md](surfaces.md) has lofts that follow guides

## Around and between solids

- `Solid::hull` is the smallest solid without dents around several others, and `grown_by` what one covers while it moves through another
- `Solid::polyhedron` takes points and flat faces, and `halved` cuts along a plane and gives both sides
- `split_lap` cuts a wall in two, flat or bent, and leaves a tongue on one piece to glue the other one on
