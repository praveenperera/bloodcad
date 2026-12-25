//! What a search says when it cannot look at everything, and walks along surfaces of very low triangles

use super::look::thin_places;
use super::plate::{Half, Rim, Slope};
use super::*;
use crate::overlap::Owner;
use crate::test_support::{Dice, brick, cavity, globe, mesh};

fn solid(triangles: &[[Point; 3]]) -> Solid {
    Solid::new(mesh(triangles), Owner::Nobody)
}

fn searched(solids: &[&Solid], most: f64, work: u64) -> Searched {
    thinnest(&Shape::new(solids.to_vec()), most, None, work)
}

/// A size of which small ones come nearly as often as large ones
fn size(dice: &mut Dice, least: f64, most: f64) -> f64 {
    let [low, high] = [least, most].map(|x| x.sqrt().sqrt());
    let root = dice.between(low, high);
    (root * root) * (root * root)
}

/// A ball with a room in it, 0.5 mm below its top and more elsewhere
fn hollow_ball() -> Solid {
    let mut all = globe(24, 48, Point::new(10.0, 10.0, 10.0));
    all.extend(cavity([-3.0, -3.0, -3.0], [3.0, 3.0, 8.0]));
    solid(&all)
}

#[test]
fn work_that_runs_out_is_never_a_yes() {
    let ball = hollow_ball();
    let Searched::Thinnest(whole) = searched(&[&ball], 5.0, WORK) else {
        panic!("a thin wall is there");
    };
    let (mut without, mut with, mut finished) = (0, 0, 0);
    let mut work = 1;
    while work < 1 << 24 {
        match searched(&[&ball], 5.0, work) {
            Searched::Unfinished(None) => without += 1,
            Searched::Unfinished(Some(thin)) => {
                assert!(thin.thick >= whole.thick, "{thin:?} {whole:?}");
                with += 1;
            }
            Searched::Thinnest(thin) => {
                assert_eq!(thin, whole);
                finished += 1;
            }
            other => panic!("{other:?} after {work} steps"),
        }
        // a part without a thin wall is not known to have none before all was looked at
        let other = searched(&[&ball], whole.thick - 1e-3, work);
        assert!(
            matches!(other, Searched::AllThick | Searched::Unfinished(None)),
            "{other:?}"
        );
        if work < 1000 {
            assert_eq!(other, Searched::Unfinished(None), "{work}");
        }
        work += work / 2 + 1;
    }
    assert!(
        without > 0 && with > 0 && finished > 0,
        "{without} {with} {finished}"
    );
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let ball = hollow_ball();
    let with = |threads: usize, work: u64| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        pool.unwrap().install(|| searched(&[&ball], 5.0, work))
    };
    for work in [100, 3000, 50_000, 200_000, 1_000_000, WORK] {
        let one = with(1, work);
        for threads in [2, 3, 8] {
            assert_eq!(with(threads, work), one, "{work} {threads}");
        }
    }
}

#[test]
fn an_open_surface_is_not_known() {
    let mut open = brick([0.0; 3], [5.0; 3]);
    open.pop();
    assert_eq!(
        searched(&[&solid(&open)], 1.0, WORK),
        Searched::Unclear(None)
    );
    // what was found in the solid before it still is a wall
    let sheet = solid(&brick([0.0, 0.0, 9.0], [5.0, 5.0, 9.5]));
    let both = searched(&[&sheet, &solid(&open)], 1.0, WORK);
    assert!(
        matches!(both, Searched::Unclear(Some(t)) if t.thick == 0.5),
        "{both:?}"
    );
}

#[test]
fn a_box_without_surface_is_not_known() {
    let block = solid(&brick([0.0; 3], [5.0; 3]));
    let shape = Shape::new(vec![&block]);
    let within = |low: f64, high: f64| {
        let corner = |x: f64| Point::new(x, x, x);
        let b = Bounds {
            low: corner(low),
            high: corner(high),
        };
        thinnest(&shape, 1.0, Some(b), WORK)
    };
    assert_eq!(within(1.0, 2.0), Searched::NoSurface);
    assert_eq!(within(6.0, 7.0), Searched::NoSurface);
    assert_eq!(within(4.0, 7.0), Searched::AllThick);
}

