use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    Affine, BoxPosition, DetailError, DetailErrorKind as Kind, Direction, FileMesh, Grip, GripEnd,
    GripEnd::{Open, RunOut},
    GripOptions,
    GripPattern::{self, Diagonal, Diamond, Straight},
    Path, RingOptions, Room, RoundOptions, START_FACE, Skin, SkinErrorKind, Solid, Tolerance, V3,
    block, cylinder, torus,
    trig::{asin, cos, hypot, sin, sin_cos_degrees, tan},
    v2, v3,
};

use super::made::{
    assert_one_body, assert_sound, ball, corners, drill, fine, pointed, post, radius_of, standing,
    upright,
};
use super::turned::{barrel, bottle, turned};
use crate::support::assert_near;

const PLAIN: Tolerance = Tolerance::STANDARD;

/// A grip with the usual ends and sizes
fn grip(pattern: GripPattern, length: f64) -> GripOptions {
    GripOptions {
        pattern,
        ..GripOptions::new(length)
    }
}

/// The same with other ends
fn ending(o: GripOptions, low: GripEnd, high: GripEnd) -> GripOptions {
    GripOptions { low, high, ..o }
}

#[track_caller]
fn cut(part: &Solid, on: &Skin, o: GripOptions) -> Grip {
    part.gripped(on, o, PLAIN).unwrap()
}

/// The nearest and the farthest corner of the floor of a grip from the axis
fn floor_radii(s: &Solid, part: &Solid) -> (f64, f64) {
    corners(s, START_FACE.behind(part))
        .into_iter()
        .map(radius_of)
        .fold((f64::INFINITY, 0.0), |(low, high), r| {
            (low.min(r), high.max(r))
        })
}

#[track_caller]
fn assert_saves(s: &Solid) {
    assert!(FileMesh::new([s]).unwrap().to_stl().len() > 84);
}

/// Volume that grooves take from a band around a cylinder, from their mean depth and the mean square
/// of it
fn taken(radius: f64, length: f64, mean: f64, square: f64) -> f64 {
    TAU * length * (radius * mean - 0.5 * square)
}

#[test]
fn straight_grooves_have_the_exact_cross_section_of_a_star() {
    let part = post(15.0, 30.0, 0.0, fine());
    let on = standing(&part, v3(0.0, -15.0, 15.0));
    let o = GripOptions {
        pitch: 2.05,
        depth: 0.8,
        ..ending(grip(Straight, 34.0), Open, Open)
    };
    let g = cut(&part, &on, o);
    // 94.25 around the part make 46 grooves of 2.049 mm
    assert_eq!(g.grooves, 46);
    assert_near(g.pitch, TAU * 15.0 / 46.0, 1e-12);
    assert_near(g.degrees, 0.0, 0.0);
    let star = 46.0 * 14.2 * (15.0 - g.crest) * sin(PI / 46.0);
    assert_near(g.solid.volume(), 30.0 * star, 1e-6);
    let (least, most) = floor_radii(&g.solid, &part);
    assert_near(least, 14.2, 1e-9);
    assert_near(most, 15.0 - g.crest, 1e-9);
    assert!(g.crest < 0.03, "{}", g.crest);
    assert_one_body(&g.solid, &part);
}

#[test]
fn diamond_grooves_leave_pyramids_that_close_around_the_part() {
    let part = post(15.0, 40.0, 0.0, fine());
    let on = standing(&part, v3(0.0, -15.0, 20.0));
    let o = ending(GripOptions::new(50.0), Open, Open);
    let g = part.gripped(&on, o, fine()).unwrap();
    // 47 grooves each way. 50 mm hold 29 rows of half diamonds of 1.737 mm, so the lean moves to
    // 30.2 degrees
    assert_eq!(g.grooves, 47);
    assert_near(g.pitch, TAU * 15.0 / 47.0, 1e-12);
    let lean = tan(g.degrees * PI / 180.0);
    assert_near(lean, 0.5 * g.pitch * 29.0 / 50.0, 1e-9);
    // the mean height of a pyramid is a third of its tip
    let deep = 0.6 - g.crest;
    let mean = g.crest + deep * 2.0 / 3.0;
    let square = g.crest * g.crest + 2.0 * g.crest * deep * 2.0 / 3.0 + deep * deep / 2.0;
    let slack = 0.02 * 40.0 * TAU * 15.0 * 0.4;
    let wanted = taken(15.0, 40.0, mean, square);
    assert_near(part.volume() - g.solid.volume(), wanted, slack);
    let count = |radius: f64| {
        let is_in_band = |p: &&V3| (0.5..=39.5).contains(&p.z);
        let points = g.solid.points().iter().filter(is_in_band);
        points
            .filter(|&&p| (radius_of(p) - radius).abs() < 1e-9)
            .count()
    };
    let (bottoms, crests) = (count(14.4), count(15.0 - g.crest));
    assert!(crests > 1000 && bottoms > 1000, "{crests} {bottoms}");
    assert_one_body(&g.solid, &part);
}

