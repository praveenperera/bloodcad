use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    DetailErrorKind::{self, CannotClose, OffFace, OverlapsItself, TooDeep},
    Direction, END_FACE, HeightMap, Path, RingOptions, Skin, Solid, TextureEnd, TextureOptions,
    TextureScale,
    TextureSpan::{Around, Width},
    Tolerance, V2, V3, torus,
    trig::{asin, cos, hypot},
    v2, v3,
};

use super::made::{assert_one_body, assert_sound, ball, pointed, radius_of, standing, upright};
use super::textures::{PLAIN, Way, even, map};
use super::turned::{barrel, bottle, turned};
use crate::support::{assert_near, shifted, stood};

fn bump(x: f64, y: f64) -> f64 {
    0.5 + 0.25 * cos(TAU * x) + 0.25 * cos(TAU * y)
}

/// Bumps on top of each other, which fit themselves on all edges
pub(super) fn bumps(up: u32) -> HeightMap {
    map(24, 24 * up, |x, y| bump(x, f64::from(up) * y))
}

/// A curve around an axis for the integrals, by the way from its middle
#[derive(Clone, Copy)]
enum Outline {
    /// A circle at a distance from the axis, from its place farthest out on
    Arc { ring: f64, tube: f64 },
    /// A straight line that comes closer to the axis by the sine of its lean
    Slope { radius: f64, sine: f64, cosine: f64 },
}

impl Outline {
    /// The distance from the axis, how fast that grows with the height, and the bend of the curve
    fn at(self, way: f64) -> (f64, f64, f64) {
        match self {
            Self::Arc { ring, tube } => {
                let c = cos(way / tube);
                (ring + tube * c, c, 1.0 / tube)
            }
            Self::Slope {
                radius,
                sine,
                cosine,
            } => (radius - way * sine, cosine, 0.0),
        }
    }

    /// The space between a surface and a map over it, from `-half` to `half` along the curve
    ///
    /// Over a point of the surface, a piece at a height has grown by both of its bends
    fn space(self, half: f64, height: impl Fn(f64, f64) -> f64) -> f64 {
        const ROWS: u32 = 400;
        const COLUMNS: u32 = 100;
        let mut sum = 0.0;
        for j in 0..ROWS {
            let v = (f64::from(j) + 0.5) / f64::from(ROWS);
            let (r, grows, bend) = self.at(half * (2.0 * v - 1.0));
            for i in 0..COLUMNS {
                let h = height((f64::from(i) + 0.5) / f64::from(COLUMNS), v);
                // (r + grows t) (1 + bend t), summed up over t
                sum += r * h + (grows + r * bend) * h * h / 2.0 + grows * bend * h * h * h / 3.0;
            }
        }
        sum * TAU * 2.0 * half / f64::from(ROWS * COLUMNS)
    }
}

/// Raises and engraves bumps around a part, and compares the space with the integral. The texture
/// stays off both ends of the surface by `ends`
#[track_caller]
fn assert_covers(part: &Solid, at: V3, curve: Outline, [across, up]: [u32; 2], ends: f64) {
    let on = part.whole_skin_at(at, Direction::Z).unwrap();
    let tolerance = Tolerance::new(0.01, 8.0).unwrap();
    let height = on.length - 2.0 * ends;
    let o = TextureOptions {
        relief: 0.8,
        cell: 0.5,
        ..TextureOptions::new(Around(across as usize), height)
    };
    for way in Way::BOTH {
        let t = way.put_within(part, &bumps(up), &on.skin, o, tolerance);
        assert_one_body(&t.solid, part);
        let deep = 0.8 - t.margin;
        let wanted = curve.space(0.5 * height, |x, y| {
            let h = bump(f64::from(across) * x, f64::from(up) * y);
            match way {
                Way::Raised => t.margin + h * deep,
                Way::Engraved => h * deep - 0.8,
            }
        });
        // the facets of the part and of the texture are off by a chord each, and averages take a
        // little off the peaks
        let slack = 0.015 * part.area();
        assert_near(t.solid.volume() - part.volume(), wanted, slack);
        assert!(t.cell.x <= 0.5 && t.cell.y <= 0.5, "{:?}", t.cell);
        assert!(t.largest_cell().x <= 0.5 + 1e-9);
        assert!(t.triangles <= 200_000);
    }
}

