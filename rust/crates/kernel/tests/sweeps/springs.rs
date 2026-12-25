//! Springs of round and flat wire

use std::f64::consts::{PI, TAU};

use feruscad_kernel::trig::{hypot, sin_cos_degrees};
use feruscad_kernel::{
    CompressionSpec, ExtensionSpec, Hand, Solid, Spring, SpringEnds, SpringHook, SpringRise,
    SpringShape, SpringWire, SweepError, TorsionSpec, V3, Wire, compression_spring,
    extension_spring, torsion_spring, v2, v3,
};

use super::support::{STANDARD, assert_near, in_hundredths, refused, sound, tolerance};

/// Two turns of 2 mm wire that go up 5 mm each, on closed and ground ends
const PUSHED: CompressionSpec = CompressionSpec {
    wire: SpringWire::Round(2.0),
    coil: 20.0,
    shape: SpringShape::Even,
    turns: 2.0,
    rise: SpringRise::Pitch(5.0),
    ends: SpringEnds::ClosedGround,
    hand: Hand::Right,
    tolerance: STANDARD,
};

fn pulled() -> ExtensionSpec {
    ExtensionSpec {
        wire: 2.0,
        coil: 16.0,
        turns: 5.0,
        gap: 0.4,
        lower: Some(SpringHook::default()),
        upper: Some(SpringHook::default()),
        hand: Hand::Right,
        tolerance: STANDARD,
    }
}

fn pushed(spec: CompressionSpec) -> Spring {
    compression_spring(&spec).unwrap()
}

fn from_axis(p: V3) -> f64 {
    v2(p.x, p.y).len()
}

/// The volume of the coils of a closed and ground spring of round wire, by adding up upright cuts
///
/// Where coils overlap, the wider one counts
fn coil_volume(wire: f64, radius: f64, turns: f64, pitch: f64, free: f64) -> f64 {
    let fused = 0.9 * wire;
    // the rise of the wire: a closed turn, half a turn that goes over into the pitch, and the same at
    // the top
    let steps = 400;
    let h = 1.0 / f64::from(steps);
    let all = ((turns + 2.0) / h).round() as usize;
    let mut z = vec![0.0];
    for k in 0..all {
        let t = (k as f64 + 0.5) * h;
        let near = t.min(turns + 2.0 - t);
        let risen = fused + (pitch - fused) * ((near - 1.0) / 0.5).clamp(0.0, 1.0);
        z.push(z[k] + h * risen);
    }
    let low = (free - z[all]) / 2.0;
    let layers = 1500;
    let dz = free / f64::from(layers);
    let mut sum = 0.0;
    for a in 0..40 {
        for l in 0..layers {
            let at = (f64::from(l) + 0.5) * dz;
            let wide = |turn: usize| {
                let k = turn * steps as usize + a * 10 + 5;
                if k + 1 > all {
                    return 0.0;
                }
                // the wire leans, so its upright cut is a little higher than it is wide
                let lean = (z[k + 1] - z[k]) / h / (TAU * radius);
                let off = (at - low - z[k]) / (1.0 + lean * lean).sqrt();
                (wire * wire / 4.0 - off * off).max(0.0).sqrt()
            };
            let widest = (0..=(turns + 2.0) as usize).map(wide).fold(0.0, f64::max);
            sum += 2.0 * widest * dz * TAU * radius / 40.0;
        }
    }
    sum
}

#[test]
fn a_compression_spring_stands_flat_and_has_the_volume_of_its_coils() {
    let s = pushed(CompressionSpec {
        tolerance: tolerance(0.006, 7.0),
        ..PUSHED
    });
    let made = sound(s.solid());
    // rise of 2 closed turns, two halves that go over into the pitch, and one full turn, less what is
    // cut away
    let free = s.free_length();
    assert_near(free, 2.0 * 1.8 + 2.0 * 0.5 * 3.4 + 5.0 - 0.7, 1e-9);
    assert_near(made.bounds().low.z, 0.0, 1e-9);
    assert_near(made.bounds().high.z, free, 1e-9);
    let sum = coil_volume(2.0, 10.0, 2.0, 5.0, free);
    assert_near(made.volume(), sum, 0.004 * sum);
    // each end closes to a ring, and it lies flat over three quarters of a turn
    assert_eq!((made.shell_count(), made.euler()), (1, -2));
    for z in [0.05, free - 0.05] {
        assert!(made.section_area(z).unwrap() > 0.5 * 0.75 * 20.0 * PI);
    }
}