/// A needle with one face, and behind it only triangles as low as rounding is there
#[test]
fn a_walk_around_low_triangles_ends_where_it_began() {
    let tip = Point::new(1000.0, 0.0, 0.0);
    let rim: Vec<Point> = [
        [0.005, 0.0],
        [0.0045, -0.002],
        [0.003, -0.0038],
        [0.001, -0.0048],
        [-0.001, -0.0048],
        [-0.003, -0.0038],
        [-0.0045, -0.002],
        [-0.005, 0.0],
    ]
    .map(|[y, z]| Point::new(1000.2, y, z))
    .to_vec();
    let mut all: Vec<[Point; 3]> = (0..rim.len())
        .map(|k| [tip, rim[(k + 1) % rim.len()], rim[k]])
        .collect();
    all.extend((1..rim.len() - 1).map(|k| [rim[0], rim[k], rim[k + 1]]));
    let needle = solid(&all);
    let surface = Surface::new(&needle).unwrap();
    let has_normal: Vec<bool> = (0..rim.len())
        .map(|i| surface.normal(i).is_some())
        .collect();
    let wide = rim.len() - 1;
    assert_eq!(has_normal.iter().filter(|&&n| n).count(), 1);
    assert!(has_normal[wide]);

    let at = Point::new(1000.1, 0.0, 0.0);
    let plane = InPlane {
        at,
        on: Point::new(0.0, 1.0, 0.0),
        across: Point::new(0.0, 0.0, 1.0),
        side: Point::new(1.0, 0.0, 0.0),
        reach: 10.0,
    };
    let steps = AtomicU64::new(0);
    let mut out = Vec::new();
    surface.along_faces(&plane, wide, at, &mut out, &Work::new(&steps, 1 << 20));
    assert_eq!(out.len(), rim.len(), "{out:?}");
}

/// A place beside a corner that is out of the piece would be asked again and again
#[test]
fn thin_places_are_inside_of_their_piece() {
    let mut dice = Dice(11);
    let (mut sharp, mut seen) = (0, 0);
    for _ in 0..20_000 {
        // triangles with a corner of 0.05 to 60 degrees
        let (long, wide) = (dice.between(0.1, 20.0), size(&mut dice, 0.001, 1.0));
        let corner = |x: f64, y: f64| Point::new(x, y, 0.0);
        let other = dice.between(0.2, 1.0) * long;
        let t = Triangle::new(
            [
                corner(0.0, 0.0),
                corner(long, 0.0),
                corner(other, other * wide),
            ],
            [0, 1, 2],
        );
        sharp += usize::from(wide < 0.1);
        let plate = Plate::new(&t).unwrap();
        let [x, y] = [0, 1].map(|_| dice.between(-0.8, 0.8));
        let below = Point::new(0.0, 0.0, -size(&mut dice, 0.1, 30.0));
        let slope = Slope::new(&plate, below, -Point::new(x, y, 1.0).unit());
        // also where a way on leads right into the sharp corner
        let on = Point::new(x, y * dice.between(0.0, 0.01), 1.0).unit();
        let deep = Slope::new(&plate, Point::new(0.0, 0.0, -30.0), -on);
        assert!(!thin_places(&plate.whole(), &deep, 1e-6).is_empty());
        // only what is above the lower face, and with the sharp corner cut off
        let [a, b] = [0.1, 0.4].map(|most| dice.between(0.0, most) * long);
        let cut = Half::left([0.5 * (a + b), a - b], [a, 0.0]);
        let cut = if cut.of([long, 0.0]) > 0.0 {
            cut
        } else {
            cut.other()
        };
        let halves = [slope.above(), cut];
        let piece = halves
            .into_iter()
            .try_fold(plate.whole(), |piece, h| piece.within(h, Rim::Side));
        let Some(piece) = piece.filter(|p| p.width() > 1e-5) else {
            continue;
        };
        seen += 1;
        let places = thin_places(&piece, &slope, 1e-6);
        for place in places {
            let at = place.at;
            let room = piece.sides().map(|(a, b, _)| Half::left(a, b).of(at));
            let least = room.fold(f64::INFINITY, f64::min);
            assert!(least > 0.0, "{piece:?} {slope:?} {at:?} {least}");
        }
    }
    assert!(sharp > 1000 && seen > 1000, "{sharp} {seen}");
}

