# Joints

Hinges, snap fits, slides, latches, ball joints, bayonets and pockets for bought parts. Each one takes a few sizes and gives both halves
the way they print, with proof that they go together, move and hold. For parts that you design on your own, use a `Motion` as in
[mechanisms.md](mechanisms.md).

```rust
use feruscad::{
    FaultCode, HingeOptions, HingeSizes, NutOptions, Part, Point3, Pressure, Solid, SnapFitOptions,
    SnapFitSizes, SnapLatchOptions, SnapLatchSizes, SpringMaterial, mm,
};

/// A box by its size and its low corner, in mm
fn boxed(size: [f64; 3], corner: [f64; 3]) -> feruscad::Result<Solid> {
    let [x, y, z] = [0, 1, 2].map(|k| mm(corner[k] + size[k] / 2.0));
    Solid::block(mm(size[0]), mm(size[1]), mm(size[2]), Point3::new(x, y, z))
}

fn main() -> feruscad::Result<()> {
    // a flat box for cards that prints in one piece with its lid. The axis is halfway up the shut box
    let hinge = HingeOptions::new(HingeSizes {
        length: mm(92.0),
        pin: mm(8.0),
        leaf: mm(12.0),
        thickness: mm(2.0),
    });
    let hinge = HingeOptions { wall: mm(2.2), knuckles: 5, clearance: mm(0.3), ..hinge }.print_in_place()?;
    // your own parts lie on the bed too, and overlap the leaves
    let tray = boxed([92.0, 61.0, 10.1], [0.0, -69.0, 0.0])?.cut(&boxed([88.0, 57.0, 10.0], [2.0, -67.0, 2.0])?)?;
    let lid = boxed([92.0, 61.0, 2.0], [0.0, 8.0, 0.0])?;
    let whole = hinge.join_first(&tray)?.join_second(&lid)?;

    // a latch that a finger opens. Strain and stiffness are in the data sheet of the filament
    let material = SpringMaterial { allowed_strain: 0.02, modulus: Pressure::mpa(2400.0) };
    let sizes = SnapLatchSizes {
        length: mm(26.0),
        thickness: mm(1.6),
        height: mm(12.4),
        lid: mm(2.0),
        grip: mm(0.9),
    };
    let latch = SnapLatchOptions::new(sizes, material).make()?;
    // the front wall is at y = -69
    let whole = whole.with_latch(&latch, Point3::new(mm(17.0), mm(-69.0), mm(0.0)))?;

    // the lid opens with the arm pulled out, keeps its clearance all the way, and stays shut
    whole.check()?;
    // the nose goes aside by its grip and the clearance
    assert!((latch.joint.bend().unwrap().by - mm(1.1)).abs() < mm(1e-9));
    // both halves are one part of a design, as they print at once
    let part = Part::new("card-box", &whole.first().join(&whole.second())?)?;
    assert_eq!(part.bodies().len(), 1);

    // a hook with a web on its side can no longer bend
    let hook = SnapFitOptions::new(SnapFitSizes {
        length: mm(18.0),
        thickness: mm(1.6),
        width: mm(6.0),
        grip: mm(1.0),
        allowed_strain: 0.02,
    })
    .make()?;
    let stiff = hook.join_first(&boxed([9.0, 1.6, 3.0], [-1.0, 0.0, 5.0])?)?;
    assert_eq!(stiff.check().unwrap_err().code, FaultCode::SpringBlocked);

    // a block with a slot for an M4 nut, cut from the top
    let nut = NutOptions::hex(mm(4.0))?.make()?;
    let down = Point3::new(mm(0.0), mm(0.0), mm(14.0) - nut.top);
    let block = boxed([20.0, 15.0, 14.0], [-10.0, 0.0, 0.0])?.cut(&nut.cutter.moved(down)?)?;
    assert!(block.volume() < boxed([20.0, 15.0, 14.0], [0.0; 3])?.volume());
    Ok(())
}
```