#[test]
fn springs_come_in_both_hands_with_flat_wire_and_with_the_length_that_was_asked_for() {
    let flat = CompressionSpec {
        wire: SpringWire::Flat {
            width: 3.0,
            height: 2.0,
        },
        ..PUSHED
    };
    let open = pushed(CompressionSpec {
        turns: 5.0,
        rise: SpringRise::Length(30.0),
        ends: SpringEnds::Open,
        tolerance: tolerance(0.002, 4.0),
        ..flat
    });
    let made = open.solid().unwrap();
    assert_near(made.bounds().high.z, 30.0, 1e-6);
    assert_near(made.bounds().low.z, 0.0, 1e-6);
    // 3 mm by 2 mm along five turns of a screw line
    let turn = hypot(20.0 * PI, open.pitch());
    assert_near(made.volume(), 6.0 * 5.0 * turn, 2.0);
    assert_near(open.path().length(), 5.0 * turn, 1e-4);
    assert_eq!(made.euler(), 2);
    // the coils touch at a pitch of a little over 2 mm
    assert!(open.solid_length() > 12.0 && open.solid_length() < 12.05);
    let coarse = tolerance(0.05, 15.0);
    let handed = |hand| {
        let spec = CompressionSpec {
            turns: 1.5,
            rise: SpringRise::Length(16.0),
            ends: SpringEnds::Closed,
            hand,
            tolerance: coarse,
            ..flat
        };
        pushed(spec).solid().unwrap()
    };
    let (right, left) = (handed(Hand::Right), handed(Hand::Left));
    assert_near(right.bounds().high.z, 16.0, 1e-6);
    assert_near(right.volume(), left.volume(), 1e-3);
    // the first coil climbs towards +y or towards -y
    for (s, side) in [(right, 1.0), (left, -1.0)] {
        assert_eq!(s.euler(), -2);
        assert!(s.contains(v3(0.0, 10.0 * side, 1.4)));
        assert!(!s.contains(v3(0.0, -10.0 * side, 0.4)));
    }
    let ground = pushed(CompressionSpec {
        turns: 3.0,
        rise: SpringRise::Pitch(6.0),
        ends: SpringEnds::OpenGround,
        tolerance: coarse,
        ..flat
    });
    assert_near(ground.free_length(), 18.0, 0.0);
    assert_near(ground.solid().unwrap().bounds().high.z, 18.0, 1e-9);
}

#[test]
fn an_extension_spring_hangs_from_two_open_loops() {
    let fine = tolerance(0.005, 8.0);
    let s = extension_spring(&ExtensionSpec {
        turns: 4.25,
        tolerance: fine,
        ..pulled()
    });
    let s = s.unwrap();
    let made = sound(s.solid());
    assert_eq!((made.shell_count(), made.euler()), (1, 2));
    assert_near(made.volume(), PI * s.path().length(), 0.006 * made.volume());
    // the hooks add their wire above and below the length between them
    let b = made.bounds();
    assert_near(b.high.z - b.low.z, s.free_length() + 4.0, 0.02);
    assert_near(b.low.z, 0.0, 0.02);
    // the lower loop stands across x and the upper one a quarter turn further. Both are empty in the
    // middle
    let top = b.high.z - 9.0;
    for (at, is_wire) in [
        (v3(0.0, -8.0, 9.0), true),
        (v3(0.0, 0.0, 9.0), false),
        (v3(8.0, 0.0, top), true),
        (v3(0.0, 0.0, top), false),
        (v3(0.0, 8.0, top), false),
    ] {
        assert_eq!(made.contains(at), is_wire, "{at:?}");
    }
    assert_near(s.free_length() - s.solid_length(), 4.25 * 0.4, 1e-9);
    let plain = extension_spring(&ExtensionSpec {
        turns: 3.0,
        lower: None,
        upper: None,
        ..pulled()
    });
    let plain = plain.unwrap();
    let turn = hypot(16.0 * PI, plain.pitch());
    assert_near(plain.path().length(), 3.0 * turn, 1e-4);
}

const WOUND: TorsionSpec = TorsionSpec {
    wire: SpringWire::Round(2.0),
    coil: 16.0,
    turns: 3.25,
    gap: 0.4,
    lower_leg: 25.0,
    upper_leg: 20.0,
    hand: Hand::Right,
    tolerance: STANDARD,
};

