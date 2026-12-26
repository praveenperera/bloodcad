//! Walls in two pieces that a tongue joins

use std::f64::consts::PI;

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    Affine, BoxPosition, ChamferSize, Direction, FaceName, FaceReach, JointError, LapError,
    LapGaps, LapPieces, LapSpec, Loop, ORIGIN, Plane, PlaneName, Profile, RingOptions,
    RoundOptions, Solid, Surface, Tolerance, V2, V3, block, cylinder, extrude, sphere, v2, v3,
};

const STANDARD: Tolerance = Tolerance::STANDARD;

fn facing(at: V3, normal: V3) -> Plane {
    Plane::facing(at, Direction::new(normal).unwrap()).unwrap()
}

/// The plane through the z axis at an angle, which looks the way that angles grow
fn radial(degrees: f64) -> Plane {
    let (s, c) = sin_cos_degrees(degrees);
    facing(ORIGIN, v3(-s, c, 0.0))
}

/// A plane square to x, or one that leans back by an angle
fn across(x: f64, lean: f64) -> Plane {
    let (s, c) = sin_cos_degrees(lean);
    facing(v3(x, 0.0, 0.0), v3(c, 0.0, s))
}

fn cornered(size: V3, at: V3) -> Solid {
    block(size, BoxPosition::Corner(at)).unwrap()
}

fn rod(radius: f64, height: f64, at: V3) -> Solid {
    turned(radius, height, at, Direction::Z)
}

