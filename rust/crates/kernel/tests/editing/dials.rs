//! Sizes of a finished part that are turned like dials: holes, bosses, pockets and walls

use feruscad_kernel::{
    Affine, Direction, DrillHead, EditError, Loop, Path, Plane, Profile, RingOptions, Solid,
    Surface, V3, extrude, sphere, trig, v2, v3,
};

use super::parts::{
    STANDARD, any, assert_same_part, assert_same_size, beveled, both_ways, cube, drilled,
    flat_faces, holed, nearest, only, pin, rounded, smooth_faces, with, without,
};
use crate::support::raised;

/// A plate with a hole of each kind, a pocket and a boss, all at places and of sizes that the caller
/// tells
#[derive(Clone, Copy)]
struct Dial {
    high: f64,
    x: f64,
    hole: f64,
    boss: f64,
    tall: f64,
    pocket: f64,
    deep: f64,
}

const DIAL: Dial = Dial {
    high: 8.0,
    x: 10.0,
    hole: 2.5,
    boss: 5.0,
    tall: 7.0,
    pocket: 9.0,
    deep: 3.0,
};

impl Dial {
    fn made(self) -> Solid {
        let h = self.high;
        let plate = holed(
            &cube([80.0, 40.0, h], [0.0; 3]),
            v3(self.x, 10.0, h),
            self.hole,
        );
        let sink = DrillHead::Countersink {
            radius: 3.4,
            degrees: 90.0,
        };
        let plate = drilled(&plate, v3(25.0, 10.0, h), 1.7, None, sink);
        let hollow = cube([12.0, self.pocket, self.deep], [40.0, 4.0, h - self.deep]);
        let plate = without(&plate, &hollow);
        with(&plate, &pin(self.boss, self.tall, [65.0, 25.0, h]))
    }
}

#[test]
fn a_dial_turned_on_a_finished_part_gives_the_part_built_with_it() {
    for part in both_ways(DIAL.made()) {
        let hole = nearest(&part, &any().holes(), v3(10.0, 10.0, 0.0));
        let boss = only(&part, &any().bosses());
        let push = |at: V3, by: f64| part.push_faces(&smooth_faces(&part, &[at]), by);
        let (top, wall) = (v3(2.0, 2.0, 8.0), v3(45.0, 13.0, 6.5));
        let (lid, floor) = (v3(65.0, 25.0, 15.0), v3(46.0, 8.0, 5.0));
        #[rustfmt::skip]
        let edits = [
            ("wider", part.resize_feature(&hole, 7.0), Dial { hole: 3.5, ..DIAL }),
            ("narrower", part.resize_feature(&hole, 3.0), Dial { hole: 1.5, ..DIAL }),
            ("moved", part.move_feature(&hole, v3(7.0, 0.0, 0.0)), Dial { x: 17.0, ..DIAL }),
            ("boss", part.resize_feature(&boss, 14.0), Dial { boss: 7.0, ..DIAL }),
            ("tall", push(lid, 5.0), Dial { tall: 12.0, ..DIAL }),
            ("deep", push(floor, 2.0), Dial { deep: 1.0, ..DIAL }),
            ("thick", push(top, 2.0), Dial { high: 10.0, tall: 5.0, deep: 5.0, ..DIAL }),
            ("pocket", push(wall, -4.0), Dial { pocket: 13.0, ..DIAL }),
        ];
        for (name, edited, want) in edits {
            assert_same_part(name, edited, &want.made());
        }
    }
}

/// A plate where every edge that an edit can touch is rounded or cut
#[derive(Clone, Copy)]
struct SoftDial {
    high: f64,
    wide: f64,
    hole: f64,
    boss: f64,
    tall: f64,
    pocket: f64,
    deep: f64,
    at: f64,
}

const SOFT: SoftDial = SoftDial {
    high: 8.0,
    wide: 80.0,
    hole: 2.5,
    boss: 5.0,
    tall: 9.0,
    pocket: 12.0,
    deep: 4.0,
    at: 25.0,
};

impl SoftDial {
    fn made(self) -> Solid {
        let (h, w) = (self.high, self.wide);
        let plate = cube([w, 40.0, h], [0.0; 3]);
        let corners = [[0.0, 0.0], [w, 0.0], [0.0, 40.0], [w, 40.0]].map(|[x, y]| v3(x, y, 1.0));
        let plate = holed(
            &rounded(&plate, &corners, 5.0),
            v3(12.0, 20.0, h),
            self.hole,
        );
        let plate = rounded(&plate, &[v3(12.0, 20.0 + self.hole, h)], 0.5);
        let (x, y) = (self.at, 10.0 + self.pocket);
        let hollow = cube([14.0, self.pocket, self.deep], [x, 10.0, h - self.deep]);
        let corners = [[x, 10.0], [x + 14.0, 10.0], [x, y], [x + 14.0, y]];
        let hollow = rounded(&hollow, &corners.map(|[x, y]| v3(x, y, h - 1.0)), 2.0);
        let plate = without(&plate, &hollow);
        let plate = with(&plate, &pin(self.boss, self.tall, [62.0, 20.0, h]));
        let side = 62.0 + self.boss;
        let plate = rounded(&plate, &[v3(side, 20.0, h)], 1.5);
        beveled(&plate, &[v3(side, 20.0, h + self.tall)], 1.0)
    }
}

