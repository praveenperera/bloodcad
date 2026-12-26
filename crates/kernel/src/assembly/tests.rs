use super::*;
use crate::affine::Affine;
use crate::gap::Meeting;
use crate::plane::Direction;
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cone, sphere};
use crate::test_support::{are_close, stood};
use crate::tolerance::Tolerance;
use crate::vector::{ORIGIN, V3, v3};

fn node(name: &str) -> Assembly {
    Assembly::new(name).unwrap()
}

fn placed(map: Affine) -> Placement {
    Placement::new(map).unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Placement {
    Placement::shift(v3(x, y, z)).unwrap()
}

fn centered(size: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(ORIGIN)).unwrap()
}

fn names(tree: &Assembly) -> Vec<&str> {
    tree.walk().map(|v| v.node.name()).collect()
}

#[test]
fn an_assembly_is_a_tree_of_unique_names() {
    let arm = node("arm").with_child(node("hand")).unwrap();
    let robot = node("robot").with_child(node("base-2")).unwrap();
    let robot = robot.with_child(arm).unwrap();
    assert_eq!(names(&robot), ["robot", "base-2", "arm", "hand"]);
    let depths: Vec<_> = robot.walk().map(|v| v.depth).collect();
    assert_eq!(depths, [0, 1, 1, 2]);
    let found = robot.find("arm").unwrap();
    assert_eq!((found.name(), found.children().len()), ("arm", 1));
    assert!(robot.find("leg").is_none());

    let long = "a".repeat(65);
    let bad = [
        "", "Lid", "2lid", "lid-", "lid--b", "lid.stl", "a/b", "-", "über", &long,
    ];
    for name in bad {
        let name = name.to_owned();
        assert_eq!(
            Assembly::new(&name).unwrap_err(),
            AssemblyError::BadName { name }
        );
    }
    assert!(Assembly::new(&long[1..]).is_ok());
    let taken = AssemblyError::DuplicateName {
        name: "hand".into(),
    };
    assert_eq!(
        robot.clone().with_child(node("hand")).unwrap_err(),
        taken.clone()
    );
    assert_eq!(node("hand").with_child(robot.clone()).unwrap_err(), taken);
    // only direct children can be removed, and the name is free afterwards
    let gone = AssemblyError::NoSuchNode {
        name: "hand".into(),
    };
    assert_eq!(robot.clone().without_child("hand").unwrap_err(), gone);
    let smaller = robot.without_child("arm").unwrap();
    assert_eq!(names(&smaller), ["robot", "base-2"]);
    let again = smaller.with_child(node("hand")).unwrap();
    assert_eq!(again.walk().count(), 3);
}

#[test]
fn nodes_keep_their_data_and_place_their_solids() {
    let part = node("lid")
        .with_shape(stood(1.0, 2.0, 3.0, ORIGIN))
        .with_note("material", "PLA")
        .with_note("color", "red")
        .with_note("material", "PETG")
        .with_placement(shift(3.0, 0.0, 0.0));
    let notes: Vec<_> = part.notes().collect();
    assert_eq!(notes, [("material", "PETG"), ("color", "red")]);
    assert_eq!(part.note("material"), Some("PETG"));
    assert_eq!(part.note("mass"), None);
    assert!((part.shape().unwrap().volume() - 6.0).abs() < 1e-12);
    // the parent turns the part around the origin after the part has moved
    let root = node("root").with_placement(placed(Affine::turn_z(90.0)));
    let root = root.with_child(part).unwrap();
    assert!(root.shape().is_none());
    let [lid] = &root.placed_parts().unwrap()[..] else {
        panic!("one part has a shape");
    };
    assert_eq!(lid.name, "lid");
    let b = lid.solid.bounds();
    assert!(are_close(b.low, v3(-2.0, 3.0, 0.0), 1e-12));
    assert!(are_close(b.high, v3(0.0, 4.0, 3.0), 1e-12));
}

/// How high a cone from radius 10 to 6 balances
fn lid_center(height: f64) -> f64 {
    height / 4.0 * (100.0 + 2.0 * 60.0 + 3.0 * 36.0) / (100.0 + 60.0 + 36.0)
}