fn ring_of(radius: f64, tube: f64) -> Solid {
    torus(radius, tube, RingOptions::default()).unwrap()
}

#[test]
fn a_texture_covers_a_whole_ball_without_a_seam() {
    let curve = Outline::Arc {
        ring: 0.0,
        tube: 12.0,
    };
    let at = v3(0.0, -12.0, 0.0);
    assert_covers(&ball(12.0, PLAIN), at, curve, [12, 6], 0.0);
}

#[test]
fn a_texture_covers_a_whole_ring_without_a_seam() {
    let curve = Outline::Arc {
        ring: 10.0,
        tube: 4.0,
    };
    let at = v3(0.0, -14.0, 0.0);
    assert_covers(&ring_of(10.0, 4.0), at, curve, [12, 4], 0.0);
}

#[test]
fn a_texture_goes_around_a_barrel_and_a_cone_without_a_seam() {
    let part = barrel(-6.0, 20.0, [-10.0, 10.0]);
    let curve = Outline::Arc {
        ring: -6.0,
        tube: 20.0,
    };
    assert_covers(&part, v3(0.0, -14.0, 0.0), curve, [12, 3], 1.5);
    let lean = hypot(8.0, 20.0);
    let curve = Outline::Slope {
        radius: 12.0,
        sine: 8.0 / lean,
        cosine: 20.0 / lean,
    };
    let part = pointed(16.0, 8.0, 20.0, PLAIN);
    assert_covers(&part, v3(0.0, -12.0, 10.0), curve, [12, 3], 1.5);
}

#[test]
fn the_largest_and_the_least_cell_tell_how_a_ring_stretches_a_map() {
    let ring = ring_of(20.0, 7.0);
    let on = ring
        .whole_skin_at(v3(0.0, -27.0, 0.0), Direction::Z)
        .unwrap();
    assert_near(on.length, TAU * 7.0, 1e-9);
    let o = TextureOptions {
        relief: 0.5,
        cell: 0.8,
        ..TextureOptions::new(Around(8), on.length)
    };
    let t = Way::Raised.put(&ring, &bumps(2), &on.skin, o);
    let TextureScale::Around { least, largest, .. } = t.scale else {
        panic!("{:?}", t.scale);
    };
    assert_near(least, 13.0 / 27.0, 1e-6);
    assert_near(largest, 1.0, 1e-9);
    assert_near(t.least_cell().x, t.cell.x * 13.0 / 27.0, 1e-6);
    assert_near(t.least_cell().y, t.cell.y, 1e-12);
    assert_near(t.largest_cell().x, t.cell.x, 1e-9);
    // from a place on the inside, the cells there are as fine as those outside
    let inside = ring
        .whole_skin_at(v3(0.0, -13.0, 0.0), Direction::Z)
        .unwrap();
    let other = Way::Raised.put(&ring, &bumps(2), &inside.skin, o);
    assert_near(other.largest_cell().x, t.largest_cell().x, 1e-6);
    let slack = 0.02 * ring.area();
    assert_near(other.solid.volume(), t.solid.volume(), slack);
}

#[test]
fn the_cells_on_a_ball_get_narrower_until_nothing_is_left() {
    let part = ball(10.0, PLAIN);
    let whole = part
        .whole_skin_at(v3(0.0, -10.0, 0.0), Direction::Z)
        .unwrap();
    assert_near(whole.length, 10.0 * PI, 1e-9);
    let o = TextureOptions::new(Around(4), whole.length);
    let t = Way::Raised.put(&part, &bumps(2), &whole.skin, o);
    assert_near(t.least_cell().x, 0.0, 1e-9);
    assert!(t.least_cell().y > 0.3);
}