/// A block with a step, and a shallow valley in its lower floor. Where the valley comes to the foot of the step, a triangle
/// as low as rounding is between them, and the floor there looks like the edge of a dent
#[test]
fn the_air_over_a_shallow_valley_is_no_wall() {
    let [left, right] = [-5.0, 5.0];
    let mut dice = Dice(5);
    for _ in 0..3000 {
        // the foot of the step, how far it is above the end of the valley, and where the valley leads to
        let half = size(&mut dice, 0.02, 0.3);
        let deep = size(&mut dice, 0.0001, 0.003);
        let (x, y) = (
            dice.between(-1.5, 1.5) * half,
            dice.between(0.1, 2.0) * half,
        );
        let up = dice.between(-0.05, 0.1) * y;
        let p = |[x, y, z]: [f64; 3]| Point::new(1000.0 + x, y, z);
        let foot = [
            [left, 0.0, 5.0],
            [-half, 0.0, 5.0],
            [half, 0.0, 5.0],
            [right, 0.0, 5.0],
        ];
        let end = [0.0, 0.0, 5.0 - deep];
        let valley = [x, y, 5.0 + up];
        let mut all = Vec::new();
        let mut fan = |around: [f64; 3], rim: &[[f64; 3]]| {
            for pair in rim.windows(2) {
                if pair[0] != around && pair[1] != around {
                    all.push([p(around), p(pair[0]), p(pair[1])]);
                }
            }
        };
        let (front, back) = ([left, 10.0, 5.0], [right, 10.0, 5.0]);
        let floor = [
            foot[0], foot[1], end, foot[2], foot[3], back, front, foot[0],
        ];
        fan(valley, &floor);
        fan(foot[1], &[foot[2], end]);
        // the step, its top and the rest of a block from z 0 to 10 and from y -10 on
        let top = [[left, 0.0, 10.0], [right, 0.0, 10.0]];
        fan(top[0], &[foot[3], foot[2], foot[1], foot[0]]);
        fan(top[0], &[top[1], foot[3]]);
        let far = [[left, -10.0, 10.0], [right, -10.0, 10.0]];
        fan(top[0], &[far[0], far[1], top[1]]);
        let low = |q: [f64; 3]| [q[0], q[1], 0.0];
        fan(low(front), &[low(back), low(far[1]), low(far[0])]);
        fan(front, &[back, low(back), low(front)]);
        fan(far[0], &[low(far[0]), low(far[1]), far[1]]);
        for (side, is_around_left) in [(0, false), (1, true)] {
            let own = [left, right][side];
            let mut rim = [
                [own, 10.0, 0.0],
                [own, 10.0, 5.0],
                [own, 0.0, 5.0],
                [own, 0.0, 10.0],
                [own, -10.0, 10.0],
                [own, -10.0, 0.0],
            ];
            if !is_around_left {
                rim.reverse();
            }
            fan([own, 0.0, 5.0], &[&rim[..], &rim[..1]].concat());
        }
        let block = solid(&all);
        assert_eq!(
            searched(&[&block], 4.0, WORK),
            Searched::AllThick,
            "{half} {deep} {x} {y} {up}"
        );
    }
}

