//! The hinge of a box that is 60 mm deep, for one kind of pin after the other

use bloodcad_kernel::{
    BoxHingeSizes, BoxHingeSpec, HingePin, SnapLatchSpec, box_hinge, snap_latch,
};

use super::super::*;
use super::latches::tested;
use super::refusals::said;

const FIRST: JointHalf = JointHalf::First;
const SECOND: JointHalf = JointHalf::Second;
const SNAPS: HingePin = HingePin::Snaps {
    allowed_strain: 0.02,
};

fn deep(pin: f64, held: HingePin) -> BoxHingeSpec {
    let sizes = BoxHingeSizes {
        length: 40.0,
        height: 60.0,
        lid: 2.0,
        pin,
    };
    BoxHingeSpec::new(sizes, held)
}

fn every_pin() -> [BoxHingeSpec; 4] {
    [
        deep(4.0, SNAPS),
        deep(1.75, HingePin::Filament),
        deep(3.0, HingePin::Pressed { by: 0.1 }),
        deep(3.0, HingePin::Screw { hole: 2.5 }),
    ]
}

/// A box of 50 x 30 mm around it, 5 mm longer than the hinge on both sides, and its lid with a lip
fn deep_box(spec: BoxHingeSpec) -> Joint {
    let tray = boxed(50.0, 30.0, spec.height, v3(-5.0, -30.0, 0.0))
        .cut(&boxed(46.0, 26.0, spec.height, v3(-3.0, -28.0, 2.0)))
        .unwrap();
    let lid = boxed(50.0, 30.0, spec.lid, v3(-5.0, 0.0, 0.0))
        .union(&boxed(45.0, 24.0, spec.lid + 2.0, v3(-2.5, 3.0, 0.0)))
        .unwrap();
    let j = box_hinge(spec).unwrap();
    j.join(FIRST, &tray)
        .and_then(|j| j.join(SECOND, &lid))
        .unwrap()
}

#[track_caller]
fn assert_opens_and_shuts(spec: BoxHingeSpec) {
    let j = deep_box(spec);
    assert_verdict(&j, "ok");
    let t = j.travel().unwrap();
    assert_eq!((t.from, t.to), (180.0, 0.0));
    // the shut lid is level, 0.25 mm above the rim, and covers the box
    let shut = placed(&j).bounds();
    assert_near(shut.low.y, -30.0, 1e-9);
    assert_near(shut.high.z, 62.25, 0.001);
    // the pin has as much play, so the lid comes to lie on the whole rim before the pin stops it
    let down = placed(&j).moved(shift(0.0, 0.0, -0.25)).unwrap();
    let pin = j.extra().unwrap();
    let pin = pin.solid.moved(pin.place.map()).unwrap();
    assert!(shared_volume(&down, j.first()) < 1e-6);
    assert!(gap(&down, j.first()) < 1e-6);
    assert!(gap(&down, &pin) > 0.005);
    // open, it lies level behind the box
    let open = j.second().moved(t.at(180.0).map()).unwrap().bounds();
    assert!(open.low.y > 0.0);
    let round = sin_cos_degrees(67.5).0;
    let reach = 30.0 + 2.0 * (spec.pin / 2.0 + 2.06) / round + 0.5;
    assert_near(open.high.y, reach, 1e-9);
}

#[test]
fn a_printed_pin_holds_the_lid_of_a_deep_box_which_shuts_on_the_rim() {
    assert_opens_and_shuts(every_pin()[0]);
}

#[test]
fn filament_holds_the_lid_of_a_deep_box_which_shuts_on_the_rim() {
    assert_opens_and_shuts(every_pin()[1]);
}

#[test]
fn a_pressed_pin_holds_the_lid_of_a_deep_box_which_shuts_on_the_rim() {
    assert_opens_and_shuts(every_pin()[2]);
}

#[test]
fn a_screw_holds_the_lid_of_a_deep_box_which_shuts_on_the_rim() {
    assert_opens_and_shuts(every_pin()[3]);
}

#[test]
fn both_halves_of_a_box_hinge_and_its_printed_pin_need_no_supports() {
    for spec in every_pin() {
        let j = box_hinge(spec).unwrap();
        let halves = [j.first(), j.second()];
        for s in halves {
            assert_on_bed(s, &format!("half with {:?}", spec.held));
        }
        let roofs: f64 = halves.iter().map(|s| s.overhang(steep())).sum();
        // nothing but the level roofs of the holes, whose width is 0.83 times the radius
        let hole = spec.pin / 2.0 + 0.26;
        let least = 0.8 * 2.0 * EIGHTH * hole * 35.0;
        let most = 2.0 * EIGHTH * (hole + 0.6) * 40.0;
        assert!(least < roofs && roofs < most, "{roofs}");
    }
    let j = box_hinge(deep(4.0, SNAPS)).unwrap();
    let pin = &j.extra().unwrap().solid;
    assert!(pin.overhang(steep()) < 1e-6);
    assert_eq!(pin.shell_count(), 1);
    assert!(pin.bed_contact() > 60.0);
    let strain = j.bend().unwrap().strain;
    assert!(0.019 < strain && strain <= 0.02, "{strain}");
}