#[test]
fn each_point_of_a_texture_on_a_ball_has_the_height_of_its_map() {
    let part = ball(15.0, PLAIN);
    let on = part
        .whole_skin_at(v3(0.0, -15.0, 0.0), Direction::Z)
        .unwrap();
    // a ramp from the south pole to the north pole
    let ramp = map(4, 200, |_, y| 1.0 - y);
    let o = TextureOptions {
        relief: 2.0,
        ..TextureOptions::new(Around(1), on.length)
    };
    for way in Way::BOTH {
        let t = way.put(&part, &ramp, &on.skin, o);
        let mut looked = 0;
        let corners = way.textured(&t.solid, &part);
        for c in corners.as_chunks::<3>().0 {
            let middle = (c[0] + c[1] + c[2]) * (1.0 / 3.0);
            for p in [c[0], middle] {
                let share = 0.5 + asin(p.z / p.len()) / PI;
                // the first and the last of 200 numbers stay flat for half of their width
                let level = ((200.0 * share - 0.5) / 199.0).clamp(0.0, 1.0);
                let deep = 2.0 - t.margin;
                let wanted = match way {
                    Way::Raised => t.margin + level * deep,
                    Way::Engraved => level * deep - 2.0,
                };
                assert_near(p.len() - 15.0, wanted, 0.014);
                looked += 1;
            }
        }
        assert!(looked > 1000, "{looked}");
    }
}

/// Why a level map is refused
fn refusal(way: Way, part: &Solid, on: &Skin, o: TextureOptions) -> Option<DetailErrorKind> {
    way.refusal(part, &map(4, 4, |_, _| 0.5), on, o)
}

#[test]
fn a_texture_goes_over_the_smooth_neighbors_of_a_bottle_and_out_at_its_ends() {
    let bottle = bottle();
    let on = bottle
        .whole_skin_at(v3(0.0, -12.0, 15.0), Direction::Z)
        .unwrap();
    let open = TextureOptions {
        low: TextureEnd::Open,
        ..TextureOptions::new(Around(1), on.length)
    };
    let deep = TextureOptions {
        relief: 1.5,
        high: TextureEnd::Open,
        ..open
    };
    let t = Way::Engraved.put(&bottle, &even(0.0), &on.skin, deep);
    assert_sound(&t.solid);
    assert_eq!(t.solid.euler(), 2);
    assert_near(t.solid.bounds().high.z, 20.0, 1e-9);
    assert_near(t.solid.bounds().high.x, 10.5, 0.01);
    // every point lies 1.5 mm below the old side, whose facets lie up to 0.01 mm inside of it each
    // way. Close to the ends those are nearer
    let points: Vec<V3> = Way::Engraved
        .textured(&t.solid, &bottle)
        .into_iter()
        .filter(|p| (1.6..=18.4).contains(&p.z))
        .take(500)
        .collect();
    assert!(points.len() > 100, "{}", points.len());
    for p in points {
        assert_near(bottle.distance_to(p), 1.5, 0.02);
    }
    // raised, a texture has to end before the part does
    let found = refusal(Way::Raised, &bottle, &on.skin, open);
    assert_eq!(found, Some(OffFace));
    // an open end in the middle of the side leaves a step, which is not what was asked for
    let short = TextureOptions {
        height: 10.0,
        ..open
    };
    let found = refusal(Way::Engraved, &bottle, &on.skin, short);
    assert_eq!(found, Some(OffFace));
    let inside = TextureOptions::new(Around(1), 10.0);
    let found = refusal(Way::Engraved, &bottle, &on.skin, inside);
    assert_eq!(found, None);
}

#[test]
fn a_patch_of_texture_runs_out_to_the_surface() {
    let part = barrel(-6.0, 26.0, [-22.0, 22.0]);
    let o = TextureOptions {
        relief: 1.0,
        fade: 3.0,
        ..TextureOptions::new(Width(12.0), 12.0)
    };
    let leaning = Direction::new(v3(1.0, 0.0, 1.0)).unwrap();
    for up in [Direction::Z, leaning] {
        let on = part.skin_at(v3(0.0, -20.0, 0.0), up).unwrap();
        let t = Way::Raised.put(&part, &even(1.0), &on, o);
        let s = &t.solid;
        assert_one_body(s, &part);
        // a pyramid without its top: 144 mm² below, 36 mm² above
        let rise = 1.0 - t.margin;
        let wanted = 144.0 * t.margin + rise * (144.0 + 36.0 + 72.0) / 3.0;
        assert_near(s.volume() - part.volume(), wanted, 144.0 * 0.03);
        // it ends on the facets of the barrel, without a step
        let textured = END_FACE.behind(&part);
        let is_textured = |t| s.face_numbers()[t] == textured;
        let mut ends = 0;
        for side in s
            .triangles()
            .filter(|&t| is_textured(t))
            .flat_map(|t| t.sides())
        {
            let point = s.corners()[side];
            let p = s.points()[point];
            let high = hypot(radius_of(p) + 6.0, p.z) - 26.0;
            assert!(high < 1.001 && high > -t.margin, "{high}");
            if !is_textured(s.pair()[side].triangle()) {
                assert!(high < 1e-6, "{high}");
                ends += 1;
            }
        }
        assert!(ends > 100, "{ends}");
    }
}