/// Two halves of a slightly round face that lean a little against each other, so that one stands out above and the other one
/// below. The steps between them are two very low triangles of one plane that look at each other and share a corner
#[test]
fn where_a_low_step_changes_its_side_nothing_is_thin() {
    for lean in [1e-5, 3e-5, 1e-4, 3e-4, 1e-3, 1e-2] {
        let p = |x: f64, y: f64, z: f64| Point::new(x, y, z);
        let own = |z: f64| p(0.0, 0.0, z);
        let other = |z: f64| p(0.0, lean * z, z);
        let corner = |x: f64, y: f64, z: f64| p(5.0 * x, y, 5.0 * z);
        let [a, b] = [corner(-1.0, -0.5, -1.0), corner(-1.0, -0.5, 1.0)];
        let [c, d] = [
            corner(1.0, -0.5 - 5.0 * lean, -1.0),
            corner(1.0, 5.0 * lean - 0.5, 1.0),
        ];
        let back = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let [e, f, g, h] = back.map(|[x, z]| corner(x, -10.0, z));
        let middle = own(0.0);
        let (low, high) = ([own(-5.0), other(-5.0)], [own(5.0), other(5.0)]);
        let mut all = Vec::new();
        let mut fan = |rim: &[Point]| {
            all.extend((2..rim.len()).map(|k| [rim[0], rim[k - 1], rim[k]]));
        };
        fan(&[middle, low[0], a, b, high[0]]);
        fan(&[middle, high[1], d, c, low[1]]);
        fan(&[middle, high[0], high[1]]);
        fan(&[middle, low[1], low[0]]);
        fan(&[e, f, g, h]);
        fan(&[a, e, h, b]);
        fan(&[d, g, f, c]);
        fan(&[e, a, low[0], low[1], c, f]);
        fan(&[h, g, d, high[1], high[0], b]);
        let block = solid(&all);
        assert_eq!(searched(&[&block], 5.0, WORK), Searched::AllThick, "{lean}");
    }
}

/// `along_dents` continues into a wide triangle cut by the plane and keeps `along_faces` on the same plane
#[test]
fn along_dents_continues_across_a_wide_triangle_without_shifting_the_plane() {
    // a stepped plate: a dent edge runs along y = 0, z = 5 from x = 0 to x = 4 (where an upper wall ends),
    // and beyond x = 4 the flat top at z = 5 continues with a wide triangle extending to y = +40
    let p = |x, y, z| Point::new(x, y, z);
    let mut all = Vec::new();
    // upper block sitting on y in [-10, 0], x in [0, 4], z in [5, 10]
    // lower slab covering x in [0, 12], y in [-10, 40], z in [0, 5]
    let d0 = p(0.0, 0.0, 5.0);
    let d1 = p(4.0, 0.0, 5.0); // dent end (`end`)
    let u0 = p(0.0, 0.0, 10.0);
    let u1 = p(4.0, 0.0, 10.0);
    let ub0 = p(0.0, -10.0, 10.0);
    let ub1 = p(4.0, -10.0, 10.0);
    let lb0 = p(0.0, -10.0, 5.0);
    let lb1 = p(4.0, -10.0, 5.0);
    let lb2 = p(12.0, -10.0, 5.0);
    let f0 = p(0.0, 40.0, 5.0);
    let f2 = p(12.0, 40.0, 5.0);
    // bottom of slab at z = 0
    let b_lb0 = p(0.0, -10.0, 0.0);
    let b_lb2 = p(12.0, -10.0, 0.0);
    let b_f0 = p(0.0, 40.0, 0.0);
    let b_f2 = p(12.0, 40.0, 0.0);

    // upper block faces (outward normals)
    all.extend([
        // front wall at y = 0 (+y): meets top of slab at dent edge d0->d1
        [d0, u1, d1],
        [d0, u0, u1],
        // top at z = 10 (+z)
        [u0, ub1, u1],
        [u0, ub0, ub1],
        // right wall at x = 4 (+x)
        [d1, ub1, lb1],
        [d1, u1, ub1],
        // back wall at y = -10 (-y)
        [lb0, ub1, ub0],
        [lb0, lb1, ub1],
        // left wall at x = 0 (-x)
        [d0, ub0, u0],
        [d0, lb0, ub0],
    ]);
    // slab top at z = 5 (+z), leaving out the upper block footprint [0..4] x [-10..0]:
    // `[d1, lb2, f2]` crosses y = 0 cleanly toward +x while its centroid lies far off in +y (at y = +10)
    all.extend([[d0, d1, f0], [d1, f2, f0], [d1, lb2, f2], [d1, lb1, lb2]]);
    // slab outer sides and bottom
    all.extend([
        // left x = 0 (-x)
        [b_lb0, lb0, d0],
        [b_lb0, d0, f0],
        [b_lb0, f0, b_f0],
        // back y = -10 (-y)
        [b_lb0, b_lb2, lb2],
        [b_lb0, lb2, lb1],
        [b_lb0, lb1, lb0],
        // right x = 12 (+x)
        [b_lb2, b_f2, f2],
        [b_lb2, f2, lb2],
        // front y = 40 (+y)
        [b_f0, f0, f2],
        [b_f0, f2, b_f2],
        // bottom z = 0 (-z)
        [b_lb0, b_f0, b_f2],
        [b_lb0, b_f2, b_lb2],
    ]);
    let shape_solid = solid(&all);
    assert!(
        shape_solid.mesh.report().is_clean(),
        "{:?}",
        shape_solid.mesh.report()
    );
    let surface = Surface::new(&shape_solid).unwrap();
    // find the dent side d0 -> d1
    let first = (0..surface.solid.mesh.count())
        .flat_map(|f| (0..3).map(move |k| Side::new(f, k)))
        .find(|&s| surface.has_dent(s) && surface.ends(s) == [d0, d1])
        .expect("dent edge d0 -> d1");
    let plane = InPlane {
        at: d0,
        on: Point::new(1.0, 0.0, 0.0),
        across: Point::new(0.0, 0.0, -1.0),
        side: Point::new(0.0, 1.0, 0.0),
        reach: 10.0,
    };
    let steps = AtomicU64::new(0);
    let work = Work::new(&steps, 1 << 20);
    let mut out = Vec::new();
    let (face, at, side) = surface
        .along_dents(&plane, first, &mut out, &work)
        .expect("must continue across the wide triangle into the flat top");
    assert_eq!(at, d1, "slicing plane must stay on end without shifting");
    let walk = InPlane { side, ..plane };
    surface.along_faces(&walk, face, at, &mut out, &work);
    let far = out.last().copied().unwrap()[0];
    assert!(far >= 11.9, "outline should reach x = 12, got {out:?}");
}