#[test]
fn a_grip_runs_out_at_its_ends_and_leaves_the_rest_of_the_part_alone() {
    let part = upright(12.0, 30.0);
    let on = standing(&part, v3(12.0, 0.0, 15.0));
    for pattern in [
        Straight,
        Diagonal(30.0),
        Diagonal(-45.0),
        Diamond(30.0),
        Diamond(45.0),
    ] {
        let o = GripOptions {
            pitch: 2.5,
            depth: 0.7,
            ..ending(grip(pattern, 20.0), RunOut(2.0), RunOut(4.0))
        };
        let g = cut(&part, &on, o);
        let mut least = 12.0_f64;
        let side = |p: &V3| p.z > 1e-5 && p.z < 30.0 - 1e-5;
        for p in g.solid.points().iter().copied().filter(side) {
            let r = radius_of(p);
            least = least.min(r);
            assert!(p.z > 4.9 && p.z < 25.1, "{pattern:?} {p:?}");
            // at an end only the crest is left, and half way through the run half of the depth
            assert!(
                p.z >= 6.0 || r > 12.0 - g.crest - 0.5 * 0.7 - 0.01,
                "{pattern:?} {p:?}"
            );
        }
        assert_near(least, 11.3, 1e-9);
        assert_one_body(&g.solid, &part);
        assert_saves(&g.solid);
    }
}

#[test]
fn a_grip_leans_to_the_side_that_its_angle_says_also_upside_down() {
    let part = upright(12.0, 30.0);
    for up in [Direction::Z, Direction::Z.reversed()] {
        let on = part.skin_at(v3(0.0, -12.0, 15.0), up).unwrap();
        for degrees in [30.0_f64, -30.0] {
            let o = GripOptions {
                pitch: 7.0,
                depth: 1.0,
                ..grip(Diagonal(degrees), 20.0)
            };
            let s = cut(&part, &on, o).solid;
            // the groove through the place, 4 mm higher up, seen from the front
            let wanted = degrees.signum() * 4.0 * tan(PI / 6.0);
            let is_bottom = |p: V3| (radius_of(p) - 11.0).abs() < 1e-9;
            let sides = s.triangles().flat_map(|t| {
                let c = s.triangle(t);
                [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])]
            });
            // where bottom lines cross the height
            let x = sides
                .filter(|&(p, q)| {
                    let crosses = (p.z - 19.0) * (q.z - 19.0) <= 0.0 && p.z != q.z;
                    is_bottom(p) && is_bottom(q) && crosses && p.y <= 0.0
                })
                .map(|(p, q)| (p + (q - p) * ((19.0 - p.z) / (q.z - p.z))).x)
                .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
                .unwrap();
            assert_near(x, degrees.signum() * 2.3, 0.3);
        }
    }
}

#[test]
fn grips_fit_cones_and_holes() {
    let taper = pointed(14.0, 10.0, 20.0, PLAIN);
    let ring = upright(20.0, 20.0)
        .cut(&post(15.0, 30.0, -5.0, PLAIN))
        .unwrap();
    let funnel = upright(20.0, 20.0).cut(&taper).unwrap();
    for (part, radius) in [(taper, 12.0), (ring, 15.0), (funnel, 12.0)] {
        let on = standing(&part, v3(radius, 0.0, 10.0));
        for (pattern, mean) in [(Straight, 0.3), (Diagonal(30.0), 0.3), (Diamond(30.0), 0.4)] {
            let g = cut(&part, &on, grip(pattern, 14.0));
            assert_near(g.pitch * g.grooves as f64, on.turn_length().unwrap(), 1e-9);
            assert_one_body(&g.solid, &part);
            assert_saves(&g.solid);
            // the grooves go into the material, outside and in a hole
            let wanted = TAU * radius * 13.0 * mean;
            assert_near(part.volume() - g.solid.volume(), wanted, 0.1 * wanted);
        }
    }
}