#[test]
fn the_legs_of_a_torsion_spring_leave_where_its_turns_end() {
    let s = torsion_spring(&TorsionSpec {
        tolerance: tolerance(0.005, 8.0),
        ..WOUND
    });
    let s = s.unwrap();
    let made = sound(s.solid());
    assert_eq!(made.euler(), 2);
    let path = s.path();
    assert_near(made.volume(), PI * path.length(), 0.006 * made.volume());
    let turn = hypot(16.0 * PI, s.pitch());
    assert_near(path.length(), 45.0 + 3.25 * turn, 1e-4);
    let (from, to) = (path.first_place(), path.last_place());
    assert_near(from.x, 8.0, 1e-9);
    assert_near(from.y, -25.0, 0.1);
    assert_near(to.y, 8.0, 1e-9);
    assert_near(to.x, -20.0, 0.1);
    assert_near(made.bounds().low.z, 0.0, 0.01);
    assert_near(made.bounds().high.z, s.free_length(), 0.01);
}

#[test]
fn a_spring_is_never_longer_when_its_coils_touch() {
    for ends in [
        SpringEnds::Open,
        SpringEnds::OpenGround,
        SpringEnds::Closed,
        SpringEnds::ClosedGround,
    ] {
        // coils that all but touch have next to nowhere to go
        let s = pushed(CompressionSpec {
            rise: SpringRise::Pitch(2.02),
            ends,
            ..PUSHED
        });
        let way = s.free_length() - s.solid_length();
        assert!(way > 0.0 && way < 0.04, "{way}");
    }
}

#[test]
fn coils_that_part_within_rounding_of_each_other_are_still_joined() {
    let wire = 4.637917852087698;
    let s = pushed(CompressionSpec {
        wire: SpringWire::Round(wire),
        coil: 81.29770782010776,
        turns: 2.1677162656041933,
        rise: SpringRise::Pitch(5.042608601074573),
        tolerance: tolerance(wire / 200.0, 10.0),
        ..PUSHED
    });
    let made = sound(s.solid());
    assert_eq!((made.shell_count(), made.euler()), (1, -2));
}

#[test]
fn springs_that_cannot_be_wound_are_refused() {
    let five = CompressionSpec {
        turns: 5.0,
        ..PUSHED
    };
    let touch = |pitch| SweepError::CoilsTouch { pitch, least: 2.01 };
    let tight = SweepError::TightBend {
        along: 0.0,
        radius: 1.0,
        least: 1.01,
    };
    for (spec, wanted) in [
        (
            CompressionSpec {
                rise: SpringRise::Pitch(2.0),
                ..five
            },
            touch(2.0),
        ),
        // 5 turns do not fit into 12 mm
        (
            CompressionSpec {
                rise: SpringRise::Length(12.0),
                ..five
            },
            touch(1.82),
        ),
        (CompressionSpec { coil: 2.0, ..five }, tight),
        // flat wire that is higher than the coil is around
        (
            CompressionSpec {
                wire: SpringWire::Flat {
                    width: 1.0,
                    height: 40.0,
                },
                coil: 10.0,
                turns: 3.0,
                rise: SpringRise::Pitch(50.0),
                ..PUSHED
            },
            SweepError::TooLarge,
        ),
        (
            CompressionSpec {
                turns: 0.5,
                ..PUSHED
            },
            SweepError::BadSize,
        ),
        (
            CompressionSpec {
                wire: SpringWire::Round(0.0),
                ..five
            },
            SweepError::BadSize,
        ),
    ] {
        assert_eq!(in_hundredths(refused(compression_spring(&spec))), wanted);
    }
    let wide = SpringHook {
        opening: 11.0,
        ..SpringHook::default()
    };
    for (spec, wanted) in [
        // the hook needs a bend with half the radius of the coil
        (
            ExtensionSpec {
                coil: 4.0,
                ..pulled()
            },
            tight,
        ),
        (
            ExtensionSpec {
                upper: Some(wide),
                ..pulled()
            },
            SweepError::BadSize,
        ),
        (
            ExtensionSpec {
                gap: 0.0,
                ..pulled()
            },
            SweepError::BadSize,
        ),
    ] {
        assert_eq!(in_hundredths(refused(extension_spring(&spec))), wanted);
    }
    let backward = TorsionSpec {
        lower_leg: -1.0,
        ..WOUND
    };
    assert_eq!(refused(torsion_spring(&backward)), SweepError::BadSize);
}

fn cone(top: f64) -> SpringShape {
    SpringShape::Cone { top }
}

