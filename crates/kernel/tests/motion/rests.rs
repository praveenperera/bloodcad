use std::f64::consts::PI;

use feruscad_kernel::trig::{asin, sin_cos_degrees};
use feruscad_kernel::{
    Affine, Axis, Direction, Motion, MotionError, PartPath, PartRest, Tolerance,
};

use super::super::*;

fn bolt(radius: f64, height: f64, at: V3) -> Solid {
    rough_pin(radius, height, at, Tolerance::new(0.1, 20.0).unwrap())
}

/// What `at_rest` says about a part
#[track_caller]
fn rest_of(all: &[PartRest], name: &str) -> PartRest {
    let one = all.iter().find(|r| r.name == name);
    one.unwrap_or_else(|| panic!("nobody is called {name}"))
        .clone()
}

fn lying(m: &Motion, held: &[&str]) -> Vec<PartRest> {
    m.at_rest(held, Direction::Z, 0.05).unwrap()
}

/// Where the slider of a crank of 15 mm with a rod of 50 mm is
fn slider_at(degrees: f64) -> Affine {
    let (sin, cos) = sin_cos_degrees(degrees);
    let x = 15.0 * cos + (2500.0 - 225.0 * sin * sin).sqrt() - 65.0;
    Affine::shift(v3(x, 0.0, 0.0))
}

fn rod_at(degrees: f64) -> Affine {
    let (sin, cos) = sin_cos_degrees(degrees);
    let lean = asin(15.0 * sin / 50.0) * 180.0 / PI;
    let around = Axis {
        through: v3(15.0, 0.0, 0.0),
        direction: Direction::Z,
    };
    Affine::turn(-lean, around).then(Affine::shift(v3(15.0 * cos - 15.0, 15.0 * sin, 0.0)))
}

/// A crank that pushes a slider between two rails, all modeled 0.4 mm above each other. The post
/// and the rails end at `top`
fn crank_slider(top: f64) -> Motion {
    let mut base = span((-30.0, 110.0), (-25.0, 25.0), (0.0, 5.0))
        .union(&bolt(4.0, top, ORIGIN))
        .unwrap();
    for y in [-14.3, 8.3] {
        base = base
            .union(&span((24.0, 90.0), (y, y + 6.0), (4.0, top)))
            .unwrap();
    }
    let crank = bolt(20.0, 6.0, v3(0.0, 0.0, 5.4))
        .union(&bolt(3.0, 9.2, v3(15.0, 0.0, 8.0)))
        .and_then(|c| c.cut(&bolt(4.3, 10.0, v3(0.0, 0.0, 4.0))))
        .unwrap();
    let mut rod = span((9.0, 71.0), (-6.0, 6.0), (11.8, 16.8));
    for x in [15.0, 65.0] {
        rod = rod.cut(&bolt(3.3, 10.0, v3(x, 0.0, 10.0))).unwrap();
    }
    let slider = span((53.0, 77.0), (-8.0, 8.0), (5.4, 11.4))
        .union(&bolt(3.0, 9.2, v3(65.0, 0.0, 8.0)))
        .unwrap();
    let rod_path = PartPath::new(0.0, 360.0, rod.bounds(), rod_at).unwrap();
    let slider_path = PartPath::new(0.0, 360.0, slider.bounds(), slider_at).unwrap();
    // named from the top down, so that the order says nothing about what rests on what
    Motion::new(0.0, 360.0)
        .and_then(|m| m.with_path("rod", rod, rod_path))
        .and_then(|m| m.with_path("slider", slider, slider_path))
        .and_then(|m| m.with_part("crank", crank, &[SPIN]))
        .and_then(|m| m.with_part("base", base, &[]))
        .unwrap()
}