#[test]
fn steep_grooves_stay_below_the_wall_of_a_hole() {
    let tube = upright(14.0, 20.0)
        .cut(&post(10.0, 30.0, -5.0, PLAIN))
        .unwrap();
    let on = standing(&tube, v3(10.0, 0.0, 10.0));
    for (degrees, pitch, end) in [
        (65.0, 5.2, RunOut(1.0)),
        (-65.0, 5.2, Open),
        (60.0, 3.0, RunOut(1.0)),
    ] {
        let o = GripOptions {
            pitch,
            depth: 0.8,
            ..ending(grip(Diagonal(degrees), 12.0), end, end)
        };
        let g = cut(&tube, &on, o);
        assert_sound(&g.solid);
        assert_eq!(g.solid.shell_count(), 1);
        assert!(g.solid.volume() < tube.volume() - 50.0);
    }
}

#[test]
fn a_groove_gets_narrower_as_it_gets_shallower() {
    let part = post(10.0, 30.0, 0.0, fine());
    let on = standing(&part, v3(0.0, -10.0, 15.0));
    for (pattern, low, high) in [(Straight, 4.0, 6.0), (Diagonal(20.0), 6.0, 4.0)] {
        let o = GripOptions {
            pitch: 4.0,
            depth: 0.8,
            ..ending(grip(pattern, 20.0), RunOut(low), RunOut(high))
        };
        let g = part.gripped(&on, o, fine()).unwrap();
        // over a run the middle section of a wedge that shrinks both ways is a third of the full one
        let deep = 0.8 - g.crest;
        let mean = g.crest + deep * (10.0 / 2.0 + 10.0 / 6.0) / 20.0;
        let square = deep * deep * (10.0 / 3.0 + 10.0 / 12.0) / 20.0;
        let slack = 0.01 * 20.0 * TAU * 10.0 * mean;
        let wanted = taken(10.0, 20.0, mean, square);
        assert_near(part.volume() - g.solid.volume(), wanted, slack);
    }
}

#[track_caller]
fn refusal(part: &Solid, on: &Skin, o: GripOptions) -> DetailError {
    part.gripped(on, o, PLAIN).unwrap_err()
}

#[test]
fn a_grip_that_cannot_be_made_is_refused_with_the_reason() {
    let part = upright(10.0, 20.0);
    let at = v3(0.0, -10.0, 10.0);
    let on = standing(&part, at);
    let usual = GripOptions::new(16.0);
    let refused = |o: GripOptions| refusal(&part, &on, o).kind;
    assert!(part.gripped(&on, usual, PLAIN).is_ok());
    let short = GripOptions::new(4.0);
    let flat = part.skin_at(v3(0.0, 0.0, 20.0), Direction::Y).unwrap();
    assert_eq!(refusal(&part, &flat, short).kind, Kind::CannotClose);
    let lying = part.skin_at(at, Direction::X).unwrap();
    let no_way = Kind::Skin(SkinErrorKind::NoDirection);
    assert_eq!(refusal(&part, &lying, short).kind, no_way);
    for (pitch, why) in [
        (0.0, Kind::BadPitch),
        (-1.0, Kind::BadPitch),
        (f64::NAN, Kind::BadPitch),
        (11.5, Kind::BadPitch),
        (0.0005, Kind::TooFine),
        (0.005, Kind::TooFine),
    ] {
        assert_eq!(
            refused(GripOptions { pitch, ..usual }),
            why,
            "pitch {pitch}"
        );
    }
    for length in [0.0, f64::NAN, 1.9] {
        assert_eq!(refused(GripOptions::new(length)), Kind::BadBand);
    }
    assert_eq!(
        refused(ending(usual, RunOut(f64::NAN), usual.high)),
        Kind::BadBand
    );
    for lean in [0.0, 90.0, f64::NAN, -30.0] {
        assert_eq!(refused(grip(Diamond(lean), 16.0)), Kind::BadLean, "{lean}");
    }
    for depth in [0.0, 0.01, f64::INFINITY] {
        assert_eq!(refused(GripOptions { depth, ..usual }), Kind::BadDepth);
    }
    assert_eq!(
        refused(GripOptions {
            depth: 10.0,
            ..usual
        }),
        Kind::TooDeep
    );
}