/// Which of a part and its file an edit works on
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Built,
    File,
}

fn assert_soft_feature_edits(way: Way) {
    let part = &both_ways(SOFT.made())[way as usize];
    let hole = only(part, &any().holes());
    let boss = only(part, &any().bosses());
    let lid = flat_faces(part, &[v3(62.0, 20.0, 17.0)]);
    #[rustfmt::skip]
    let edits = [
        ("wider", part.resize_feature(&hole, 7.0), SoftDial { hole: 3.5, ..SOFT }),
        ("tall", part.push_faces(&lid, 5.0), SoftDial { tall: 14.0, ..SOFT }),
    ];
    for (name, edited, want) in edits {
        assert_same_part(name, edited, &both_ways(want.made())[way as usize]);
    }
    let wide = part.resize_feature(&boss, 14.0);
    let want = &both_ways(SoftDial { boss: 7.0, ..SOFT }.made())[way as usize];
    // the round at the foot follows the facets of the boss, so in a file no ring explains it, nor
    // the wall beside it
    if way == Way::File {
        assert_same_size("boss", wide, want);
    } else {
        assert_same_part("boss", wide, want);
    }
}

fn assert_soft_wall_edits(way: Way) {
    let part = &both_ways(SOFT.made())[way as usize];
    let pocket = only(part, &any().pockets());
    let push = |at: V3, by: f64| part.push_faces(&flat_faces(part, &[at]), by);
    let away = part.move_feature(&pocket, v3(4.0, 0.0, 0.0));
    #[rustfmt::skip]
    let edits = [
        ("thick", push(v3(18.0, 5.0, 8.0), 2.0), SoftDial { high: 10.0, tall: 7.0, deep: 6.0, ..SOFT }),
        ("side", push(v3(32.0, 22.0, 6.5), -4.0), SoftDial { pocket: 16.0, ..SOFT }),
        ("away", away, SoftDial { at: 29.0, ..SOFT }),
        ("long", push(v3(80.0, 20.0, 4.0), 11.0), SoftDial { wide: 91.0, ..SOFT }),
    ];
    for (name, edited, want) in edits {
        assert_same_part(name, edited, &both_ways(want.made())[way as usize]);
    }
}

#[test]
fn rounds_and_chamfers_go_along_when_a_hole_or_a_boss_changes() {
    assert_soft_feature_edits(Way::Built);
}

#[test]
fn rounds_and_chamfers_go_along_when_a_wall_moves() {
    assert_soft_wall_edits(Way::Built);
}

#[test]
fn they_go_along_in_a_file_when_a_hole_or_a_boss_changes() {
    assert_soft_feature_edits(Way::File);
}

#[test]
fn they_go_along_in_a_file_when_a_wall_moves() {
    assert_soft_wall_edits(Way::File);
}

/// A shaft with two pins beside its center, each between two cheeks
fn crank(radius: f64) -> Solid {
    let mut s = pin(10.0, 20.0, [0.0, 0.0, -20.0]);
    for (x, z) in [(20.0, 0.0), (-20.0, 35.0)] {
        for low in [z, z + 25.0] {
            s = with(&s, &cube([70.0, 30.0, 10.0], [-35.0, -15.0, low]));
        }
        s = with(&s, &pin(radius, 17.0, [x, 0.0, z + 9.0]));
    }
    with(&s, &pin(10.0, 20.0, [0.0, 0.0, 70.0]))
}

#[test]
fn crank_pins_between_two_cheeks_get_thinner() {
    for old in both_ways(crank(9.0)) {
        let mut part = old;
        for (x, z) in [(20.0, 17.5), (-20.0, 52.5)] {
            let t = part.topology().unwrap();
            let is_pin = |s: Surface, center: V3| {
                matches!(s, Surface::Cylinder { radius, .. } if (radius - 9.0).abs() < 1e-3)
                    && (center - v3(x, 0.0, z)).len() < 1.0
            };
            let wall = t.faces().iter().find(|f| is_pin(f.surface(), f.center()));
            let less = part.push_faces(&wall.unwrap().chosen(), -3.0);
            part = less.unwrap();
        }
        assert_same_part::<EditError>("pins", Ok(part), &crank(6.0));
    }
}