fn turned(radius: f64, height: f64, at: V3, axis: Direction) -> Solid {
    let options = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// A plate of 60 x 20 x 3 mm with its underside at z = 0
fn plate() -> Solid {
    cornered(v3(60.0, 20.0, 3.0), v3(-30.0, -10.0, 0.0))
}

/// The plate without some material
fn without(tool: &Solid) -> Solid {
    plate().cut(tool).unwrap()
}

/// A prism over an outline on a plane
fn prism(outline: &[V2], on: Plane, height: f64) -> Solid {
    let flat = Profile::new(Loop::polygon(outline).unwrap()).unwrap();
    let up = extrude(&flat, height, STANDARD).unwrap();
    up.moved(Affine::onto(on)).unwrap()
}

/// Which wall is cut, and how
#[derive(Clone, Copy)]
struct Wish {
    at: Plane,
    end: Plane,
    /// A place on the side with the tongue
    on: V3,
    thickness: f64,
    gaps: LapGaps,
    tolerance: Tolerance,
}

impl Wish {
    /// A tongue of 8 x 1.4 mm on the underside of the plate
    fn new() -> Self {
        Self {
            at: across(0.0, 0.0),
            end: across(8.0, 0.0),
            on: v3(-25.0, 0.0, 0.0),
            thickness: 1.4,
            gaps: LapGaps::STANDARD,
            tolerance: STANDARD,
        }
    }

    fn split(self, wall: &Solid) -> Result<LapPieces, LapError> {
        let faces = wall.faces_at(&[self.on], FaceReach::Smooth).unwrap();
        wall.split_lap(&LapSpec {
            at: self.at,
            end: self.end,
            faces: &faces,
            thickness: self.thickness,
            gaps: self.gaps,
            tolerance: self.tolerance,
        })
    }

    fn with_tip(self, tip: f64) -> Self {
        let gaps = LapGaps { tip, ..self.gaps };
        Self { gaps, ..self }
    }
}

#[track_caller]
fn assert_near(is: f64, should: f64, slack: f64) {
    assert!((is - should).abs() <= slack, "{is} and not {should}");
}

/// How the cut ends, in words
fn told(made: Result<LapPieces, LapError>) -> String {
    let size = |e| match e {
        JointError::BadSize { name } => format!("bad {name}"),
        JointError::TooSmall { name, .. } => format!("small {name}"),
        JointError::TooLarge { name, .. } => format!("large {name}"),
        other => format!("{other:?}"),
    };
    match made {
        Ok(_) => "made".to_string(),
        Err(LapError::CutMissed) => "cut missed".to_string(),
        Err(LapError::EndMissed) => "end missed".to_string(),
        Err(LapError::FacesMissed) => "faces missed".to_string(),
        Err(LapError::PlanesMeet { .. }) => "planes meet".to_string(),
        Err(LapError::CannotFollow { .. }) => "cannot follow".to_string(),
        Err(LapError::Thin { .. }) => "thin".to_string(),
        Err(LapError::Tight { .. }) => "tight".to_string(),
        Err(LapError::Loose { .. }) => "loose".to_string(),
        Err(LapError::Size(e)) => size(e),
        Err(LapError::Shape(e)) => format!("{e:?}"),
    }
}

/// Whether a place is in the piece with the tongue, and in the other one
fn holds(made: &LapPieces, p: V3) -> (bool, bool) {
    (made.back.contains(p), made.front.contains(p))
}

#[test]
fn a_flat_plate_gets_a_tongue_and_the_room_for_it() {
    let made = Wish::new().split(&plate()).unwrap();
    // 30 mm of plate and 8 mm of tongue, 1.4 mm thick
    assert_near(made.back.volume(), 20.0 * (30.0 * 3.0 + 8.0 * 1.4), 0.01);
    assert_near(made.back.bounds().high.x, 8.0, 1e-6);
    // from 0.3 mm on 1.4 mm over the room of 1.6 mm, and from 8.3 mm on the whole wall
    assert_near(made.front.volume(), 20.0 * (8.0 * 1.4 + 21.7 * 3.0), 0.01);
    assert_near(made.front.bounds().low.x, 0.3, 1e-6);
    assert_near(
        made.back.closest_points(&made.front).unwrap().distance,
        0.2,
        1e-6,
    );
    for (x, z, wanted) in [
        (4.0, 1.3, (true, false)),
        (4.0, 1.5, (false, false)),
        (4.0, 1.7, (false, true)),
        (8.1, 1.0, (false, false)),
        (8.4, 1.0, (false, true)),
    ] {
        assert_eq!(holds(&made, v3(x, 0.0, z)), wanted, "{x} {z}");
    }
}

#[test]
fn the_end_of_a_tongue_can_have_a_gap_of_its_own() {
    let made = Wish::new().with_tip(0.9).split(&plate()).unwrap();
    // the cut stays 0.3 mm open, and the whole wall starts at 8.9 mm
    assert_near(made.back.volume(), 20.0 * (30.0 * 3.0 + 8.0 * 1.4), 0.01);
    assert_near(made.front.volume(), 20.0 * (8.6 * 1.4 + 21.1 * 3.0), 0.01);
    assert_near(made.front.bounds().low.x, 0.3, 1e-6);
    // the wall ends 22 mm behind the tongue
    for (tip, why) in [
        (0.0, "small tip gap"),
        (22.0, "end missed"),
        (40.0, "end missed"),
    ] {
        assert_eq!(told(Wish::new().with_tip(tip).split(&plate())), why);
    }
}

#[test]
fn the_room_reaches_to_the_end_of_a_wide_gap_on_a_wall_of_narrow_facets() {
    // half of a tube around y, whose facets are about 1 mm wide, so the tongue has to pass many of
    // them
    let tube = turned(22.0, 20.0, ORIGIN, Direction::Y);
    let tube = tube
        .cut(&turned(19.0, 22.0, v3(0.0, -1.0, 0.0), Direction::Y))
        .unwrap();
    let wall = tube
        .cut(&cornered(v3(50.0, 22.0, 30.0), v3(-25.0, -1.0, -30.0)))
        .unwrap();
    // both planes go through the axis, the first one upright and the second one 20 degrees further
    let (s, c) = sin_cos_degrees(20.0);
    let wish = Wish {
        at: facing(ORIGIN, v3(1.0, 0.0, 0.0)),
        end: facing(ORIGIN, v3(c, 0.0, -s)),
        on: v3(0.0, 10.0, 19.0),
        thickness: 1.3,
        ..Wish::new()
    };
    let made = wish.with_tip(8.0).split(&wall).unwrap();
    let at = |radius: f64, degrees| {
        let (s, c) = sin_cos_degrees(degrees);
        v3(radius * s, 10.0, radius * c)
    };
    // 1 mm into the wall from the inside, before and behind the plane that lies 8 mm past the end
    for degrees in [22.0, 30.0, 40.0, 42.0] {
        assert!(!made.front.contains(at(20.0, degrees)), "{degrees}");
        assert!(made.front.contains(at(21.5, degrees)), "{degrees}");
    }
    assert!(made.front.contains(at(20.0, 46.0)));
}

#[test]
fn both_pieces_know_the_names_of_the_wall() {
    let sides = [("top", 3.0, 1.0), ("bottom", 0.0, -1.0)];
    let mut wall = plate();
    for (name, z, _) in sides {
        let face = wall
            .faces_at(&[v3(0.0, 0.0, z)], FaceReach::Smooth)
            .unwrap();
        wall = wall.with_faces_named(name, &face).unwrap();
    }
    let made = Wish::new().split(&wall).unwrap();
    for piece in [&made.back, &made.front] {
        for (name, z, up) in sides {
            let surface = piece.named_surface(&FaceName::feature(name)).unwrap();
            let Surface::Flat { through, outward } = surface else {
                panic!("{name}: {surface:?}");
            };
            assert_near(through.z, z, 1e-9);
            assert_near(outward.vector().z, up, 1e-12);
        }
    }
}

/// A sector of a ring of 20 mm height
fn sector(degrees: f64, low: f64, high: f64) -> f64 {
    PI * degrees / 360.0 * (high * high - low * low) * 20.0
}

#[test]
fn a_tongue_follows_a_wall_around_its_axis() {
    // a quarter of a tube, 40 mm inside and 43 mm outside, with the tongue on its inside from 45 to
    // 55 degrees
    let wall = rod(43.0, 20.0, ORIGIN)
        .cut(&rod(40.0, 22.0, v3(0.0, 0.0, -1.0)))
        .unwrap()
        .intersect(&cornered(v3(60.0, 60.0, 30.0), v3(0.0, 0.0, -5.0)))
        .unwrap();
    let (s, c) = sin_cos_degrees(20.0);
    // a formula misses the flat faces of a round wall, and a corner of it does not
    let on = v3(40.0 * c, 40.0 * s, 0.0);
    let far = |p: V3| (p - on).len();
    let corner = wall
        .points()
        .iter()
        .copied()
        .reduce(|best, p| if far(p) < far(best) { p } else { best })
        .unwrap();
    let wish = Wish {
        at: radial(45.0),
        end: radial(55.0),
        on: v3(corner.x, corner.y, 10.0),
        ..Wish::new()
    };
    let made = wish.split(&wall).unwrap();
    let back = sector(45.0, 40.0, 43.0) + sector(10.0, 40.0, 41.4);
    assert_near(made.back.volume(), back, 12.0);
    // the cuts of the front piece are 0.3 mm farther, which takes 0.3 x 1.4 mm of the flap and
    // 0.3 x 1.6 mm of the wall
    let front = sector(45.0, 40.0, 43.0) - sector(10.0, 40.0, 41.6) - 0.3 * 20.0 * 3.0;
    assert_near(made.front.volume(), front, 12.0);
    let (s, c) = sin_cos_degrees(50.0);
    for (radius, wanted) in [
        (41.3, (true, false)),
        (41.5, (false, false)),
        (41.7, (false, true)),
        (39.9, (false, false)),
    ] {
        let p = v3(radius * c, radius * s, 10.0);
        assert_eq!(holds(&made, p), wanted, "{radius}");
    }
}

#[test]
fn holes_go_through_the_tongue_and_the_wall_over_it() {
    let hole = |x| rod(2.0, 5.0, v3(x, 0.0, -1.0));
    let made = Wish::new().split(&without(&hole(4.0))).unwrap();
    let round = PI * 4.0 * 1.4;
    let back = 20.0 * (30.0 * 3.0 + 8.0 * 1.4) - round;
    let front = 20.0 * (8.0 * 1.4 + 21.7 * 3.0) - round;
    assert_near(made.back.volume(), back, 0.2);
    assert_near(made.front.volume(), front, 0.2);
    assert_eq!((made.back.euler(), made.front.euler()), (0, 0));
    // a hole across the end of the tongue leaves it open there
    let late = Wish::new().split(&without(&hole(8.0))).unwrap();
    assert_eq!(late.back.euler(), 2);
    // 0.5 mm of tongue would be left behind this one
    assert_eq!(told(Wish::new().split(&without(&hole(5.5)))), "thin");
    // a slot around three sides of a flap, which hangs on the wall behind the end of the tongue
    // only
    let slot = [
        v2(3.0, -5.0),
        v2(20.0, -5.0),
        v2(20.0, -4.0),
        v2(4.0, -4.0),
        v2(4.0, 4.0),
        v2(20.0, 4.0),
        v2(20.0, 5.0),
        v2(3.0, 5.0),
    ];
    let slot = prism(&slot, Plane::named(PlaneName::Xy, -1.0).unwrap(), 5.0);
    assert_eq!(told(Wish::new().split(&without(&slot))), "loose");
    // one from below ends the side on which the tongue lies
    let under = cornered(v3(2.0, 22.0, 1.5), v3(3.0, -11.0, -1.0));
    assert_eq!(told(Wish::new().split(&without(&under))), "end missed");
}

#[test]
fn the_end_of_a_tongue_may_lean_against_its_cut() {
    let ending = |end| Wish { end, ..Wish::new() }.split(&plate());
    // the end leans by 20 degrees: at the underside it is at x = 8, and at the top of the tongue
    // 1.4 tan 20 = 0.51 mm before that
    let made = ending(across(8.0, 20.0)).unwrap();
    let (s, c) = sin_cos_degrees(20.0);
    let tongue = 8.0 * 1.4 - 1.4 * 1.4 * s / c / 2.0;
    assert_near(made.back.volume(), 20.0 * (30.0 * 3.0 + tongue), 0.01);
    assert_near(
        made.back.closest_points(&made.front).unwrap().distance,
        0.2,
        1e-6,
    );
    // turned in the plane of the plate, with 8 - 10 tan 25 = 3.3 mm at the shorter side
    let (s, c) = sin_cos_degrees(25.0);
    let aslant = |x| ending(facing(v3(x, 0.0, 0.0), v3(c, s, 0.0)));
    let volume = aslant(8.0).unwrap().back.volume();
    assert_near(volume, 20.0 * (30.0 * 3.0 + 8.0 * 1.4), 0.01);
    // and so far that both meet in the plate
    assert_eq!(told(aslant(3.0)), "planes meet");
}

#[test]
fn a_tongue_that_cannot_be_made_is_refused() {
    let wish = Wish::new();
    let gaps = LapGaps::STANDARD;
    let coarse = |chord| Tolerance::new(chord, 8.0).unwrap();
    let at = |x| across(x, 0.0);
    let thick = |thickness| Wish { thickness, ..wish };
    let cases = [
        (
            Wish {
                at: at(31.0),
                ..wish
            },
            "cut missed",
        ),
        (
            Wish {
                end: at(31.0),
                ..wish
            },
            "end missed",
        ),
        (
            Wish {
                end: at(-3.0),
                ..wish
            },
            "planes meet",
        ),
        (
            Wish {
                end: at(1.0),
                ..wish
            },
            "small end",
        ),
        (thick(0.7), "small thickness"),
        (thick(f64::NAN), "bad thickness"),
        // 3 - 2.1 - 0.2 mm are left over the tongue
        (thick(2.1), "thin"),
        (thick(2.9), "thin"),
        // a coarse tolerance accepts no less
        (
            Wish {
                tolerance: coarse(0.4),
                ..thick(2.7)
            },
            "thin",
        ),
        (
            Wish {
                tolerance: coarse(0.1),
                ..thick(2.9)
            },
            "thin",
        ),
        (
            Wish {
                gaps: LapGaps {
                    clearance: 0.04,
                    ..gaps
                },
                ..wish
            },
            "small clearance",
        ),
        (
            Wish {
                gaps: LapGaps { cut: 0.0, ..gaps },
                ..wish
            },
            "small end gap",
        ),
        // the narrow side of the plate is far from the tongue
        (
            Wish {
                on: v3(-30.0, 0.0, 1.5),
                ..wish
            },
            "faces missed",
        ),
    ];
    for (i, (wrong, why)) in cases.into_iter().enumerate() {
        assert_eq!(told(wrong.split(&plate())), why, "case {i}");
    }
}

/// Where the wall over the tongue is too thin, and what is left there
fn thin(tool: &Solid) -> (V3, f64) {
    match Wish::new().split(&without(tool)) {
        Err(LapError::Thin { at, size, least }) => {
            assert_eq!(least, 0.8);
            (at, size)
        }
        made => panic!("{}", told(made)),
    }
}

#[test]
fn a_pocket_over_the_tongue_is_refused_with_what_it_leaves() {
    // one from above leaves 0.2 mm over the tongue, and the message names it
    let (at, size) = thin(&cornered(v3(3.0, 5.0, 2.0), v3(3.0, 2.0, 1.8)));
    assert_near(size, 0.2, 1e-6);
    assert!(at.x > 2.9 && at.x < 6.1 && at.y > 1.9 && at.y < 7.1 && at.z > 1.5);
    // a deeper one lays the tongue bare, also from side to side, and so does the sharp end of a
    // slanted one
    let deep = cornered(v3(3.0, 5.0, 2.0), v3(3.0, 2.0, 1.5));
    let groove = cornered(v3(3.0, 22.0, 2.0), v3(3.0, -11.0, 1.8));
    let notch = [
        v2(2.0, 3.0),
        v2(4.0, 1.6),
        v2(6.0, 3.0),
        v2(6.0, 4.0),
        v2(2.0, 4.0),
    ];
    let upright = Plane::new(v3(0.0, 7.0, 0.0), Direction::X, Direction::Y.reversed());
    let slanted = prism(&notch, upright.unwrap(), 5.0);
    // and small ones right behind the rim
    let behind = cornered(v3(3.0, 1.2, 2.0), v3(3.0, 7.8, 1.5));
    let narrow = cornered(v3(3.0, 0.4, 2.0), v3(3.0, 8.8, 1.5));
    for (tool, left) in [
        (deep, 0.0),
        (groove, 0.2),
        (slanted, 0.0),
        (behind, 0.0),
        (narrow, 0.0),
    ] {
        let (at, size) = thin(&tool);
        assert_near(size, left, 1e-6);
        assert!(at.x > 2.9 && at.x < 6.1 && at.z > 1.4 && at.z < 1.9);
    }
}

#[test]
fn a_round_or_beveled_rim_takes_nothing_that_matters() {
    let plate = plate();
    let rims = |ys: &[f64]| {
        let places: Vec<V3> = ys.iter().map(|&y| v3(1.0, y, 3.0)).collect();
        plate.edges_at(&places).unwrap()
    };
    let round = plate.fillet(&rims(&[10.0, -10.0]), 1.5, STANDARD).unwrap();
    let beveled = plate.chamfer(&rims(&[10.0]), ChamferSize::Even(2.9), None);
    for wall in [round, beveled.unwrap()] {
        assert_eq!(told(Wish::new().split(&wall)), "made");
    }
}

#[test]
fn a_tongue_has_the_whole_width_of_a_wall_that_gets_wider() {
    // 16 mm wide below and 24 mm above, and the tongue on either side
    let section = [v2(-8.0, 0.0), v2(8.0, 0.0), v2(12.0, 3.0), v2(-12.0, 3.0)];
    let on = Plane::new(v3(-30.0, 0.0, 0.0), Direction::Y, Direction::X).unwrap();
    let wall = prism(&section, on, 60.0);
    // at 1.4 mm from below it is 16 + 8 / 3 x 1.4 mm wide, and from above 24 - 8 / 3 x 1.4 mm
    for (z, width) in [(0.0, 16.0 + 4.0 / 3.0 * 1.4), (3.0, 24.0 - 4.0 / 3.0 * 1.4)] {
        let on = v3(-25.0, 0.0, z);
        let made = Wish { on, ..Wish::new() }.split(&wall).unwrap();
        assert_near(made.back.volume(), 30.0 * 60.0 + 8.0 * 1.4 * width, 0.01);
        assert_near(
            made.back.closest_points(&made.front).unwrap().distance,
            0.2,
            1e-6,
        );
    }
}

/// The front of a hollow ball without its poles
fn ball_wall(radius: f64, wall: f64) -> Solid {
    let ball = |r| sphere(r, RingOptions::default()).unwrap();
    let front = cornered(
        v3(4.0 * radius, 2.0 * radius, 1.2 * radius),
        v3(-2.0 * radius, 0.0, -0.6 * radius),
    );
    let hollow = ball(radius).cut(&ball(radius - wall)).unwrap();
    hollow.intersect(&front).unwrap()
}

/// The corner of a wall nearest to a place on its equator
fn corner_near(wall: &Solid, place: V3) -> V3 {
    let away = |p: &V3| (*p - place).len();
    let nearest = wall
        .points()
        .iter()
        .min_by(|p, q| away(p).total_cmp(&away(q)));
    *nearest.unwrap()
}

#[test]
fn walls_that_bend_both_ways_get_tongues_on_either_side() {
    let on_equator = |r: f64, degrees| {
        let (s, c) = sin_cos_degrees(degrees);
        v3(r * c, r * s, 0.0)
    };
    for (radius, wall, degrees) in [(30.0, 2.4, 10.0), (60.0, 4.0, 6.0), (12.0, 2.2, 25.0)] {
        let shell = ball_wall(radius, wall);
        for (side, inward) in [(radius, -1.0), (radius - wall, 1.0)] {
            let wish = Wish {
                at: radial(80.0),
                end: radial(80.0 + degrees),
                on: corner_near(&shell, on_equator(side, 60.0)),
                thickness: 1.0,
                ..Wish::new()
            };
            let made = wish.split(&shell).unwrap();
            for piece in [&made.back, &made.front] {
                assert!(
                    piece.to_mesh().to_solid().is_ok() && piece.self_crossing().unwrap().is_none()
                );
                assert_eq!(piece.shell_count(), 1);
            }
            let gap = made.back.closest_points(&made.front).unwrap().distance;
            assert!(gap > 0.17 && gap < 0.202, "{gap} mm in a ball of {radius}");
            // the tongue at its middle, and what lies over it
            let held = [0.5, 1.1, 1.7].map(|depth| {
                holds(
                    &made,
                    on_equator(side + inward * depth, 80.0 + degrees / 2.0),
                )
            });
            assert_eq!(held, [(true, false), (false, false), (false, true)]);
        }
    }
}