#[test]
fn a_grip_over_an_edge_a_hole_a_wall_or_under_a_collar_is_refused() {
    let part = upright(10.0, 20.0);
    let at = v3(0.0, -10.0, 10.0);
    let on = standing(&part, at);
    let refused = |s: &Solid, on: &Skin, o: GripOptions| {
        let e = refusal(s, on, o);
        assert!(e.spot().is_some(), "{e} has no place");
        e.kind
    };
    assert_eq!(refused(&part, &on, GripOptions::new(21.0)), Kind::OffFace);
    let usual = GripOptions::new(16.0);
    let across = drill(2.0, v3(0.0, 0.0, 10.0), Direction::X);
    let drilled = part.cut(&across).unwrap();
    assert_eq!(refused(&drilled, &on, usual), Kind::OffFace);
    let collar = part.union(&upright(12.0, 4.0)).unwrap();
    assert_eq!(
        refused(&collar, &standing(&collar, at), usual),
        Kind::Blocked
    );
    // 0.5 mm of wall below grooves of 0.6 mm
    let thin = part.cut(&post(9.5, 30.0, -5.0, PLAIN)).unwrap();
    assert_eq!(refused(&thin, &standing(&thin, at), usual), Kind::OffFace);
}

#[test]
fn a_grip_that_is_too_shallow_tells_the_depth_that_shows() {
    let part = upright(10.0, 20.0);
    let on = standing(&part, v3(0.0, -10.0, 10.0));
    let at = |depth: f64| GripOptions {
        depth,
        ..GripOptions::new(16.0)
    };
    let Some(Room::Depth { found, least }) = refusal(&part, &on, at(0.01)).room else {
        panic!("a shallow grip tells no depth");
    };
    assert_near(found, 0.01, 0.0);
    assert!(least > 0.01 && least < 0.05, "{least}");
    assert_eq!(refusal(&part, &on, at(least)).kind, Kind::BadDepth);
    assert_one_body(&cut(&part, &on, at(least + 0.001)).solid, &part);
}

#[test]
fn a_short_diamond_band_reaches_its_depth_or_is_refused() {
    let part = upright(18.0, 30.0);
    let on = standing(&part, v3(0.0, -18.0, 15.0));
    // the two ends meet in the middle, which needs a row there
    for length in [2.0, 2.5, 3.0] {
        let g = cut(&part, &on, GripOptions::new(length));
        assert_near(floor_radii(&g.solid, &part).0, 17.4, 1e-9);
        assert_sound(&g.solid);
    }
    // full depth is only reached 0.9001 mm above the lower end, and no row comes there
    let o = ending(GripOptions::new(2.0), RunOut(0.9001), RunOut(1.0999));
    assert_eq!(refusal(&part, &on, o).kind, Kind::BadBand);
}

#[test]
fn the_overhang_of_a_grip_is_that_of_its_steepest_triangle() {
    let part = upright(18.0, 30.0);
    let on = standing(&part, v3(0.0, -18.0, 15.0));
    // the grooves lean by 30 degrees and rise over 1 mm at the ends, and both add up
    let o = GripOptions {
        depth: 1.0,
        ..grip(Diagonal(30.0), 20.0)
    };
    let g = cut(&part, &on, o);
    let floor = START_FACE.behind(&part);
    let s = &g.solid;
    let steepest = s
        .triangles()
        .filter(|&t| s.face_numbers()[t] == floor)
        .map(|t| (s.normal(t).z / s.normal(t).len()).abs())
        .fold(0.0, f64::max);
    assert_near(g.overhang, asin(steepest) * 180.0 / PI, 0.05);
    assert!(g.overhang > 47.0, "{}", g.overhang);
    // straight grooves only lean at their ends
    let s = cut(&part, &on, ending(grip(Straight, 20.0), Open, Open));
    assert_near(s.overhang, 0.0, 1e-6);
}

#[test]
fn an_end_of_a_grip_that_lies_beyond_the_part_does_not_count() {
    let part = upright(18.0, 30.0);
    let on = standing(&part, v3(0.0, -18.0, 15.0));
    // the grooves pass beyond both ends of the part, so only their lean of 30 degrees stays
    let o = GripOptions {
        depth: 1.0,
        ..ending(grip(Diagonal(30.0), 40.0), Open, Open)
    };
    let overhang = cut(&part, &on, o).overhang;
    assert!(overhang > 20.0 && overhang < 30.0, "{overhang}");
    // a RunOut end that stays on the lower side faces upwards and adds no overhang either
    let upper = standing(&part, v3(0.0, -18.0, 20.0));
    let o = GripOptions {
        depth: 1.0,
        high: Open,
        ..grip(Diagonal(30.0), 26.0)
    };
    let overhang = cut(&part, &upper, o).overhang;
    assert!(overhang > 20.0 && overhang < 30.0, "{overhang}");
    // a pattern of 500 million rows is refused at once
    let endless = GripOptions {
        pitch: 0.02,
        ..ending(grip(Diamond(85.0), 1e6), RunOut(5e5), RunOut(5e5))
    };
    assert_eq!(refusal(&part, &on, endless).kind, Kind::TooFine);
}