/// A plate with a domed boss, a rib that stiffens a wall, and a hex boss
fn mounts(dome: f64, rib: f64, hex: f64) -> Solid {
    let ball = RingOptions {
        at: v3(12.0, 12.0, 5.0 + dome),
        ..RingOptions::default()
    };
    let domed = with(
        &pin(5.0, dome, [12.0, 12.0, 5.0]),
        &sphere(5.0, ball).unwrap(),
    );
    let s = with(&cube([80.0, 50.0, 6.0], [0.0; 3]), &domed);
    // a wedge between the plate and a wall
    let s = with(&s, &cube([80.0, 5.0, 30.0], [0.0, 45.0, 0.0]));
    let mut path = Path::start(v2(0.0, 0.0)).unwrap();
    path.line_to(v2(20.0, 0.0)).unwrap();
    path.line_to(v2(20.0, 20.0)).unwrap();
    let outline = Profile::new(path.close().unwrap()).unwrap();
    let wedge = extrude(&outline, rib, STANDARD).unwrap();
    let place = Plane::new(v3(40.0 - rib / 2.0, 25.5, 5.5), Direction::Y, Direction::X);
    let s = with(&s, &wedge.moved(Affine::onto(place.unwrap())).unwrap());
    let corners: Vec<_> = (0..6)
        .map(|i| f64::from(i) * std::f64::consts::PI / 3.0)
        .map(|a| v2(6.0 * trig::cos(a), 6.0 * trig::sin(a)))
        .collect();
    let hexagon = raised(Loop::polygon(&corners).unwrap(), hex, STANDARD);
    with(
        &s,
        &hexagon.moved(Affine::shift(v3(65.0, 15.0, 5.0))).unwrap(),
    )
}

#[test]
fn domed_bosses_ribs_and_hex_bosses_get_another_size() {
    let down = v3(0.0, 0.0, -4.0);
    for part in both_ways(mounts(9.0, 4.0, 7.0)) {
        // the wall ends at the ball, which alone can go along the axis too
        let lower = mounts(5.0, 4.0, 7.0);
        let ball = only(&part, &any().balls());
        assert_same_part("ball", part.move_feature(&ball, down), &lower);
        let boss = only(&part, &any().bosses());
        assert_same_part("dome", part.move_feature(&boss, down), &lower);
        let sides = flat_faces(&part, &[v3(38.0, 40.0, 12.0), v3(42.0, 40.0, 12.0)]);
        assert_same_part("rib", part.push_faces(&sides, 3.0), &mounts(9.0, 10.0, 7.0));
        let top = flat_faces(&part, &[v3(65.0, 15.0, 12.0)]);
        assert_same_part("hex", part.push_faces(&top, -1.0), &mounts(9.0, 4.0, 6.0));
    }
}

/// A post on a plate, with rounded edges around its top
fn soft_post(high: f64) -> Solid {
    let post = cube([12.0, 10.0, high], [9.0, 10.0, 4.0]);
    let sharp = with(&cube([30.0, 30.0, 4.0], [0.0; 3]), &post);
    let rim = [[15.0, 10.0], [15.0, 20.0], [9.0, 15.0], [21.0, 15.0]];
    rounded(&sharp, &rim.map(|[x, y]| v3(x, y, 4.0 + high)), 1.5)
}

#[test]
fn of_a_rounded_post_only_the_face_at_the_place_moves() {
    for part in both_ways(soft_post(10.0)) {
        let top = smooth_faces(&part, &[v3(15.0, 15.0, 14.0)]);
        for by in [3.0, -2.0] {
            let want = soft_post(10.0 + by);
            for made in [
                part.push_faces(&top, by).unwrap(),
                part.stretched_at(&top, by).unwrap(),
            ] {
                assert!((made.volume() - want.volume()).abs() < 1e-3);
                let (a, b) = (made.bounds(), want.bounds());
                assert!((a.high - b.high).len() < 1e-5 && (a.low - b.low).len() < 1e-5);
            }
        }
        // the flat top and the round meet there
        let edge = smooth_faces(&part, &[v3(15.0, 11.5, 14.0)]);
        let why = part.push_faces(&edge, 1.0);
        assert!(matches!(why, Err(EditError::Inspect(_))), "{why:?}");
        assert!(part.stretched_at(&edge, 1.0).is_err());
    }
}

#[test]
fn an_arc_of_nearly_the_same_radius_is_another_face() {
    // four quarters with radii of 10 and 10.1 mm that run smoothly into each other
    let (a, b) = (10.0 * 0.5_f64.sqrt(), 10.1 * 0.5_f64.sqrt());
    let mut p = Path::start(v2(10.0, 0.0)).unwrap();
    p.arc_through(v2(a, a), v2(0.0, 10.0)).unwrap();
    p.arc_through(v2(-b, -0.1 + b), v2(-10.1, -0.1)).unwrap();
    p.arc_through(v2(-0.1 - a, -0.1 - a), v2(-0.1, -10.1))
        .unwrap();
    p.arc_through(v2(-0.1 + b, -b), v2(10.0, 0.0)).unwrap();
    let outline = Profile::new(p.close().unwrap()).unwrap();
    for part in both_ways(extrude(&outline, 8.0, STANDARD).unwrap()) {
        let wall = smooth_faces(&part, &[v3(a, a, 4.0)]);
        // the wall cannot grow alone without a step beside the next arc, and those stay as they are
        let why = part.push_faces(&wall, 1.0);
        assert!(matches!(why, Err(EditError::Parted(_))), "{why:?}");
    }
}