#[test]
fn parts_leave_for_the_printer_on_the_bed_and_find_their_way_back() {
    // a lid that hangs upside down in the finished box prints on its side
    let hung = Affine::turn_x(180.0).then(Affine::shift(v3(0.0, 0.0, 30.0)));
    let laid = Affine::turn_y(90.0)
        .then(Affine::turn_z(30.0))
        .then(Affine::shift(v3(40.0, -20.0, 99.0)));
    let lid = node("lid")
        .with_shape(cone(10.0, 6.0, 4.0, RoundOptions::default()).unwrap())
        .with_placement(placed(hung))
        .with_print_placement(placed(laid));
    let whole = node("tin").with_placement(shift(1.0, 2.0, 3.0));
    let whole = whole.with_child(lid).unwrap();
    let [part] = &whole.print_parts().unwrap()[..] else {
        panic!("one part has a shape");
    };
    assert_eq!(part.name, "lid");
    assert_eq!(part.mesh.bounds().low.z, 0.0);
    let on_bed = part.mesh.moved(part.on_plate.map()).unwrap();
    assert_eq!(on_bed.bounds().low.z, 0.0);
    assert!((on_bed.bounds().high.z - 20.0).abs() < 0.01);
    // the axis of the cone points along x turned by 30 degrees, from the place asked for
    let c = lid_center(4.0);
    let middle = v3(40.0 + c * 0.75_f64.sqrt(), c / 2.0 - 20.0, 10.0);
    assert!(are_close(on_bed.centroid(), middle, 0.01));
    let back = part.mesh.moved(part.in_assembly.map()).unwrap();
    let want = &whole.placed_parts().unwrap()[0].solid;
    assert_eq!(back.points().len(), want.points().len());
    for (a, b) in back.points().iter().zip(want.points()) {
        assert!(are_close(*a, *b, 1e-12));
    }
}

#[test]
fn parts_that_stand_on_the_bed_together_print_where_they_are() {
    let far = node("b").with_shape(stood(2.0, 2.0, 1.0, ORIGIN));
    let tree = node("all")
        .with_placement(shift(10.0, 0.0, 0.0))
        .with_child(node("a").with_shape(stood(2.0, 2.0, 1.0, ORIGIN)))
        .and_then(|t| t.with_child(far.with_placement(shift(5.0, 1.0, 0.0))))
        .unwrap()
        .printed_together();
    let lows: Vec<V3> = tree
        .print_parts()
        .unwrap()
        .iter()
        .map(|p| p.mesh.moved(p.on_plate.map()).unwrap().bounds().low)
        .collect();
    assert_eq!(lows, [v3(10.0, 0.0, 0.0), v3(15.0, 1.0, 0.0)]);
}

/// A cup and a plug with so much room around it
fn pair(gap: f64) -> Assembly {
    let cup = stood(20.0, 20.0, 10.0, ORIGIN)
        .cut(&stood(16.0, 16.0, 9.0, v3(2.0, 2.0, 2.0)))
        .unwrap();
    let wide = 16.0 - 2.0 * gap;
    let plug = node("plug")
        .with_shape(stood(wide, wide, 5.0, ORIGIN))
        .with_placement(shift(2.0 + gap, 2.0 + gap, 4.0));
    node("tin")
        .with_child(node("cup").with_shape(cup))
        .and_then(|t| t.with_child(plug))
        .unwrap()
}

/// What a check of the clearance says, in words
fn verdict(tree: &Assembly, clearance: f64, touching: &[[&str; 2]]) -> String {
    match tree.check_clearance(clearance, touching) {
        Ok(()) => "fits".into(),
        Err(ClearanceError::Collision {
            first,
            second,
            volume,
        }) => format!("{first} {second} share {volume:.1}"),
        Err(ClearanceError::TooClose { first, second, gap }) => {
            format!("{first} {second} {gap:.4} apart")
        }
        Err(ClearanceError::Contact { first, second }) => format!("{first} {second} touch"),
        Err(ClearanceError::NoSuchPart { name }) => format!("no {name}"),
        Err(ClearanceError::BadClearance { .. }) => "bad clearance".into(),
        Err(ClearanceError::Shape(e)) => panic!("{e}"),
    }
}