#[test]
fn slanted_grooves_keep_their_depth_between_their_ends() {
    let part = upright(10.0, 30.0);
    let on = standing(&part, v3(10.0, 0.0, 15.0));
    // the full depth begins at a place whose share of it comes out as 1 or as the number before 1.
    // The first two gave long triangles once, whose middle lay 0.09 mm deeper than the grooves
    for run in [0.7, 1.9, 1.0, 1.3] {
        for degrees in [-45.0, 30.0] {
            for ends in [(RunOut(run), RunOut(run)), (RunOut(run), Open)] {
                let o = GripOptions {
                    pitch: 1.0,
                    depth: 0.4,
                    ..ending(grip(Diagonal(degrees), 20.0), ends.0, ends.1)
                };
                let g = cut(&part, &on, o);
                let floor = START_FACE.behind(&part);
                let deepest = g
                    .solid
                    .triangles()
                    .filter(|&t| g.solid.face_numbers()[t] == floor)
                    .flat_map(|t| {
                        let [a, b, c] = g.solid.triangle(t);
                        [(a, b), (b, c), (c, a)].map(|(p, q)| radius_of((p + q) * 0.5))
                    })
                    .fold(f64::INFINITY, f64::min);
                // a facet lies up to a chord of 0.01 mm below its corners
                assert!(deepest > 9.59 - 1e-9, "{run} {degrees} {deepest}");
            }
        }
    }
}

/// A part from an arc around a point of the sketch, `ring` from the axis
struct Bent {
    part: Solid,
    ring: f64,
    radius: f64,
    /// 1 where the material lies around the middle of the arc, and -1 where it lies outside
    side: f64,
}

/// Cuts three grips of 10 mm into a part from an arc, and looks at their depth and pitch
#[track_caller]
fn assert_grips(b: &Bent) {
    let at = b.ring + b.side * b.radius;
    let on = standing(&b.part, v3(at, 0.0, 0.0));
    for pattern in [Straight, Diagonal(-40.0), Diamond(30.0)] {
        let o = GripOptions {
            pitch: 4.0,
            depth: 0.7,
            ..grip(pattern, 10.0)
        };
        let g = cut(&b.part, &on, o);
        assert_one_body(&g.solid, &b.part);
        // the crests lie just below the surface, and all bottoms at the same depth
        let depths = corners(&g.solid, START_FACE.behind(&b.part))
            .into_iter()
            .map(|p| b.side * (b.radius - hypot(radius_of(p) - b.ring, p.z)));
        let (least, most) = depths.fold((f64::INFINITY, 0.0_f64), |(low, high), deep| {
            (low.min(deep), high.max(deep))
        });
        assert_near(most, 0.7, 1e-6);
        assert!(least > 0.0 && g.crest < 0.06, "{least} {}", g.crest);
        // the band is narrowest at its ends on a barrel and in its middle on a waist
        let edge = g.pitch * (b.ring + b.side * b.radius * cos(5.0 / b.radius)) / at;
        assert_near(g.narrowest_pitch, edge.min(g.pitch), 1e-6);
        assert_near(g.widest_pitch, edge.max(g.pitch), 1e-6);
    }
}

#[test]
fn grips_follow_a_barrel_a_waist_and_a_ball_at_an_even_depth() {
    assert_grips(&Bent {
        part: barrel(-6.0, 26.0, [-22.0, 22.0]),
        ring: -6.0,
        radius: 26.0,
        side: 1.0,
    });
    assert_grips(&Bent {
        part: barrel(40.0, 25.0, [204.0, 156.0]),
        ring: 40.0,
        radius: 25.0,
        side: -1.0,
    });
    assert_grips(&Bent {
        part: ball(15.0, PLAIN),
        ring: 0.0,
        radius: 15.0,
        side: 1.0,
    });
}

#[test]
fn straight_grooves_on_a_barrel_take_the_volume_of_their_wedges() {
    let part = barrel(-6.0, 39.0, [-22.0, 22.0]);
    let on = standing(&part, v3(33.0, 0.0, 0.0));
    let o = GripOptions {
        pitch: 2.5,
        depth: 0.8,
        ..ending(grip(Straight, 16.0), RunOut(4.0), RunOut(4.0))
    };
    let g = cut(&part, &on, o);
    // over a run the middle section of a wedge that shrinks both ways is a third of the full one
    let wanted: f64 = (0..400)
        .map(|i| {
            let y = 16.0 * ((f64::from(i) + 0.5) / 400.0 - 0.5);
            let fade = ((8.0 - y.abs()) / 4.0).min(1.0);
            let mean = g.crest + (0.8 - g.crest) * fade * fade / 2.0;
            0.04 * TAU * (39.0 * cos(y / 39.0) - 6.0) * mean
        })
        .sum();
    // the facets of the part lie up to 0.01 mm inside in both directions
    let slack = 0.02 * 16.0 * TAU * 33.0;
    assert_near(part.volume() - g.solid.volume(), wanted, slack);
}