#[test]
fn a_rod_that_sinks_onto_its_crank_hits_rails_that_it_clears_in_the_model() {
    let high = lying(&crank_slider(11.4), &["base"]);
    let rod = rest_of(&high, "rod");
    assert_near(rod.sinks, 0.8, 1e-9);
    assert_near(rod.climbs, 0.4, 1e-9);
    assert_eq!(rod.over, "base");
    // while the crank points to the side, the rod leans over a rail. Its end reaches x = 24 and
    // y = 8.3 there
    assert!(rod.value > 5.0 && rod.value < 355.0, "{rod:?}");
    assert_near(rod.place.z, 11.4, 1e-9);
    assert!(rod.place.x >= 24.0 && rod.place.y.abs() >= 8.3, "{rod:?}");
    let crank = rest_of(&high, "crank");
    assert_near(crank.sinks, 0.4, 1e-9);
    assert_near(rest_of(&high, "slider").sinks, 0.4, 1e-9);
    assert_eq!(crank.onto, "base");
    assert!(crank.climbs < 1e-9, "{crank:?}");
}

#[test]
fn with_lower_rails_the_same_rod_goes_around() {
    let low = lying(&crank_slider(10.6), &["base"]);
    assert_near(rest_of(&low, "rod").sinks, 0.8, 1e-9);
    assert!(low.iter().all(|r| r.climbs < 1e-9), "{low:?}");
}

#[test]
fn a_bump_between_two_looked_at_positions_is_found() {
    // a keel of 0.3 mm passes a rib of 0.3 mm, so they meet for 0.6 mm of the way. The positions
    // are 1.39 mm apart
    let ground = span((-10.0, 120.0), (0.0, 10.0), (0.0, 5.0))
        .union(&span((50.55, 50.85), (0.0, 10.0), (4.0, 5.2)))
        .unwrap();
    let sled = span((0.0, 10.0), (0.0, 10.0), (6.0, 8.0))
        .union(&span((0.0, 0.3), (0.0, 10.0), (5.3, 7.0)))
        .unwrap();
    let slide = against(0.0, 100.0, ("sled", &sled, &[ALONG_X]), ("ground", &ground));
    let found = rest_of(&lying(&slide, &["ground"]), "sled");
    assert_near(found.sinks, 0.3, 1e-9);
    assert_near(found.climbs, 0.2, 1e-9);
    assert!(
        found.value > 50.25 - 1e-3 && found.value < 50.85,
        "{found:?}"
    );
    assert_near(found.place.x, 50.55, 0.1);
    assert_near(found.place.z, 5.2, 1e-9);
    // a climb of 0.2 mm is fine for somebody who says so
    let fine = slide.at_rest(&["ground"], Direction::Z, 0.25).unwrap();
    let fine = rest_of(&fine, "sled");
    assert_near(fine.sinks, 0.3, 1e-9);
    assert!(fine.climbs <= 0.25, "{fine:?}");
}

#[test]
fn parts_sink_through_chains_inside_each_other_and_next_to_walls() {
    // a cage holds a block with 0.2 mm below and 0.3 mm above, and hangs 1 mm over the floor. The
    // wall touches the cage
    let cage = span((0.0, 20.0), (0.0, 20.0), (1.0, 21.0))
        .cut(&span((5.0, 15.0), (-1.0, 21.0), (5.0, 15.0)))
        .unwrap();
    let block = span((5.5, 14.5), (0.0, 20.0), (5.2, 14.7));
    let floor = span((-20.0, 40.0), (-20.0, 40.0), (-5.0, 0.0));
    let wall = span((20.0, 25.0), (0.0, 20.0), (0.0, 30.0));
    let all = Motion::new(0.0, 1.0)
        .and_then(|m| m.with_part("block", block, &[]))
        .and_then(|m| m.with_part("cage", cage, &[]))
        .and_then(|m| m.with_part("floor", floor, &[]))
        .and_then(|m| m.with_part("wall", wall, &[]))
        .unwrap();
    let held = ["floor", "wall"];
    let down = lying(&all, &held);
    let (cage, block) = (rest_of(&down, "cage"), rest_of(&down, "block"));
    assert_near(cage.sinks, 1.0, 1e-9);
    assert_near(block.sinks, 1.2, 1e-9);
    assert_eq!((&*cage.onto, &*block.onto), ("floor", "cage"));
    // the other way up, the cage falls on nothing, and the block goes along with it
    match all.at_rest(&held, Direction::Z.reversed(), 0.05) {
        Err(MotionError::Falls { name, value }) => assert_eq!((&*name, value), ("block", 0.0)),
        other => panic!("{other:?}"),
    }
    // on its side, the cage rests on the wall that it touches already, and the block falls inside
    // of it
    let side = all.at_rest(&held, Direction::X.reversed(), 0.05).unwrap();
    let (cage, block) = (rest_of(&side, "cage"), rest_of(&side, "block"));
    assert_near(cage.sinks, 0.0, 1e-9);
    assert_near(block.sinks, 0.5, 1e-9);
    assert_eq!(cage.onto, "wall");
    // glued to the block, the cage hangs on it when only the block is held
    let glued = all.with_joined("cage", "block").unwrap();
    assert_eq!(lying(&glued, &["block", "floor", "wall"]), []);
}

