//! Lines that would run into each other

use feruscad_kernel::{BoxPosition, Loop, Profile, Solid, Tolerance, block, extrude, v2, v3};

use crate::test_support::at;
use crate::{Drawing, Mesh, Part, Sheet, View};

#[derive(Clone, Copy, PartialEq)]
enum Front {
    Ridges,
    /// Stairs that lead away to the right
    Stairs,
}

/// A block of 40 mm, 20 mm tall, from the front
fn stepped(pitch: f64, front: Front) -> Drawing {
    let mut points = vec![v2(0.0, 0.0)];
    for i in 0..(40.0 / pitch).round() as usize {
        let x = i as f64 * pitch;
        points.extend(match front {
            Front::Stairs => [v2(x + pitch, x), v2(x + pitch, x + pitch)],
            Front::Ridges => [v2(x + pitch / 2.0, pitch / 2.0), v2(x + pitch, 0.0)],
        });
    }
    if front == Front::Ridges {
        points.push(v2(40.0, 50.0));
    }
    points.push(v2(0.0, 50.0));
    let profile = Profile::new(Loop::polygon(&points).unwrap()).unwrap();
    let mesh = Mesh::of_solid(&extrude(&profile, 20.0, Tolerance::default()).unwrap()).unwrap();
    let sheet = Sheet::new("test", vec![Part::new("block", mesh).unwrap()]);
    sheet.with_views(vec![View::Front]).draw().unwrap()
}

/// Lines from one x to another on the front, at a height
fn lines(d: &Drawing, x: [f64; 2], z: f64) -> usize {
    d.lines_between(at(x[0], 0.0, z), at(x[1], 0.0, z))
}

#[test]
fn lines_of_ridges_and_stairs_stay_while_there_is_room_between_them() {
    // one line on each top and each valley at 6, 8, ... 34 mm
    assert_eq!(lines(&stepped(4.0, Front::Ridges), [5.0, 35.0], 10.0), 15);
    assert_eq!(lines(&stepped(4.0, Front::Stairs), [5.0, 35.0], 10.0), 7);
}

#[test]
fn lines_that_would_run_into_each_other_are_left_out_but_the_border_stays() {
    for front in [Front::Ridges, Front::Stairs] {
        let fine = stepped(0.05, front);
        assert_eq!(lines(&fine, [5.0, 35.0], 10.0), 0);
        // from below the block up to its middle
        assert_eq!(
            fine.lines_between(at(20.0, 0.0, -1.0), at(20.0, 0.0, 10.0)),
            1
        );
    }
}

#[test]
fn a_pattern_looks_the_same_at_its_border_as_in_its_middle() {
    // the front is 20 mm tall, so the second walk is a few pixels below its upper edge
    let sparse = stepped(0.1, Front::Ridges);
    assert!(lines(&sparse, [5.0, 35.0], 10.0) > 350);
    assert!(lines(&sparse, [5.0, 35.0], 19.9) > 350);
    let dense = stepped(0.09, Front::Ridges);
    assert_eq!(lines(&dense, [5.0, 35.0], 10.0), 0);
    assert_eq!(lines(&dense, [0.1, 35.0], 19.9), 0);
}

#[test]
fn small_raised_letters_keep_their_lines_though_these_touch() {
    // a plate 300 mm wide with a row of 20 posts, as narrow and close as the strokes of small letters
    let mut solids = vec![
        block(
            v3(300.0, 100.0, 3.0),
            BoxPosition::Corner(at(0.0, 0.0, 0.0)),
        )
        .unwrap(),
    ];
    let place = |i: usize| 40.0 + 1.5 * i as f64;
    solids.extend((0..20).map(|i| {
        let corner = BoxPosition::Corner(at(place(i), 48.0, 2.0));
        block(v3(0.8, 3.0, 2.0), corner).unwrap()
    }));
    let mesh =
        Mesh::of_solid(&Solid::join_all(&solids.iter().collect::<Vec<_>>()).unwrap()).unwrap();
    let sheet = Sheet::new("test", vec![Part::new("posts", mesh).unwrap()]);
    let top = sheet
        .with_views(vec![View::Top])
        .with_width(900)
        .draw()
        .unwrap();
    for i in 0..20 {
        let x = place(i);
        assert_eq!(top.lines_between(at(x, 49.5, 4.0), at(x, 60.0, 4.0)), 1);
    }
}
