use crate::affine::Affine;
use crate::path::{Loop, RectanglePosition};
use crate::plane::{Direction, Plane, PlaneName};
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cylinder, sphere, torus};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::test_support::cube;
use crate::tolerance::Tolerance;
use crate::trig::{cos, sin};
use crate::vector::{ORIGIN, V3, v2, v3};

fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

fn rod(radius: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

fn ball(radius: f64, at: V3) -> Solid {
    let options = RingOptions {
        at,
        ..RingOptions::default()
    };
    sphere(radius, options).unwrap()
}

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

fn near(found: f64, wanted: f64, within: f64) {
    assert!((found - wanted).abs() <= within, "{found} and not {wanted}");
}

#[test]
fn planes_section_a_solid() {
    let holed = centered(10.0, 8.0, 6.0)
        .cut(&rod(2.0, 20.0, v3(0.0, 0.0, -10.0)))
        .unwrap();
    let sheet = holed.section(level(1.0)).unwrap().unwrap();
    let cuts = sheet.drawing();
    assert_eq!((cuts.profiles().len(), cuts.loops().count()), (1, 2));
    near(cuts.area(), holed.volume() / 6.0, 1e-9);
    // through the hole lie two separate areas
    let upright = holed.section(Plane::named(PlaneName::Xz, 0.0).unwrap());
    let upright = upright.unwrap().unwrap();
    let areas: Vec<f64> = upright
        .drawing()
        .profiles()
        .iter()
        .map(Profile::area)
        .collect();
    assert_eq!(areas.len(), 2);
    areas.iter().for_each(|&a| near(a, 18.0, 1e-9));
    // a slanted plane has its own sketch coordinates
    let up = Direction::new(v3(0.0, 1.0, 1.0)).unwrap();
    let slanted = Plane::facing(ORIGIN, up).unwrap();
    let across = centered(10.0, 8.0, 6.0).section(slanted).unwrap().unwrap();
    near(across.drawing().area(), 60.0 * 2f64.sqrt(), 1e-9);
    assert_eq!(across.plane(), slanted);
    assert!(holed.section(level(9.0)).unwrap().is_none());
}

#[test]
fn a_section_that_only_follows_the_triangles_is_the_one_of_a_cut() {
    let ring = torus(6.0, 1.7, RingOptions::default()).unwrap();
    let holed = centered(20.0, 14.0, 8.0)
        .cut(&rod(3.0, 30.0, v3(2.0, 1.0, -15.0)))
        .unwrap();
    let hollow = ball(7.0, ORIGIN)
        .cut(&ball(5.5, v3(0.4, 0.2, 0.0)))
        .unwrap();
    let flat =
        Loop::rounded_rectangle(12.0, 5.0, 1.5, RectanglePosition::Center(v2(0.0, 0.0))).unwrap();
    let twisted = extrude(&Profile::new(flat).unwrap(), 14.0, Tolerance::STANDARD)
        .unwrap()
        .moved(Affine::turn_x(33.0).then(Affine::turn_z(17.0)))
        .unwrap();
    let apart = ring
        .union(&ball(2.0, ORIGIN))
        .unwrap()
        .union(&cube(2.0, 0.0, 0.0, 9.0))
        .unwrap();
    let mut plain = 0;
    for s in [ring, holed, hollow, twisted, apart] {
        for i in 0..40 {
            let turn = f64::from(i);
            let way = v3(sin(turn * 1.7), cos(turn * 2.3), sin(turn * 0.9) + 0.2);
            let normal = Direction::new(way).unwrap();
            let from = s.bounds().center() + normal.vector() * (0.31 * (turn - 20.0));
            let on = Plane::facing(from, normal).unwrap();
            let whole = s.cut_section(on).unwrap();
            let Some(fast) = s.plain_section(on) else {
                continue;
            };
            plain += 1;
            let whole = whole.unwrap();
            near(fast.area(), whole.area(), 1e-6 * (1.0 + fast.area()));
            assert_eq!(fast.profiles().len(), whole.profiles().len());
            let (a, b) = (fast.bounds(), whole.bounds());
            near(a.low().x, b.low().x, 1e-6);
            near(a.high().y, b.high().y, 1e-6);
        }
    }
    assert!(plain > 120, "{plain}");
}

#[test]
fn a_plane_that_only_touches_gives_no_section_on_either_side() {
    let block = centered(10.0, 8.0, 6.0);
    let tilt = Affine::turn_x(33.0).then(Affine::turn_z(17.0));
    let leaning = block.moved(tilt).unwrap();
    for z in [3.0, -3.0] {
        assert!(block.section(level(z)).unwrap().is_none(), "{z}");
        let up = Direction::new(tilt.z).unwrap();
        let on = Plane::facing(tilt.point(v3(0.0, 0.0, z)), up).unwrap();
        assert!(leaning.section(on).unwrap().is_none(), "{z} leaning");
    }
}

#[test]
fn a_plane_along_a_face_shows_what_lies_in_front_of_it() {
    // a foot of 10 x 8 with a post of 4 x 4 on it
    let step = centered(10.0, 8.0, 6.0)
        .union(&block(v3(4.0, 4.0, 9.0), BoxPosition::Center(v3(1.0, 0.0, 6.0))).unwrap())
        .unwrap();
    let area = |z: f64| step.section(level(z)).unwrap().unwrap().drawing().area();
    near(area(3.0), 16.0, 1e-9);
    near(area(2.9), 80.0, 1e-9);
}