#[test]
fn a_cone_narrows_evenly_and_stands_on_closed_ends() {
    let spec = CompressionSpec {
        coil: 30.0,
        shape: cone(16.0),
        turns: 4.0,
        rise: SpringRise::Length(40.0),
        ..PUSHED
    };
    let s = pushed(spec);
    let made = sound(s.solid());
    let b = made.bounds();
    assert_near(b.low.z, 0.0, 1e-9);
    assert_near(b.high.z, 40.0, 1e-9);
    // each closed end is a ring of its own size
    assert_near(from_axis(s.path().first_place()), 15.0, 1e-9);
    assert_near(from_axis(s.path().last_place()), 8.0, 1e-9);
    // whole turns start and end on the x axis
    assert_near(s.path().first_place().x, 15.0, 1e-9);
    assert_near(s.path().last_place().x, 8.0, 1e-9);
    assert_eq!((made.shell_count(), made.euler()), (1, -2));
    assert_near(b.high.x, 16.0, 0.05);
    // the coils of an even spring stack to the same height or higher, as no turn of it goes into
    // another
    let even = pushed(CompressionSpec {
        shape: SpringShape::Even,
        ..spec
    });
    assert!(s.solid_length() < even.solid_length() && s.solid_length() > 3.5);
    assert_near(even.free_length(), s.free_length(), 0.0);
}

/// A cone whose turns of 2 x 2 mm lie 2.5 mm inside of each other
const NESTED: CompressionSpec = CompressionSpec {
    wire: SpringWire::Flat {
        width: 2.0,
        height: 2.0,
    },
    coil: 32.0,
    shape: SpringShape::Cone { top: 12.0 },
    turns: 4.0,
    ends: SpringEnds::Open,
    ..PUSHED
};

#[test]
fn a_cone_with_open_ends_is_as_long_as_the_integral_over_its_turns() {
    let s = pushed(NESTED);
    let piece = |i: i32| {
        let r = 16.0 - 2.5 * (f64::from(i) + 0.5) / 1000.0;
        (r * r * TAU * TAU + 2.5 * 2.5 + 25.0).sqrt() / 1000.0
    };
    let sum: f64 = (0..4000).map(piece).sum();
    assert_near(s.path().length(), sum, 1e-3);
    // the same way as points that follow the turns
    let on_way = |t: f64| {
        let (a, c) = sin_cos_degrees(360.0 * t);
        let r = 16.0 - 2.5 * t;
        v3(r * c, r * a, 5.0 * t)
    };
    let line: Vec<V3> = (0..=2000).map(|i| on_way(f64::from(i) / 500.0)).collect();
    let line = Wire::lines(&line).unwrap();
    let from = s.path().first_place() - line.first_place();
    for i in 0..=40 {
        let share = f64::from(i) / 40.0;
        let off = s.path().at(share).unwrap() - from - line.at(share).unwrap();
        assert!(off.len() < 0.005);
    }
    let made = sound(s.solid());
    assert_eq!(made.euler(), 2);
    assert_near(made.volume(), 4.0 * sum, 0.01 * made.volume());
    // each turn is 2.5 mm inside of the last one and 2 mm wide, so the spring flattens to one wire
    assert_near(s.solid_length(), 2.0, 0.01);
}

#[test]
fn a_volute_winds_a_strip_into_itself() {
    // a strip 12 mm high climbs 4 mm each turn, with 0.8 mm between the turns
    let spec = CompressionSpec {
        wire: SpringWire::Flat {
            width: 1.6,
            height: 12.0,
        },
        coil: 34.0,
        shape: cone(34.0 - 2.0 * 4.0 * 2.4),
        turns: 4.0,
        rise: SpringRise::Pitch(4.0),
        ends: SpringEnds::Open,
        ..PUSHED
    };
    let s = pushed(spec);
    let made = sound(s.solid());
    assert_eq!(made.euler(), 2);
    let wanted = 1.6 * 12.0 * s.path().length();
    assert_near(made.volume(), wanted, 0.01 * wanted);
    assert_near(made.bounds().high.z, s.free_length(), 0.01);
    assert_near(s.solid_length(), 12.0, 0.05);
    // closer turns do not go into each other, and closed ends need the whole height
    for spec in [
        CompressionSpec {
            shape: cone(34.0 - 2.0 * 4.0 * 1.5),
            ..spec
        },
        CompressionSpec {
            ends: SpringEnds::Closed,
            ..spec
        },
    ] {
        let e = refused(compression_spring(&spec));
        assert!(matches!(e, SweepError::CoilsTouch { .. }), "{e:?}");
    }
}