#[test]
fn a_texture_that_folds_or_leaves_its_face_is_refused_with_the_place() {
    let ring = ring_of(20.0, 7.0);
    let on = ring
        .whole_skin_at(v3(0.0, -27.0, 0.0), Direction::Z)
        .unwrap();
    let good = TextureOptions {
        cell: 1.0,
        ..TextureOptions::new(Around(8), on.length)
    };
    let deep = |relief: f64| TextureOptions { relief, ..good };
    let long = TextureOptions {
        height: on.length + 0.1,
        ..good
    };
    // deeper than the middle of the tube, over the axis, and longer than once around
    for (way, o, why) in [
        (Way::Raised, good, None),
        (Way::Engraved, deep(7.1), Some(TooDeep)),
        (Way::Raised, deep(13.1), Some(TooDeep)),
        (Way::Raised, long, Some(OverlapsItself)),
    ] {
        assert_eq!(refusal(way, &ring, &on.skin, o), why, "{way:?} {o:?}");
    }
    // on the inside of the ring, the axis is what is too close
    let e = ring
        .raised_texture(&bumps(1), &on.skin, deep(13.1), PLAIN)
        .unwrap_err();
    assert_near(radius_of(e.spot().unwrap()), 13.0, 0.3);
    // a waist with a bend of 5 mm folds when 6 mm stand on it
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    side.line_to(v2(20.0, 0.0))
        .unwrap()
        .arc_through(v2(15.0, 5.0), v2(20.0, 10.0))
        .unwrap()
        .line_to(v2(0.0, 10.0))
        .unwrap();
    let waist = turned(side, PLAIN);
    let inner = standing(&waist, v3(0.0, -15.0, 5.0));
    for (span, relief, why) in [
        (Width(5.0), 4.0, None),
        (Width(5.0), 5.1, Some(TooDeep)),
        (Around(3), 5.1, Some(TooDeep)),
    ] {
        let o = TextureOptions {
            relief,
            ..TextureOptions::new(span, 5.0)
        };
        assert_eq!(refusal(Way::Raised, &waist, &inner, o), why, "{o:?}");
    }
    let plate = stood(10.0, 10.0, 2.0);
    let flat = plate.whole_skin_at(v3(5.0, 5.0, 2.0), Direction::Y);
    assert_eq!(flat.unwrap_err().kind, CannotClose);
}

#[test]
fn a_hole_gets_a_texture_from_end_to_end_also_upside_down() {
    let hole = shifted(&barrel(-6.0, 20.0, [-45.0, 45.0]), 0.0, 0.0, 10.0);
    let part = upright(20.0, 20.0).cut(&hole).unwrap();
    let picture = map(24, 48, |x, y| 0.5 * bump(x, 2.0 * y) + 0.5 * y);
    let volumes = [Direction::Z, Direction::Z.reversed()].map(|up| {
        let on = part.whole_skin_at(v3(0.0, -14.0, 10.0), up).unwrap();
        let o = TextureOptions {
            relief: 0.9,
            low: TextureEnd::Open,
            high: TextureEnd::Open,
            ..TextureOptions::new(Around(10), on.length)
        };
        let t = Way::Engraved.put(&part, &picture, &on.skin, o);
        assert_sound(&t.solid);
        assert_eq!(t.solid.euler(), part.euler());
        // the hole leaves a pin on the axis
        assert_eq!(t.solid.shell_count(), 2);
        part.volume() - t.solid.volume()
    });
    // the ramp is the same from both ends of a barrel that is even
    assert!(volumes[0] > 100.0, "{volumes:?}");
    assert_near(volumes[0], volumes[1], 0.5);
}