/// Everything that takes away the hold of a pin, or gets in its way
#[track_caller]
fn assert_lost_holds_are_found(spec: BoxHingeSpec) {
    let j = box_hinge(spec).unwrap();
    let cut = |half, shape: &Solid| j.cut(half, shape).unwrap();
    // the wall of 1.8 mm around the hole ends flush with the lid, 62.25 mm above the bed
    let barrel = spec.pin / 2.0 + 0.26 + 1.8;
    let axis = v3(0.0, barrel / sin_cos_degrees(67.5).0 + 0.25, 62.25 - barrel);
    // a slot behind the last knuckle or the first one, and one between lid and knuckle. What is
    // loose holds nothing
    for x in [26.0, -1.0] {
        let off = cut(FIRST, &boxed(15.0, 0.5, 70.0, v3(x, 0.1, 0.0)));
        assert_eq!(off.first().bodies().unwrap().len(), 2);
        assert_verdict(&off, "First in pieces");
    }
    let off = cut(SECOND, &boxed(60.0, 0.1, 70.0, v3(-10.0, -0.2, -1.0)));
    assert_verdict(&off, "Second in pieces");
    // both knuckles or one of them open from above, where the lid takes a loose pin along, or tilts
    // it
    for (from, to) in [(-10.0, 60.0), (-10.0, 20.0), (20.0, 60.0)] {
        let open = boxed(to - from, 30.0, 20.0, v3(from, 0.1, axis.z));
        assert_verdict(&cut(FIRST, &open), "falls out");
    }
    // the same with a slot that leaves the box or the lid at a slant, just wide enough for the pin
    let slant = |wide: f64, angle: f64, at: V3| {
        boxed(60.0, 20.0, wide, v3(-10.0, 0.0, -wide / 2.0))
            .moved(Affine::turn_x(angle).then(Affine::shift(at)))
            .unwrap()
    };
    for angle in [45.0, 65.0, 127.0] {
        let wide = spec.pin + 0.02;
        assert_verdict(&cut(FIRST, &slant(wide, angle, axis)), "falls out");
        // the lid prints with its axis on the other side of its edge, and as high as the barrel
        let there = v3(0.0, -axis.y, barrel);
        assert_verdict(&cut(SECOND, &slant(wide, angle, there)), "falls out");
        // one that is clearly narrower than the pin keeps it. A printed pin turns its flat to it
        if matches!(spec.held, HingePin::Snaps { .. } | HingePin::Filament) {
            assert_verdict(&cut(FIRST, &slant(0.75 * spec.pin, angle, axis)), "ok");
        }
    }
    // a thin wall across the hole
    let wall = round(barrel - 0.5, 0.8, v3(35.0, axis.y, axis.z), Direction::X);
    assert_verdict(&j.join(FIRST, &wall).unwrap(), "blocked 1");
    // a block closes the hole of the last knuckle
    let block = boxed(12.0, 5.0, 5.0, v3(28.0, axis.y - 2.5, axis.z - 2.5));
    assert_verdict(&j.join(FIRST, &block).unwrap(), "blocked 1");
    // the step behind the prongs, the thread, and the narrow end of the hole. Melted filament has
    // nothing to hold on to but the last knuckle
    let gone = match spec.held {
        HingePin::Filament => boxed(12.0, 30.0, 20.0, v3(28.0, 0.1, 48.0)),
        _ => round(3.5, 14.0, v3(27.0, axis.y, axis.z), Direction::X),
    };
    assert_verdict(&cut(FIRST, &gone), "falls out");
}

#[test]
fn a_printed_pin_that_lost_its_hold_falls_out() {
    assert_lost_holds_are_found(every_pin()[0]);
}

#[test]
fn filament_that_lost_its_hold_falls_out() {
    assert_lost_holds_are_found(every_pin()[1]);
}

#[test]
fn a_pressed_pin_that_lost_its_hold_falls_out() {
    assert_lost_holds_are_found(every_pin()[2]);
}

#[test]
fn a_screw_that_lost_its_hold_falls_out() {
    assert_lost_holds_are_found(every_pin()[3]);
}

#[test]
fn your_own_parts_in_the_way_of_a_box_hinge_are_found() {
    let j = deep_box(deep(1.75, HingePin::Filament));
    // a stop behind the box holds the lid up before it is level, but not one that is 1.6 mm lower
    for (top, want) in [(57.5, "jams at 180.00"), (55.9, "ok")] {
        let stop = boxed(50.0, 31.0, 2.0, v3(-5.0, -1.0, 45.0))
            .union(&boxed(50.0, 2.0, top - 45.0, v3(-5.0, 28.0, 45.0)))
            .unwrap();
        assert_verdict(&j.join(FIRST, &stop).unwrap(), want);
    }
    // a rib beside the hinge is in the way of the pin
    let rib = boxed(2.0, 12.0, 60.0, v3(-5.0, -1.0, 0.0));
    assert_verdict(&j.join(FIRST, &rib).unwrap(), "blocked 1");
}