#[test]
fn a_barrel_and_an_hourglass_have_their_size_halfway_up() {
    for (middle, ends) in [
        (30.0, SpringEnds::ClosedGround),
        (14.0, SpringEnds::ClosedGround),
        (30.0, SpringEnds::Open),
    ] {
        let s = pushed(CompressionSpec {
            shape: SpringShape::Barrel { middle },
            turns: 5.0,
            ends,
            ..PUSHED
        });
        assert_eq!(sound(s.solid()).shell_count(), 1);
        // the farthest and the nearest that the middle of the wire gets to the axis
        let points = s.path().points(STANDARD).unwrap();
        let far = |p: &V3| from_axis(*p);
        let least = points.iter().map(far).fold(f64::INFINITY, f64::min);
        let most = points.iter().map(far).fold(0.0, f64::max);
        assert_near(least, middle.min(20.0) / 2.0, 0.02);
        assert_near(most, middle.max(20.0) / 2.0, 0.02);
        // the way has no corner anywhere
        for w in s.path().curves().windows(2) {
            let turn = w[0].tangent(1.0).vector() - w[1].tangent(0.0).vector();
            assert!(turn.len() < 1e-9);
        }
    }
}

#[test]
fn shapes_that_cannot_be_wound_are_refused() {
    let shaped = |shape| {
        refused(compression_spring(&CompressionSpec {
            shape,
            turns: 4.0,
            ..PUSHED
        }))
    };
    for shape in [cone(1.9), SpringShape::Barrel { middle: 1.9 }] {
        let e = shaped(shape);
        assert!(matches!(e, SweepError::TightBend { .. }), "{e:?}");
    }
    assert_eq!(shaped(cone(0.0)), SweepError::BadSize);
    // no turn is left between the closed ends of a barrel where it could turn back
    let short = CompressionSpec {
        shape: SpringShape::Barrel { middle: 24.0 },
        turns: 1.0,
        ..PUSHED
    };
    assert_eq!(refused(compression_spring(&short)), SweepError::BadSize);
}

#[test]
fn a_ground_spring_gets_no_lower_than_its_wire() {
    // the turns go into each other, and the grinding takes only the tips
    let s = pushed(CompressionSpec {
        ends: SpringEnds::OpenGround,
        ..NESTED
    });
    assert_near(s.free_length(), 20.0, 1e-9);
    assert_near(s.solid_length(), 2.0, 1e-9);
    // half a turn is as high as its wire, and one lower than that is ground on both sides
    for (pitch, low) in [(5.0, 2.0), (3.0, 1.5)] {
        let half = pushed(CompressionSpec {
            turns: 0.5,
            rise: SpringRise::Pitch(pitch),
            ends: SpringEnds::OpenGround,
            ..PUSHED
        });
        assert_near(half.solid_length(), low, 1e-9);
    }
}

#[test]
fn turns_of_a_cone_keep_apart_where_the_spiral_leans_most() {
    // each turn is one wire further in, but a spiral comes closer to itself than that
    let spec = CompressionSpec {
        shape: cone(4.0 + 2e-3),
        turns: 4.0,
        rise: SpringRise::Pitch(0.01),
        ends: SpringEnds::Open,
        ..PUSHED
    };
    let flat = SpringWire::Flat {
        width: 1.99,
        height: 2.0,
    };
    let least = |spec: CompressionSpec| match refused(compression_spring(&spec)) {
        SweepError::CoilsTouch { least, .. } => least,
        e => panic!("{e:?}"),
    };
    assert!(least(CompressionSpec { wire: flat, ..spec }) > 1.9);
    // the pitch that is asked for in return keeps them apart
    let least = least(spec);
    assert!(least > 0.1 && least < 0.5);
    let s = pushed(CompressionSpec {
        rise: SpringRise::Pitch(least),
        ..spec
    });
    // the last two turns, where the spiral is narrowest
    let at = |i: i32| s.path().at(1.0 - f64::from(i) / 4000.0).unwrap();
    let rows: Vec<V3> = (0..1600).map(at).collect();
    let mut nearest = f64::INFINITY;
    for i in 0..400 {
        for far in &rows[i + 200..] {
            nearest = nearest.min((rows[i] - *far).len());
        }
    }
    assert!((2.0..2.03).contains(&nearest), "{nearest}");
}

#[test]
fn a_spring_is_one_body_with_flat_ends_for_every_kind_of_end() {
    let made = |ends| -> Solid { sound(pushed(CompressionSpec { ends, ..PUSHED }).solid()) };
    // open ends leave one wire, and each closed end adds a ring
    for (ends, euler) in [
        (SpringEnds::Open, 2),
        (SpringEnds::OpenGround, 2),
        (SpringEnds::Closed, -2),
    ] {
        let s = made(ends);
        assert_eq!((s.shell_count(), s.euler()), (1, euler), "{ends:?}");
    }
}