#[test]
fn a_grip_goes_nearly_around_a_tube_but_not_into_itself() {
    let options = RingOptions {
        tolerance: Tolerance::new(0.002, 5.0).unwrap(),
        ..RingOptions::default()
    };
    let ring = torus(10.0, 1.0, options).unwrap();
    let on = standing(&ring, v3(11.0, 0.0, 0.0));
    let shallow = |pattern: GripPattern, length: f64| GripOptions {
        depth: 0.2,
        ..grip(pattern, length)
    };
    // 6.28 mm around the tube
    let lapped = refusal(&ring, &on, shallow(Diamond(30.0), 6.5));
    assert_eq!(lapped.kind, Kind::BadBand);
    // a band that leaves 0.13 mm free, less than its ends would take up
    let o = ending(shallow(Straight, 6.15), RunOut(0.5), RunOut(0.5));
    let g = cut(&ring, &on, o);
    assert_sound(&g.solid);
    assert!(g.solid.volume() < ring.volume() - 10.0);
}

#[test]
fn a_grip_goes_from_a_cylinder_on_to_its_smooth_neighbor() {
    let bottle = bottle();
    let on = standing(&bottle, v3(12.0, 0.0, 12.0));
    let g = cut(&bottle, &on, grip(Straight, 8.0));
    assert_sound(&g.solid);
    assert!(g.narrowest_pitch < g.pitch, "{g:?}");
    assert_near(g.widest_pitch, g.pitch, 1e-6);
    // an open end goes straight out of the part
    let open = GripOptions {
        high: Open,
        ..grip(Straight, 17.0)
    };
    assert!(cut(&bottle, &on, open).solid.volume() < g.solid.volume());
}

#[test]
fn a_grip_goes_from_a_ball_on_to_a_cylinder() {
    let (s, c) = sin_cos_degrees(45.0);
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    side.line_to(v2(8.0, 0.0))
        .unwrap()
        .line_to(v2(8.0, 20.0))
        .unwrap()
        .arc_through(v2(8.0 * c, 20.0 + 8.0 * s), v2(0.0, 28.0))
        .unwrap();
    let pill = turned(side, PLAIN);
    let (s, c) = sin_cos_degrees(75.0);
    let on = standing(&pill, v3(0.0, -8.0 * s, 20.0 + 8.0 * c));
    let o = GripOptions {
        depth: 0.5,
        ..grip(Straight, 9.0)
    };
    let g = cut(&pill, &on, o);
    assert_sound(&g.solid);
    assert_near(g.solid.bounds().high.z, pill.bounds().high.z, 0.0);
    assert_near(g.widest_pitch / g.pitch, 1.0 / s, 1e-3);
}

/// A turned part from the corners of its half in the xz plane
fn lathe(corners: &[(f64, f64)]) -> Solid {
    let mut side = Path::start(v2(0.0, corners[0].1)).unwrap();
    for &(r, z) in corners {
        side.line_to(v2(r, z)).unwrap();
    }
    side.line_to(v2(0.0, corners[corners.len() - 1].1)).unwrap();
    turned(side, PLAIN)
}

/// Grooves of 0.8 mm over all of a part of 20 mm, with these ends
fn deep(pattern: GripPattern, low: GripEnd, high: GripEnd) -> GripOptions {
    GripOptions {
        depth: 0.8,
        ..ending(grip(pattern, 22.0), low, high)
    }
}

const ALL_OPEN: [(GripPattern, GripEnd, GripEnd); 3] = [
    (Straight, Open, Open),
    (Diamond(30.0), Open, Open),
    (Diamond(30.0), RunOut(1.0), Open),
];