#[test]
fn parts_that_may_touch_are_lifted_by_a_narrow_rib_too() {
    // the sled slides along a wall without a gap, on two narrow feet. The rib is between two of the
    // 73 positions, and lifts the front foot on the first half of the way and the other one on the
    // second half
    let feet = [(0.0, 0.5), (19.5, 20.0)].map(|x| span(x, (0.0, 10.0), (0.5, 3.0)));
    let sled = feet
        .iter()
        .try_fold(span((0.0, 20.0), (0.0, 10.0), (2.0, 6.0)), |s, foot| {
            s.union(foot)
        })
        .unwrap();
    for height in [0.2, 0.0] {
        let mut floor = span((-5.0, 160.0), (-5.0, 15.0), (-4.0, 0.0))
            .union(&span((-5.0, 160.0), (10.0, 15.0), (-1.0, 8.0)))
            .unwrap();
        if height > 0.0 {
            floor = floor
                .union(&span((60.6, 61.0), (2.0, 4.0), (-1.0, height)))
                .unwrap();
        }
        let track = against(0.0, 100.0, ("sled", &sled, &[ALONG_X]), ("floor", &floor))
            .with_touching("floor", "sled", 0.05)
            .unwrap();
        let rest = rest_of(&lying(&track, &["floor"]), "sled");
        assert_near(rest.sinks, 0.5, 1e-9);
        assert_near(rest.climbs, height, 1e-9);
        // from 60.6 - 20 to 61 - 19.5, or the same for the foot behind
        let at = rest.value;
        let front = at > 40.6 - 1e-6 && at < 41.5;
        let behind = at > 60.1 - 1e-6 && at < 61.0;
        assert!(height == 0.0 || front || behind, "{at}");
    }
}

#[test]
fn a_knob_that_turns_on_a_plate_sinks_onto_it_and_stays() {
    let plate = span((-120.0, 120.0), (-120.0, 120.0), (-3.0, 0.0));
    let knob = span((-4.0, 4.0), (-4.0, 4.0), (0.2, 5.0));
    let turns = against(0.0, 1800.0, ("knob", &knob, &[SPIN]), ("plate", &plate))
        .with_touching("plate", "knob", 0.05)
        .unwrap();
    let rest = rest_of(&lying(&turns, &["plate"]), "knob");
    assert_near(rest.sinks, 0.2, 1e-9);
    assert_near(rest.climbs, 0.0, 1e-9);
}

#[test]
fn a_loose_part_under_another_one_counts_when_a_held_one_moves_away_from_between_them() {
    // a drawer is pulled out from between two bricks. The upper one then falls onto the lower one,
    // and not through it
    let upper = span((0.0, 10.0), (0.0, 10.0), (6.0, 9.0));
    let lower = span((0.0, 10.0), (0.0, 10.0), (0.2, 3.0));
    let drawer = span((-1.0, 11.0), (-1.0, 11.0), (4.0, 5.5));
    let ground = span((-5.0, 15.0), (-5.0, 15.0), (-3.0, 0.0));
    let pull = Motion::new(0.0, 30.0)
        .and_then(|m| m.with_part("upper", upper, &[]))
        .and_then(|m| m.with_part("lower", lower, &[]))
        .and_then(|m| m.with_part("drawer", drawer, &[ALONG_X]))
        .and_then(|m| m.with_part("ground", ground, &[]))
        .unwrap();
    let upper = rest_of(&lying(&pull, &["drawer", "ground"]), "upper");
    assert_near(upper.sinks, 3.2, 1e-9);
    assert_near(upper.climbs, 2.7, 1e-9);
    assert_eq!((&*upper.onto, &*upper.over), ("lower", "drawer"));
    assert_eq!(upper.value, 0.0);
}