#[test]
fn cells_join_where_the_map_is_flat_and_stay_where_it_is_not() {
    let part = stood(60.0, 60.0, 5.0);
    let top = part.skin_at(v3(30.0, 30.0, 5.0), Direction::Y).unwrap();
    let o = TextureOptions {
        relief: 1.0,
        ..TextureOptions::new(Width(48.0), 48.0)
    };
    let disk = map(120, 120, |x, y| {
        if hypot(x - 0.3, y - 0.3) < 0.1 {
            1.0
        } else {
            0.0
        }
    });
    let t = Way::Raised.put(&part, &disk, &top, o);
    // all cells would be 28,800 triangles. What is left mostly follows the round step
    let corners = Way::Raised.textured(&t.solid, &part);
    let total = corners.len() / 3;
    let is_edge = |c: &&[V3; 3]| {
        let middle = (c[0] + c[1] + c[2]) * (1.0 / 3.0);
        (hypot(middle.x - 20.4, middle.y - 39.6) - 4.8).abs() < 0.8
    };
    let edge = corners.as_chunks::<3>().0.iter().filter(is_edge).count();
    assert_eq!(total, t.triangles);
    assert!(edge > 120 && total - edge < 100, "{edge} of {total}");
    // a disk of 4.8 mm, and the margin everywhere else
    let wanted = 48.0 * 48.0 * 0.01 + PI * 4.8 * 4.8 * 0.99;
    assert_near(t.solid.volume() - part.volume(), wanted, 1.0);
    // a coarser tolerance needs less
    let dots = map(120, 120, |x, y| bump(6.0 * x, 6.0 * y));
    let fine = Way::Raised.put(&part, &dots, &top, o);
    let rough = Tolerance::new(0.05, 8.0).unwrap();
    let coarse = Way::Raised.put_within(&part, &dots, &top, o, rough);
    assert!(2 * coarse.triangles < fine.triangles);
    let slack = 48.0 * 48.0 * 0.01;
    assert_near(coarse.solid.volume(), fine.solid.volume(), slack);
}

/// Compares the least and the largest cell of a patch with small steps on the skin
#[track_caller]
fn assert_cells(part: &Solid, on: &Skin, size: V2) {
    const STEP: f64 = 0.001;
    let o = TextureOptions::new(Width(size.x), size.y);
    let pairs = map(48, 48, |x, y| bump(2.0 * x, 2.0 * y));
    let t = Way::Engraved.put(part, &pairs, on, o);
    let (mut least, mut largest) = (v2(9.0, 9.0), v2(0.0, 0.0));
    for i in 0..21 {
        for j in 0..21 {
            let share = |k: u32| f64::from(k) / 20.0 - 0.5;
            let p = v2(size.x * share(i), size.y * share(j));
            let here = on.place(p, 0.0);
            let grown = |way: V2| (on.place(p + way, 0.0) - here).len() / STEP;
            let (x, y) = (grown(v2(STEP, 0.0)), grown(v2(0.0, STEP)));
            least = v2(least.x.min(x), least.y.min(y));
            largest = v2(largest.x.max(x), largest.y.max(y));
        }
    }
    for (found, wanted) in [(t.least_cell(), least), (t.largest_cell(), largest)] {
        assert_near(found.x, wanted.x * t.cell.x, 0.002);
        assert_near(found.y, wanted.y * t.cell.y, 0.002);
    }
}

#[test]
fn the_cells_of_a_patch_tell_their_size_both_ways() {
    let part = barrel(-6.0, 26.0, [-40.0, 40.0]);
    let leaning = Direction::new(v3(0.0, 1.0, 1.0)).unwrap();
    let on = part.skin_at(v3(20.0, 0.0, 0.0), leaning).unwrap();
    assert_cells(&part, &on, v2(14.0, 14.0));
    let part = ball(20.0, PLAIN);
    let on = standing(&part, v3(20.0, 0.0, 0.0));
    for size in [v2(40.0, 2.0), v2(3.0, 34.0), v2(24.0, 24.0)] {
        assert_cells(&part, &on, size);
    }
}
