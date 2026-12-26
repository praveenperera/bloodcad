//! Slots, and what looks like one

use feruscad_kernel::{
    Affine, Direction, FeatureKind, Loop, ORIGIN, OutlineShape, Path, RowEnd, Solid, Surface, V3,
    v2, v3,
};

use super::super::support::{around, assert_at, assert_near, stood};
use super::parts::{LEVEL, SLOPED, any, bar, cube, joined, only, pin, prism, rod, row_of, without};

/// What the only slot of a solid says about itself
struct Slot {
    width: f64,
    length: f64,
    depth: f64,
    open: bool,
    at: V3,
    ends: [RowEnd; 2],
}

fn only_slot(s: &Solid) -> Slot {
    let f = only(s, any().slots());
    let FeatureKind::Slot {
        width,
        length,
        depth,
        open,
        ..
    } = f.kind()
    else {
        panic!("{f}")
    };
    let r = f.row().unwrap();
    assert_near(r.long.unwrap().length, length, 1e-9);
    Slot {
        width,
        length,
        depth,
        open,
        at: r.at,
        ends: r.ends,
    }
}

fn has_slot(s: &Solid) -> bool {
    let t = s.topology().unwrap();
    t.features().find(&any().slots()).unwrap().count() > 0
}

#[test]
fn a_slot_has_its_width_length_and_depth() {
    let plate = stood(50.0, 30.0, 4.0);
    let deep = only_slot(
        &plate
            .cut(&bar(31.0, 6.0, 40.0, v3(22.5, 15.0, 2.0)))
            .unwrap(),
    );
    // one with a floor has two level ends
    assert_eq!(deep.ends, LEVEL);
    assert!(!deep.open);
    assert_near(deep.width, 6.0, 1e-6);
    assert_near(deep.length, 31.0, 1e-6);
    assert_near(deep.depth, 2.0, 1e-6);
    assert_at(deep.at, v3(22.5, 15.0, 4.0), 1e-6);
}

#[test]
fn a_slot_around_the_corner_of_a_box_is_no_slot_between_its_two_ends() {
    // one half circle ends in the wall toward x, and the other in the one toward y
    let shell = stood(30.0, 30.0, 20.0)
        .cut(&cube([24.0, 24.0, 30.0], [3.0, 3.0, -5.0]))
        .unwrap();
    let s = without(
        &shell,
        &[
            joined(&[
                cube([20.0, 9.0, 3.0], [20.0, -1.0, 8.5]),
                rod(1.5, 9.0, v3(20.0, -1.0, 10.0), Direction::Y),
            ]),
            joined(&[
                cube([9.0, 12.0, 3.0], [22.0, -2.0, 8.5]),
                rod(1.5, 9.0, v3(22.0, 10.0, 10.0), Direction::X),
            ]),
        ],
    );
    let t = s.topology().unwrap();
    let all = t.features();
    let slots = all.find(&any().slots()).unwrap();
    assert_eq!(slots.count(), 2);
    for f in slots.as_slice() {
        let FeatureKind::Slot {
            width,
            depth,
            open: true,
            ..
        } = f.kind()
        else {
            panic!("{f}")
        };
        assert_near(width, 3.0, 1e-6);
        assert!(depth > 2.9);
    }
}

#[test]
fn an_open_slot_is_as_deep_as_the_plate_at_its_end() {
    // straight down through a sheet of 0.3 mm that leans by 15 degrees
    let sheet = around(12.0, 4.0, 0.3, ORIGIN)
        .moved(Affine::turn_y(-15.0))
        .unwrap();
    let cutter = joined(&[
        pin(0.35, 20.0, v3(3.0, 0.0, -10.0)),
        cube([20.0, 0.7, 20.0], [-17.0, -0.35, -10.0]),
    ]);
    let slot = only_slot(&sheet.cut(&cutter).unwrap());
    let (lean, rise) = ((6f64.sqrt() + 2f64.sqrt()) / 4.0, 2.0 - 3f64.sqrt());
    assert!(slot.open);
    assert_near(slot.width, 0.7, 1e-6);
    assert_near(slot.depth, 0.3 / lean, 1e-6);
    assert_eq!(slot.ends, SLOPED);
    // its middle is in the sheet, which is lower there than at its round end
    assert_near(slot.at.x, 3.35 - slot.length / 2.0, 1e-6);
    assert_near(slot.at.z, slot.at.x * rise + 0.15 / lean, 1e-6);
    // out of the floor of a tray and up its side, as one cut
    let tray = stood(30.0, 30.0, 20.0)
        .cut(&cube([24.0, 24.0, 30.0], [3.0, 3.0, 3.0]))
        .unwrap();
    let up = joined(&[
        cube([20.0, 3.0, 12.0], [-9.0, 13.5, -1.0]),
        pin(1.5, 5.0, v3(11.0, 15.0, -1.0)),
    ]);
    let slot = only_slot(&tray.cut(&up).unwrap());
    assert_near(slot.length, 12.5, 1e-6);
    assert_near(slot.depth, 3.0, 1e-6);
    assert_at(slot.at, v3(6.25, 15.0, 3.0), 1e-6);
}