/// `thin_places` scales the `AT_ONCE` inward cap by `through` on oblique downhill edges
#[test]
fn thin_places_scales_inward_cap_by_through_on_oblique_edges() {
    // a sloped plate with downhill along -x, truncated by an oblique edge `(10, 2) -> (0, 0)` (`through ~ 0.196`)
    let t = Triangle::new(
        [
            Point::new(0.0, 0.0, 0.0),
            Point::new(10.0, 0.0, 0.0),
            Point::new(10.0, 2.0, 0.0),
        ],
        [0, 1, 2],
    );
    let plate = Plate::new(&t).unwrap();
    // downhill along -x with slope 0.3 (>= SLOW), thickness 1.0 at x = 0
    let slope = Slope::new(
        &plate,
        Point::new(0.0, 0.0, -1.0),
        -Point::new(0.3, 0.0, 1.0).unit(),
    );
    let places = thin_places(&plate.whole(), &slope, 1e-6);
    assert!(!places.is_empty());
    // measure in `plate`'s 2D frame where `thin_places` returns coordinates
    let (a, b) = (plate.below(t.at[2]).0, plate.below(t.at[0]).0);
    let side = [b[0] - a[0], b[1] - a[1]];
    let size = (side[0] * side[0] + side[1] * side[1]).sqrt();
    let out = [side[1] / size, -side[0] / size];
    let on = plate.below(Point::new(-1.0, 0.0, 0.0)).0;
    let through = out[0] * on[0] + out[1] * on[1];
    assert!(through > 0.15 && through < 0.25, "{through}");
    for p in places {
        // distance from `p.at` to the oblique edge along the downhill direction `on`
        let perp = (a[0] - p.at[0]) * out[0] + (a[1] - p.at[1]) * out[1];
        let walk_along_on = perp / through;
        assert!(
            walk_along_on <= super::further::AT_ONCE * p.thick,
            "walk {walk_along_on} > AT_ONCE * thick ({}) for through={through}",
            super::further::AT_ONCE * p.thick
        );
    }
}