| Call | Makes | How it prints |
| --- | --- | --- |
| `HingeOptions::print_in_place` | Two leaves that fold by 180 degrees, with cones for a pin | Flat and open, in one piece |
| `HingeOptions::with_pin` | The same with a pin that snaps in, a piece of filament, a metal pin or a screw | All three flat |
| `HingeOptions::with_glued_pin` | The same with a pin that only glue holds | All three flat |
| `BoxHingeOptions` | A hinge between a box of any depth and its flat lid | The box upright, the lid flat |
| `FlatHingeOptions` | Two flat bars that turn beside each other by up to about 90 degrees | Flat, in one piece |
| `SnapFitOptions` | A beam with a hook, and a housing with a ledge | On their sides, with the layers along the beam |
| `SnapTongueOptions` | A tongue for your plate, and a window to cut from your wall | Upright, with the layers across the tongue |
| `SnapRingOptions` | A plug with a bead, and a cap that snaps on and turns | Upright, the cap with its opening up |
| `SnapLatchOptions` | A spring arm that keeps a hinged lid shut, for `with_latch` | Beside your wall, with the layers along the arm |
| `DovetailOptions` | A rail, and a slider that stops at one end | Flat, the slider with its slot up |
| `BoltLatchOptions` | A bolt in its housing, and a keeper | Flat, the bolt in place |
| `BallJointOptions` | A socket with fingers, and a ball on a stem | The socket with its opening up, the stem up |
| `BayonetOptions` | A plug with lugs, and a cap that turns to lock | Upright, the cap with its opening up |
| `ScrewLidOptions` | The neck of a jar with a thread, and a lid that screws on | Upright, the lid with its opening up |
| `InsertOptions`, `NutOptions`, `BearingOptions` | A `Pocket` with a `cutter` for your own part | The pocket opens upward |

## The two halves

- `first` stays and `second` moves. Both lie on z = 0 and need no supports. `place` puts the second one where it belongs in the first
- `extra` is a third part, such as a pin or a keeper. For a split bearing seat it is the other half of the housing
- `join_first`, `join_second`, `cut_first` and `cut_second` change a half the way it prints. Do not turn a half over
- `way_in` tells how the halves go together, `travel` how they move then, and `holds` where they cannot leave each other. A ball joint
  has a `swing` instead of a `travel`, as it goes many ways
- `motion` gives one movement of the joint as a `Motion`, for what else is beside it. `assembly` gives all parts in place

## What the check proves

`check` covers the whole way and not some places of it. Call it again once all of your own parts are on.

- The halves go together, bent if they have to bend. They come straight from outside of all that is on the first half, so nothing gets into
  a room without a door. A pin goes in last, from outside too, and stays in unless it needs glue. It may turn with either half
- All parts keep `clearance` over the whole travel, and no hold gives way. That is all that these joints do:

| Joint | What is proven |
| --- | --- |
| Hinges | From flat open to folded, 180 degrees. Nothing of the joint stops the halves there, only your own parts do |
| Box hinge | From open by 180 degrees to shut. The joint lets the lid fall back by up to 50 degrees more, so stop it before if that matters |
| Flat hinge | From `from` to `to`, where the joint stops |
| Snap ring | A whole turn |
| Dovetail | The whole rail, and on until the slider is off |
| Bolt | From in to out, where the joint stops |
| Ball joint | Every lean of the stem to every side up to `swing().most()`, with every turn around itself. A head that is not round counts too |
| Snap fit, tongue, bayonet, screw lid | They stay where they are after the way in |

- What springs aside finds the room for it. No part of yours is in its way out, or within 0.2 mm of it on the same half, where a printer would
  join them
- With a latch, the lid passes the arm wherever a finger or the lid pushes that. At rest the arm keeps the lid shut, even when the lid
  has slid back as far as the hinge lets it
- Each half is one piece

A fault names the joint, the place in the first half, the gap there, and what helps. Sizes that cannot work are refused before, with the
nearest one that does:

- A wall below 0.8 mm, a clearance below 0.05 mm, or below 0.2 mm where both halves print at once
- Halves that reach behind each other by less than 0.3 mm
- A part that stretches by more than the strain that you allow, and a latch that takes less than 1 N or more than 10 N

## What it does not prove

- **Strength.** `bend` tells how far a hook, a rim or a prong moves, and the strain by a formula for a straight beam or a thin ring. The
  forces of a latch come from the same formula. Prints break earlier across their layers and after many bends. Try one before you make many
- `allowed_strain` is a share, so 0.02 is 2 percent. The library knows no materials and does not guess
- The parts are rigid in between: the way in is proven with a spring at its most bent, and the room of the spring apart from that
- The prongs of a pin are proven to pass their hole, but not along the way that each one bends
- Parts go straight. A lid that jams because somebody tilts it is not found, nor what a loose joint does within its play
- `motion` covers the one movement that you give it. For a ball joint, join your parts to its halves and use `check`
- Nothing keeps a `SnapFitOptions` from sliding along its width. Use two, or a guide
- Only friction keeps a bolt, a bayonet or a screw lid shut, and only screws keep a split bearing seat together
- First layers often spread. Turn on their compensation in the slicer, or a joint that prints in place may fuse at the bed