#[test]
fn an_open_slot_is_as_long_as_both_of_its_walls() {
    // at a corner that is cut off, one wall is shorter
    let plate = stood(30.0, 20.0, 4.0)
        .cut(&cube([10.0, 30.0, 10.0], [-6.0, 10.0, -3.0]))
        .unwrap();
    let tool = joined(&[
        cube([20.0, 4.0, 10.0], [-5.0, 8.0, -3.0]),
        pin(2.0, 10.0, v3(15.0, 10.0, -3.0)),
    ]);
    assert_near(only_slot(&plate.cut(&tool).unwrap()).length, 13.0, 1e-6);
}

#[test]
fn holes_and_grooves_in_the_walls_of_an_open_slot_do_not_end_it() {
    // a fork with a pin through both of its arms
    let gap = joined(&[
        rod(3.0, 40.0, v3(10.0, -10.0, 15.0), Direction::Y),
        cube([6.0, 40.0, 40.0], [7.0, -10.0, 15.0]),
    ]);
    let hole = rod(3.0, 60.0, v3(-20.0, 10.0, 30.0), Direction::X);
    let slot = only_slot(&without(&stood(20.0, 20.0, 40.0), &[gap, hole]));
    assert_near(slot.length, 28.0, 1e-6);
    assert_near(slot.depth, 20.0, 1e-6);
    assert_near(slot.at.x, 10.0, 1e-6);
    assert_near(slot.at.z, 26.0, 1e-6);
    // down a step of the plate, where the wall gets lower
    let tool = joined(&[
        pin(3.0, 40.0, v3(10.0, 15.0, -10.0)),
        cube([60.0, 6.0, 40.0], [10.0, 12.0, -10.0]),
    ]);
    let slot = only_slot(&stepped_plate().cut(&tool).unwrap());
    assert_near(slot.length, 43.0, 1e-6);
    assert_near(slot.at.x, 28.5, 1e-6);
}

fn stepped_plate() -> Solid {
    joined(&[stood(20.0, 30.0, 10.0), stood(50.0, 30.0, 4.0)])
}

#[test]
fn a_slot_over_the_step_of_a_plate_has_an_uneven_end() {
    let tool = bar(31.0, 6.0, 40.0, v3(22.5, 15.0, -10.0));
    let slot = only_slot(&stepped_plate().cut(&tool).unwrap());
    assert_near(slot.length, 31.0, 1e-6);
    let mut ends = slot.ends;
    ends.sort_by_key(|&e| e == RowEnd::Level);
    assert_eq!(ends, [RowEnd::Uneven, RowEnd::Level]);
}

#[test]
fn a_cut_that_gets_wider_is_a_pocket_and_each_of_its_round_ends_has_a_row() {
    // two circles and the lines that touch both, as for the arm of a servo
    let (small, large, gap) = (3.0, 4.0, 20.0_f64);
    let sine = (large - small) / gap;
    let side = (1.0 - sine * sine).sqrt();
    let mut arm = Path::start(v2(20.0 - small * sine, 15.0 - small * side)).unwrap();
    arm.line_to(v2(40.0 - large * sine, 15.0 - large * side))
        .unwrap();
    arm.arc_through(
        v2(40.0 + large, 15.0),
        v2(40.0 - large * sine, 15.0 + large * side),
    )
    .unwrap();
    arm.line_to(v2(20.0 - small * sine, 15.0 + small * side))
        .unwrap();
    arm.arc_through(
        v2(20.0 - small, 15.0),
        v2(20.0 - small * sine, 15.0 - small * side),
    )
    .unwrap();
    let tool = prism(arm.close().unwrap(), 0.0, 5.0, ORIGIN);
    let s = stood(60.0, 30.0, 5.0).cut(&tool).unwrap();
    assert!(!has_slot(&s));
    let t = s.topology().unwrap();
    let all = t.features();
    let pocket = all.one(&any().pockets()).unwrap().number();
    for (radius, x) in [(small, 20.0), (large, 40.0)] {
        let end = all
            .nearest(&any().with_radius(radius), v3(x, 15.0, 0.0))
            .unwrap();
        let r = end.row().unwrap();
        assert!(r.open.is_none() && r.features.contains(&pocket));
        assert_near(r.steps[0].from, radius, 1e-6);
        assert_near(r.around, 180.0, 8.0);
    }
}