/// The volume that the only two parts of a tree share
fn shared(tree: &Assembly) -> f64 {
    let [fit] = &tree.part_fits(1.0).unwrap()[..] else {
        panic!("two parts are close");
    };
    match fit.meeting {
        Meeting::Overlaps { volume } => volume,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_check_of_the_clearance_tells_what_does_not_fit() {
    let meant = [["plug", "cup"]];
    let loose = pair(0.3);
    assert_eq!(verdict(&loose, 0.3 - 1e-6, &[]), "fits");
    assert_eq!(verdict(&loose, 0.4, &[]), "cup plug 0.3000 apart");
    assert_eq!(loose.part_fits(0.1).unwrap().len(), 1);
    let gap = match loose.part_fits(1.0).unwrap()[0].meeting {
        Meeting::Apart { gap } => gap,
        other => panic!("{other:?}"),
    };
    assert!((gap - 0.3).abs() < 1e-9, "{gap}");
    // walls 0.1 mm into each other share a frame 0.1 wide, 16 to 16.2 mm around and 5 high
    let tight = pair(-0.1);
    let frame = 5.0 * (16.2 * 16.2 - 256.0);
    assert!((shared(&tight) - frame).abs() < 1e-3);
    assert_eq!(verdict(&tight, 0.0, &meant), "cup plug share 32.2");
    let snug = pair(0.0);
    assert_eq!(verdict(&snug, 0.0, &[]), "cup plug touch");
    assert_eq!(verdict(&snug, 0.2, &meant), "fits");
    // the group around both has no solid that could touch
    assert_eq!(verdict(&snug, 0.2, &[["plug", "tin"]]), "no tin");
    assert_eq!(verdict(&snug, 0.2, &[["plug", "lid"]]), "no lid");
    for bad in [f64::NAN, -0.1] {
        assert_eq!(verdict(&snug, bad, &[]), "bad clearance");
    }
    // parts far from each other need no measuring
    let far = node("far")
        .with_shape(stood(1.0, 1.0, 1.0, ORIGIN))
        .with_placement(shift(100.0, 0.0, 0.0));
    let three = loose.with_child(far).unwrap();
    assert_eq!(three.part_fits(1.0).unwrap().len(), 1);
}

/// Two blocks of `size` mm in a frame of their own, the second moved by `step` sizes, and all of it
/// turned by `around`
fn blocks(size: f64, step: V3, around: Affine) -> Assembly {
    let block = Arc::new(stood(size, size, size, ORIGIN));
    let by = step * size;
    let second = node("b")
        .with_shape(block.clone())
        .with_placement(shift(by.x, by.y, by.z));
    node("all")
        .with_placement(placed(around))
        .with_child(node("a").with_shape(block))
        .and_then(|t| t.with_child(second))
        .unwrap()
}

#[test]
fn parts_that_touch_are_neither_apart_nor_in_each_other() {
    let turned = Affine::turn_x(17.0)
        .then(Affine::turn_z(31.0))
        .then(Affine::shift(v3(5.0, -7.0, 3.0)));
    let steps = [
        v3(1.0, 0.0, 0.0),
        v3(1.0, 0.4, 0.3),
        v3(1.0, 1.0, 0.0),
        v3(1.0, 1.0, 1.0),
    ];
    for size in [1.0, 20.0, 400.0] {
        for around in [Affine::IDENTITY, turned] {
            for step in steps {
                let tree = blocks(size, step, around);
                assert_eq!(verdict(&tree, 0.0, &[]), "a b touch");
                assert_eq!(verdict(&tree, 0.2, &[["a", "b"]]), "fits");
            }
            // a gap and an overlap of 0.01 mm are told from contact at every size
            let gap = 0.01 / size;
            let apart = blocks(size, v3(1.0 + gap, 0.0, 0.0), around);
            assert_eq!(verdict(&apart, 0.0, &[]), "fits");
            let into = blocks(size, v3(1.0 - gap, 0.0, 0.0), around);
            let ratio = shared(&into) / (0.01 * size * size);
            assert!((ratio - 1.0).abs() < 1e-4);
        }
    }
}

#[test]
fn a_part_in_a_cage_is_apart_from_it_and_one_in_solid_material_is_not() {
    // a cage with walls of 0.4 mm around a ball
    let hollow = centered(10.0).cut(&centered(9.2)).unwrap();
    let round = sphere(4.0, RingOptions::default()).unwrap();
    let volume = round.volume();
    let ball = node("ball").with_shape(round);
    let cage = node("cage").with_shape(hollow);
    let cage = cage.with_child(ball.clone()).unwrap();
    assert_eq!(verdict(&cage, 0.5, &[]), "fits");
    assert_eq!(verdict(&cage, 0.7, &[]), "cage ball 0.6000 apart");
    let full = node("block").with_shape(centered(10.0));
    let full = full.with_child(ball).unwrap();
    assert!((shared(&full) - volume).abs() < 1e-6);
}

#[test]
fn a_thin_pin_is_found_in_the_wall_that_it_passes_through() {
    // no corner of one lies in the other
    let pin = crate::primitive::cylinder(
        0.05,
        40.0,
        RoundOptions {
            at: v3(0.0, 0.0, -20.0),
            axis: Direction::Z,
            centered: false,
            tolerance: Tolerance::new(0.001, 30.0).unwrap(),
        },
    )
    .unwrap();
    let wall = block(v3(30.0, 30.0, 0.05), BoxPosition::Center(ORIGIN)).unwrap();
    let tree = node("wall").with_shape(wall);
    let tree = tree.with_child(node("pin").with_shape(pin)).unwrap();
    // a disk of 0.05 mm through a wall of 0.05 mm, less what 12 or more facets cut off
    let disk = std::f64::consts::PI * 0.05 * 0.05 * 0.05;
    let found = shared(&tree);
    assert!(found < disk && found > 0.95 * disk);
}

#[test]
fn parts_of_a_rigid_node_may_touch_and_are_compared_with_all_others() {
    let cube = |name: &str, x: f64| {
        node(name)
            .with_shape(centered(2.0))
            .with_placement(shift(x, 0.0, 0.0))
    };
    let tree = |pin: f64, wall: f64| {
        let bound = node("bound").with_child(cube("plate", 0.0)).unwrap();
        let bound = bound.with_child(cube("pin", pin)).unwrap().with_rigid();
        let all = node("all").with_child(bound).unwrap();
        all.with_child(cube("wall", wall)).unwrap()
    };
    // the pin touches its plate, and only the wall needs room
    let touching = tree(2.0, 4.5);
    assert_eq!(touching.check_clearance(0.4, &[]), Ok(()));
    assert_eq!(touching.check_clearance_between_groups(0.4, &[]), Ok(()));
    // too close to the wall, which neither of the two passes
    let near = tree(2.0, 4.1);
    for found in [
        near.check_clearance(0.4, &[]),
        near.check_clearance_between_groups(0.4, &[]),
    ] {
        let Err(ClearanceError::TooClose { first, second, .. }) = found else {
            panic!("{found:?}");
        };
        assert_eq!([first, second], ["pin", "wall"]);
    }
    // an overlap in the group is told unless somebody leaves it out
    let pressed = tree(1.9, 4.5);
    let Err(ClearanceError::Collision { first, second, .. }) = pressed.check_clearance(0.4, &[])
    else {
        panic!("the overlap stays unseen");
    };
    assert_eq!([first, second], ["plate", "pin"]);
    assert_eq!(pressed.check_clearance_between_groups(0.4, &[]), Ok(()));
    // two groups do not excuse each other, and one in another one counts with that
    let two = node("all").with_child(node("one").with_child(cube("a", 0.0)).unwrap().with_rigid());
    let two = two
        .and_then(|t| t.with_child(node("two").with_child(cube("b", 2.0)).unwrap().with_rigid()));
    let two = two.unwrap();
    assert!(two.check_clearance_between_groups(0.1, &[]).is_err());
    assert_eq!(two.with_rigid().check_clearance(0.1, &[]), Ok(()));
}