#[test]
fn a_rest_without_sense_is_refused() {
    let brick = span((0.0, 10.0), (0.0, 10.0), (0.0, 10.0));
    let m = against(0.0, 1.0, ("a", &brick, &[ALONG_X]), ("b", &brick));
    let name = "c".to_owned();
    assert_eq!(
        m.at_rest(&["c"], Direction::Z, 0.05),
        Err(MotionError::NoSuchPart { name })
    );
    for most in [0.0, 11.0, f64::NAN] {
        assert_eq!(
            m.at_rest(&["a"], Direction::Z, most),
            Err(MotionError::BadSize)
        );
    }
}

#[test]
fn a_loose_part_beneath_a_shelf_falls_even_when_parts_may_touch() {
    // empty air 0.2 mm under the shelf, nothing under the tab
    let shelf = span((0.0, 20.0), (0.0, 10.0), (9.2, 10.0));
    let tab = span((2.0, 8.0), (2.0, 8.0), (8.5, 9.0));
    for moves in [&[][..], &[ALONG_X][..]] {
        let m = against(0.0, 10.0, ("tab", &tab, moves), ("shelf", &shelf))
            .with_touching("tab", "shelf", 1.5)
            .unwrap();
        assert!(
            matches!(m.at_rest(&["shelf"], Direction::Z, 0.2), Err(MotionError::Falls { name, .. }) if name == "tab"),
            "moving={}",
            !moves.is_empty()
        );
    }

    // with a floor far below the same shelf, the tab falls onto the floor instead of floating
    let bracket = shelf
        .union(&span((0.0, 20.0), (0.0, 10.0), (0.0, 1.0)))
        .and_then(|s| s.union(&span((0.0, 1.0), (0.0, 10.0), (0.0, 10.0))))
        .unwrap();
    let m = against(0.0, 10.0, ("tab", &tab, &[ALONG_X]), ("bracket", &bracket))
        .with_touching("tab", "bracket", 1.5)
        .unwrap();
    let rest = rest_of(&lying(&m, &["bracket"]), "tab");
    assert_near(rest.sinks, 7.5, 1e-9);
    assert_near(rest.climbs, 0.0, 1e-9);
}