#[test]
fn an_open_end_lets_no_groove_through_a_wall_or_over_a_hole() {
    let rod = upright(10.0, 20.0);
    // 0.5 mm of wall below grooves of 0.8 mm
    let thin = rod.cut(&post(9.5, 30.0, -5.0, PLAIN)).unwrap();
    // the same with a bottom and with a wide mouth, where the wall ends in an edge
    let cup = rod.cut(&post(9.5, 30.0, 10.0, PLAIN)).unwrap();
    let mouth = rod
        .cut(
            &pointed(0.0, 11.0, 11.0, PLAIN)
                .moved(Affine::shift(v3(0.0, 0.0, 10.0)))
                .unwrap(),
        )
        .unwrap();
    // from side to side below the middle, where the pattern has its full depth
    let bored = rod
        .cut(&drill(1.0, v3(-12.0, 0.0, 6.0), Direction::X))
        .unwrap();
    // the seat of a seal around the middle, and a step of 0.3 mm to a thinner end
    let seat = lathe(&[
        (10.0, 0.0),
        (10.0, 9.0),
        (8.5, 9.0),
        (8.5, 11.0),
        (10.0, 11.0),
        (10.0, 20.0),
    ]);
    let stepped = lathe(&[(10.0, 0.0), (10.0, 16.0), (9.7, 16.0), (9.7, 20.0)]);
    let parts = [
        ("thin", &thin, 10.0, Kind::OffFace),
        ("cup", &cup, 5.0, Kind::OffFace),
        ("mouth", &mouth, 5.0, Kind::OffFace),
        ("bored", &bored, 10.0, Kind::OffFace),
        ("seat", &seat, 5.0, Kind::OffFace),
        ("stepped", &stepped, 5.0, Kind::Blocked),
    ];
    for (name, part, z, wanted) in parts {
        let shift = 2.0 * (10.0 - z);
        for (pattern, low, high) in ALL_OPEN {
            // keep a RunOut end inside the part so only the open end leaves the top
            let (at_z, length) = if low == Open {
                (z, 22.0 + shift)
            } else {
                (12.0, 20.0)
            };
            let on = standing(part, v3(0.0, -10.0, at_z));
            let o = GripOptions {
                length,
                ..deep(pattern, low, high)
            };
            let e = refusal(part, &on, o);
            assert_eq!(e.kind, wanted, "{name} {pattern:?} {low:?} {high:?}");
            let at = e.spot().unwrap();
            assert!((9.0..10.1).contains(&radius_of(at)), "{name}: {at:?}");
        }
    }
    // less deep than the wall and the step it goes through all of it
    for (part, z) in [(&thin, 10.0), (&stepped, 5.0)] {
        let on = standing(part, v3(0.0, -10.0, z));
        let o = GripOptions {
            depth: 0.25,
            length: 22.0 + 2.0 * (10.0 - z),
            ..deep(Straight, Open, Open)
        };
        assert_one_body(&cut(part, &on, o).solid, part);
    }
    // one open end does not let a RunOut end leave through the other lid
    let on = standing(&rod, v3(0.0, -10.0, 8.0));
    let o = GripOptions {
        depth: 0.8,
        length: 26.0,
        low: RunOut(3.0),
        high: Open,
        ..grip(Straight, 26.0)
    };
    let e = refusal(&rod, &on, o);
    assert_eq!(e.kind, Kind::OffFace);
    assert!(e.spot().unwrap().z.abs() < 0.05, "{e}");
}

#[test]
fn an_open_end_goes_out_through_a_lid_a_bevel_a_shoulder_and_a_slanted_end() {
    let rod = upright(10.0, 20.0);
    let beveled = lathe(&[(9.0, 0.0), (10.0, 1.0), (10.0, 19.0), (9.0, 20.0)]);
    let necked = lathe(&[(10.0, 0.0), (10.0, 14.0), (7.0, 16.0), (7.0, 20.0)]);
    let tube = rod.cut(&post(8.0, 30.0, -5.0, PLAIN)).unwrap();
    // cut off at 20 degrees
    let away = pointed(40.0, 40.0, 20.0, PLAIN)
        .moved(Affine::shift(v3(0.0, 0.0, 16.0)))
        .unwrap()
        .moved(Affine::turn_x(20.0))
        .unwrap();
    let slanted = [&rod, &tube].map(|s| s.cut(&away).unwrap());
    for part in [&rod, &beveled, &necked, &tube, &slanted[0], &slanted[1]] {
        for (pattern, low, high) in ALL_OPEN {
            // keep a RunOut end on the straight side while the Open end passes the top
            let (z, length) = if low == Open {
                (8.0, 26.0)
            } else {
                (11.5, 20.0)
            };
            let on = standing(part, v3(0.0, -10.0, z));
            let o = GripOptions {
                length,
                ..deep(pattern, low, high)
            };
            let g = cut(part, &on, o);
            assert_one_body(&g.solid, part);
            assert_saves(&g.solid);
            // half of the depth over a circle of 63 mm and at least 11 mm of height
            let taken = part.volume() - g.solid.volume();
            assert!(taken > 0.3 * 63.0 * 11.0, "{taken}");
        }
    }
}