#[test]
fn a_box_hinge_refuses_what_cannot_hold_or_print() {
    let snaps = deep(4.0, SNAPS);
    let screw = |pin, hole| BoxHingeSpec {
        pin,
        held: HingePin::Screw { hole },
        ..snaps
    };
    let weak = HingePin::Snaps {
        allowed_strain: 0.001,
    };
    for (spec, want) in [
        (BoxHingeSpec { pin: 2.8, ..snaps }, "small pin"),
        (BoxHingeSpec { wall: 1.2, ..snaps }, "small wall"),
        (
            BoxHingeSpec {
                length: 8.0,
                ..snaps
            },
            "small length of a knuckle",
        ),
        (
            BoxHingeSpec {
                held: weak,
                ..snaps
            },
            "small length",
        ),
        (
            BoxHingeSpec {
                lid: 3.0,
                ..deep(1.75, HingePin::Filament)
            },
            "large lid",
        ),
        // the head of an M5 screw would meet the wall of a longer box
        (screw(5.0, 4.2), "small wall"),
        (
            BoxHingeSpec {
                height: 4.0,
                ..snaps
            },
            "small height",
        ),
        (
            BoxHingeSpec {
                knuckles: 4,
                ..snaps
            },
            "bad knuckles",
        ),
        (screw(4.0, 4.0), "large hole of the screw"),
        (
            BoxHingeSpec {
                held: HingePin::Pressed { by: 0.0 },
                ..snaps
            },
            "small press",
        ),
    ] {
        assert_eq!(said(box_hinge(spec)), want, "{spec:?}");
    }
    assert_verdict(
        &deep_box(BoxHingeSpec {
            wall: 1.9,
            ..screw(5.0, 4.2)
        }),
        "ok",
    );
}

#[test]
fn a_hinge_that_is_too_short_for_its_prongs_says_how_long_it_has_to_be() {
    use bloodcad_kernel::JointError;
    let short = BoxHingeSpec {
        length: 26.0,
        wall: 2.5,
        ..deep(12.0, SNAPS)
    };
    let Err(JointError::TooSmall {
        name: "length",
        least,
        ..
    }) = box_hinge(short)
    else {
        panic!("{}", said(box_hinge(short)))
    };
    assert!((27.0..28.0).contains(&least), "{least}");
    let longer = BoxHingeSpec {
        length: least + 0.001,
        ..short
    };
    assert_eq!(said(box_hinge(longer)), "made");
}

#[test]
fn the_pin_of_a_hinge_for_two_flat_parts_holds_in_every_way_too() {
    for BoxHingeSpec { pin, held, .. } in every_pin() {
        let flat = HingeSpec::new(HingeSizes {
            length: 40.0,
            pin,
            leaf: 10.0,
            thickness: 2.0,
        });
        assert_verdict(&pin_hinge(flat, Some(held)).unwrap(), "ok");
    }
}

#[test]
fn past_level_a_box_hinge_goes_on_until_its_lid_meets_the_slopes() {
    for (spec, least) in [(every_pin()[0], 230.0), (every_pin()[1], 225.0)] {
        let j = deep_box(spec);
        let past = j.travel().unwrap().clone().with_range(180.0, 270.0);
        let end = met(&j.motion(&past).unwrap()).unwrap();
        assert!(least < end && end < least + 15.0, "{end}");
    }
}

#[test]
fn a_latch_reaches_over_a_lid_that_has_slid_back_with_its_loose_pin() {
    let latch = snap_latch(SnapLatchSpec {
        height: 32.3,
        ..tested()
    })
    .unwrap();
    let front = there(0.0, -30.0, 0.0);
    let with_latch = |spec| deep_box(spec).with_latch(&latch, front).unwrap();
    // the pin slides by the clearance in the box, and the lid by as much on the pin. 0.3 mm of the
    // grip have to be left
    for (clearance, want) in [(0.25, "ok"), (0.3, "open at 1")] {
        let height = 30.3 - clearance;
        let spec = BoxHingeSpec {
            height,
            clearance,
            ..deep(4.0, SNAPS)
        };
        assert_verdict(&with_latch(spec), want);
    }
    // a screw does not slide in its thread
    let screw = deep(3.0, HingePin::Screw { hole: 2.5 });
    let spec = BoxHingeSpec {
        height: 30.0,
        clearance: 0.3,
        ..screw
    };
    assert_verdict(&with_latch(spec), "ok");
}