#[test]
fn support_must_reach_down_to_a_sunk_part_when_overlap_exceeds_motion_depth() {
    // tab overlaps a thin shelf at [9.2, 9.5], but its bottom at 8.5 hangs in empty air below it
    let shelf = span((0.0, 20.0), (0.0, 10.0), (9.2, 10.0));
    let tab = span((2.0, 8.0), (2.0, 8.0), (8.5, 9.5));
    let m = against(0.0, 10.0, ("tab", &tab, &[ALONG_X]), ("shelf", &shelf))
        .with_touching("tab", "shelf", 1.5)
        .unwrap();
    assert!(matches!(
        m.at_rest(&["shelf"], Direction::Z, 0.2),
        Err(MotionError::Falls { name, .. }) if name == "tab"
    ));

    // a sunk block slides off a thick floor under a thin bridge whose top stays at 10.0 (far - near = 0.5 > deep)
    let floor = span((-5.0, 15.0), (0.0, 10.0), (0.0, 10.0))
        .union(&span((14.0, 35.0), (0.0, 10.0), (9.7, 10.0)))
        .unwrap();
    let sunk = span((0.0, 4.0), (2.0, 8.0), (9.5, 11.0));
    let over_bridge = against(0.0, 25.0, ("sunk", &sunk, &[ALONG_X]), ("floor", &floor))
        .with_touching("sunk", "floor", 0.6)
        .unwrap();
    assert!(matches!(
        over_bridge.at_rest(&["floor"], Direction::Z, 0.2),
        Err(MotionError::Falls { name, .. }) if name == "sunk"
    ));

    // on a solid floor that reaches down past 9.5 the whole way, the same sunk block stays supported
    let solid = span((-5.0, 35.0), (0.0, 10.0), (0.0, 10.0));
    let on_solid = against(0.0, 25.0, ("sunk", &sunk, &[ALONG_X]), ("solid", &solid))
        .with_touching("sunk", "solid", 0.6)
        .unwrap();
    let rest = rest_of(&lying(&on_solid, &["solid"]), "sunk");
    assert_near(rest.sinks, 0.0, 1e-9);
    assert_near(rest.climbs, 0.0, 1e-9);

    // a sunk tab with a narrow downward rib passing over a narrow thin shelf between consecutive
    // looks must fall even though its upper body covers the shelf's top across the whole stretch
    let narrow_shelf = span((0.0, 0.2), (2.0, 8.0), (9.2, 10.0));
    let ribbed_tab = span((-73.0, 1.0), (2.0, 8.0), (9.4, 11.4))
        .union(&span((-0.45, -0.05), (2.0, 8.0), (9.0, 11.4)))
        .unwrap();
    let over_narrow = against(
        0.0,
        72.0,
        ("tab", &ribbed_tab, &[ALONG_X]),
        ("shelf", &narrow_shelf),
    )
    .with_touching("tab", "shelf", 1.0)
    .unwrap();
    assert!(matches!(
        over_narrow.at_rest(&["shelf"], Direction::Z, 0.2),
        Err(MotionError::Falls { name, .. }) if name == "tab"
    ));

    // a sunk tab that dips below a thin shelf between two consecutive looks must fall, even though
    // its body still covers the shelf's top throughout the dip
    let thin = span((-20.0, 20.0), (-20.0, 20.0), (9.2, 10.0));
    let dipper = span((-2.0, 2.0), (-2.0, 2.0), (9.4, 11.4));
    let dip_path = PartPath::new(0.0, 72.0, dipper.bounds(), |t| {
        let d = (t - 0.5) / 0.25;
        let z = if d.abs() < 1.0 {
            let s = 1.0 - d * d;
            -0.3 * s * s
        } else {
            0.0
        };
        Affine::shift(v3(0.0, 0.0, z))
    })
    .unwrap();
    let dipping = Motion::new(0.0, 72.0)
        .and_then(|m| m.with_path("tab", dipper, dip_path))
        .and_then(|m| m.with_part("shelf", thin, &[]))
        .and_then(|m| m.with_touching("tab", "shelf", 1.0))
        .unwrap();
    assert!(matches!(
        dipping.at_rest(&["shelf"], Direction::Z, 0.2),
        Err(MotionError::Falls { name, .. }) if name == "tab"
    ));

    // coplanar undersides have no material below the tab to stop it from falling
    let flush_shelf = span((0.0, 20.0), (0.0, 10.0), (8.5, 10.0));
    let flush_tab = span((2.0, 8.0), (2.0, 8.0), (8.5, 10.5));
    let coplanar = against(
        0.0,
        10.0,
        ("tab", &flush_tab, &[ALONG_X]),
        ("shelf", &flush_shelf),
    )
    .with_touching("tab", "shelf", 1.6)
    .unwrap();
    assert!(matches!(
        coplanar.at_rest(&["shelf"], Direction::Z, 0.2),
        Err(MotionError::Falls { name, .. }) if name == "tab"
    ));

    // an L-shelf with a solid wall beside a thin overhang still supports a sunk tab even when the
    // overlap centroid sits over the thin overhang
    let l_shelf = span((0.0, 2.0), (0.0, 15.0), (0.0, 10.0))
        .union(&span((1.0, 10.0), (0.0, 15.0), (9.7, 10.0)))
        .unwrap();
    let wide_tab = span((0.0, 8.0), (1.0, 9.0), (9.5, 11.0));
    let along_y = PartMove::Slide {
        along: Direction::Y,
        ratio: 1.0,
    };
    let on_l = Motion::new(0.0, 4.0)
        .and_then(|m| m.with_part("tab", wide_tab, &[along_y]))
        .and_then(|m| m.with_part("shelf", l_shelf, &[]))
        .and_then(|m| m.with_touching("tab", "shelf", 0.6))
        .unwrap();
    let rest = rest_of(&lying(&on_l, &["shelf"]), "tab");
    assert_near(rest.sinks, 0.0, 1e-9);
    assert_near(rest.climbs, 0.0, 1e-9);
}