#[test]
fn an_open_end_goes_out_through_a_coped_or_notched_end() {
    let rod = upright(10.0, 20.0);
    let tube = rod.cut(&post(6.0, 30.0, -5.0, PLAIN)).unwrap();
    let saddle = |radius: f64, z: f64| {
        let across = RoundOptions {
            at: v3(-30.0, 0.0, z),
            axis: Direction::X,
            ..RoundOptions::default()
        };
        cylinder(radius, 60.0, across).unwrap()
    };
    // a tube coped by another of radius 20, and a rod coped tightly by radius 12
    let coped_tube = tube.cut(&saddle(20.0, 32.0)).unwrap();
    let tight_cope = rod.cut(&saddle(12.0, 26.0)).unwrap();
    for (part, depths) in [(&coped_tube, &[0.8, 0.3, 0.1][..]), (&tight_cope, &[0.8])] {
        let on = standing(part, v3(0.0, -10.0, 5.0));
        for &depth in depths {
            let o = GripOptions {
                depth,
                length: 34.0,
                ..deep(Straight, Open, Open)
            };
            let g = cut(part, &on, o);
            assert_one_body(&g.solid, part);
            assert_saves(&g.solid);
        }
    }
    // V-notches with sides at 35, 45 and 55 degrees
    let tall = upright(10.0, 30.0);
    let slab = block(
        v3(60.0, 60.0, 60.0),
        BoxPosition::Corner(v3(-30.0, -30.0, 0.0)),
    )
    .unwrap();
    for degrees in [35.0, 45.0, 55.0] {
        let half = |sign: f64| {
            slab.moved(Affine::turn_x(sign * degrees))
                .unwrap()
                .moved(Affine::shift(v3(0.0, 0.0, 12.0)))
                .unwrap()
        };
        let notch = half(1.0).intersect(&half(-1.0)).unwrap();
        let notched = tall.cut(&notch).unwrap();
        let on = standing(&notched, v3(0.0, -10.0, 5.0));
        let o = GripOptions {
            length: 50.0,
            ..deep(Straight, Open, Open)
        };
        let g = cut(&notched, &on, o);
        assert_one_body(&g.solid, &notched);
        assert_saves(&g.solid);
    }
    // a thin-walled coped tube is still refused when the grooves pierce the wall
    let thin_coped = rod
        .cut(&post(9.5, 30.0, -5.0, PLAIN))
        .unwrap()
        .cut(&saddle(20.0, 32.0))
        .unwrap();
    let on = standing(&thin_coped, v3(0.0, -10.0, 5.0));
    let o = GripOptions {
        length: 34.0,
        ..deep(Straight, Open, Open)
    };
    assert_eq!(refusal(&thin_coped, &on, o).kind, Kind::OffFace);
}

#[test]
fn an_open_end_goes_out_through_a_rim_that_leans_inwards() {
    // a wall of 3 mm around the middle of a ball, cut square to it at 50 degrees above and below. The
    // other side of the rim lies in front of each of its ends
    let at = |r: f64, degrees: f64| {
        let (s, c) = sin_cos_degrees(degrees);
        v2(r * c, r * s)
    };
    let mut wall = Path::start(at(20.0, -50.0)).unwrap();
    wall.arc_through(at(20.0, 0.0), at(20.0, 50.0))
        .unwrap()
        .line_to(at(17.0, 50.0))
        .unwrap()
        .arc_through(at(17.0, 0.0), at(17.0, -50.0))
        .unwrap();
    let part = turned(wall, PLAIN);
    for (r, side) in [(20.0, 1.0), (17.0, -1.0)] {
        let on = part.skin_at(v3(0.0, -r, 0.0), Direction::Z).unwrap();
        for (pattern, low, high) in ALL_OPEN {
            let length = if low == Open { 40.0 } else { 34.0 * r / 20.0 };
            let o = GripOptions {
                length,
                ..deep(pattern, low, high)
            };
            let g = cut(&part, &on, o);
            assert_one_body(&g.solid, &part);
            // the grooves get to both ends, and nowhere deeper than they should
            let deepest = corners(&g.solid, START_FACE.behind(&part))
                .into_iter()
                .map(|p| side * (r - p.len()))
                .fold(0.0, f64::max);
            assert!(deepest < 0.8 + 0.01, "{pattern:?} {deepest}");
        }
    }
}