#[test]
fn a_pocket_with_one_round_side_is_no_open_slot() {
    let shape = joined(&[
        pin(5.0, 10.0, v3(15.0, 15.0, 5.0)),
        cube([12.0, 10.0, 10.0], [15.0, 10.0, 5.0]),
    ]);
    let s = stood(50.0, 30.0, 10.0).cut(&shape).unwrap();
    assert!(!has_slot(&s));
    let f = only(&s, any().pockets());
    let FeatureKind::Pocket {
        shape: OutlineShape::Other { width, length, .. },
        ..
    } = f.kind()
    else {
        panic!("{f}")
    };
    assert_near(width, 10.0, 1e-6);
    assert_near(length, 17.0, 1e-6);
    let r = f.row().unwrap();
    assert!(r.open.is_none());
    assert_near(r.length(), 5.0, 1e-6);
}

#[test]
fn a_pocket_that_a_slanted_wall_closes_is_no_open_slot() {
    let mut path = Path::start(v2(10.0, 8.0)).unwrap();
    path.line_to(v2(20.0, 8.0)).unwrap();
    path.line_to(v2(22.0, 12.0)).unwrap();
    path.line_to(v2(10.0, 12.0)).unwrap();
    path.arc_through(v2(8.0, 10.0), v2(10.0, 8.0)).unwrap();
    let tool = prism(path.close().unwrap(), 0.0, 5.0, ORIGIN);
    let s = stood(40.0, 20.0, 10.0).cut(&tool).unwrap();
    assert!(!has_slot(&s));
    let pocket = only(&s, any().pockets()).kind();
    assert!(matches!(pocket, FeatureKind::Pocket { depth, .. } if (depth - 5.0).abs() < 1e-6));
}

#[test]
fn the_row_of_a_slot_ends_where_its_axis_meets_a_slope() {
    let roof = around(80.0, 80.0, 40.0, v3(15.0, 20.0, 40.0))
        .moved(Affine::turn_x(20.0))
        .unwrap();
    let wedge = stood(30.0, 40.0, 30.0).cut(&roof).unwrap();
    let outline = Loop::soft_rectangle(12.0, 4.0, 2.0, 2.0).unwrap();
    let tool = prism(outline, 90.0, 60.0, v3(15.0, 14.0, -10.0));
    let s = wedge.cut(&tool).unwrap();
    let slot = only_slot(&s);
    assert_eq!(slot.ends[0], RowEnd::Sloped);
    let t = s.topology().unwrap();
    let slopes: Vec<(V3, V3)> = t
        .faces()
        .iter()
        .filter_map(|f| match f.surface() {
            Surface::Flat { through, outward } => Some((through, outward.vector())),
            _ => None,
        })
        .filter(|(_, out)| out.z > 0.5 && out.z < 0.99)
        .collect();
    let [(through, out)] = slopes[..] else {
        panic!("{slopes:?}")
    };
    assert_near((slot.at - through).dot(out), 0.0, 1e-6);
    assert_near(row_of(&s, any().slots()).length(), slot.at.z, 1e-6);
}

#[test]
fn the_row_of_a_slot_goes_as_far_as_a_round_wall_does() {
    let tube = pin(10.0, 30.0, ORIGIN)
        .cut(&pin(8.0, 30.0, ORIGIN))
        .unwrap();
    // a bar along z that goes out of one side of the tube
    let tool = bar(10.0, 4.0, 20.0, ORIGIN)
        .moved(Affine::turn_y(90.0).then(Affine::shift(v3(0.0, 0.0, 14.0))))
        .unwrap();
    let r = row_of(&tube.cut(&tool).unwrap(), any().slots());
    // from the round wall at y = 0 to the inner one at y = 2
    assert_near(r.length(), 10.0 - 60.0f64.sqrt(), 0.02);
    assert_eq!(r.ends[0], RowEnd::Uneven);
}
