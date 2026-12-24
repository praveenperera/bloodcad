use std::collections::HashMap;

use super::{Hair, Nudge, Pairing, Sign, Stuck, clear_side};
use crate::affine::Affine;
use crate::boolean::Operation;
use crate::boolean::cutout::{NearPoint, NearTriangle};
use crate::boolean::which::{Both, Which};
use crate::bounds::Bounds;
use crate::exact::{Nudged, side_of_plane};
use crate::ids::Table;
use crate::solid::Solid;
use crate::test_support::cube;
use crate::vector::{ORIGIN, V3, v3};

/// Two solids that meet with all of their triangles
fn whole_pairing(p: &Solid, q: &Solid, op: Operation, mover: Which) -> Pairing {
    let near = Both {
        first: p.cutout_whole(p.bounds()),
        second: q.cutout_whole(q.bounds()),
    };
    let nudge = Nudge {
        mover,
        hair: Hair::Fine,
        stuck: Stuck::Forward,
    };
    Pairing::new(
        Both {
            first: p,
            second: q,
        },
        near,
        op,
        nudge,
    )
}

/// How often the crossings of two solids contradict each other, and how many the first one has
///
/// Along an edge the crossings have to add up to the change in how often the other solid surrounds
/// it. Around the line where two faces meet, as many crossings have to start it as end it
fn contradictions(p: &Solid, q: &Solid, op: Operation, mover: Which) -> (usize, usize) {
    let k = whole_pairing(p, q, op, mover);
    let mut count = 0;
    // two faces by the solid that they belong to
    let mut ends: HashMap<(NearTriangle, NearTriangle), i32> = HashMap::new();
    let mut met = 0;
    for own in [Which::First, Which::Second] {
        let near = &k.near[own];
        let tree = k.near[own.other()].tree(1e-8);
        let hits = k.hits(own, &tree).unwrap();
        if own == Which::First {
            met = hits.len();
        }
        // each point asked by itself, not from its neighbors
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        let around: Table<NearPoint, i32> = near
            .at
            .ids()
            .map(|v| k.winding_at(own, v, &tree, &mut stack, &mut found))
            .collect();
        count += usize::from(k.winding(own, &tree, &hits).unwrap() != around);
        for (h, &from) in near.corners.numbered() {
            if !near.leads(h) {
                continue;
            }
            let crossed: i32 = hits.iter().filter(|x| x.edge == h).map(|x| x.change).sum();
            let change = around[from] - around[near.corners[h.after()]];
            count += usize::from(change != crossed);
        }
        for x in &hits {
            let back = near.pair[x.edge].expect("nothing was left out");
            for h in [x.edge, back] {
                let along = if near.leads(h) { x.change } else { -x.change };
                let (faces, along) = match own {
                    Which::First => ((h.triangle(), x.face), along),
                    Which::Second => ((x.face, h.triangle()), -along),
                };
                *ends.entry(faces).or_default() += along;
            }
        }
    }
    count += ends.values().filter(|&&sum| sum != 0).count();
    (count, met)
}

#[test]
fn crossings_agree_with_each_other_for_blocks_that_share_corners_edges_and_faces() {
    let base = cube(2.0, 0.0, 0.0, 0.0);
    let ways = [
        (Operation::Union, Which::First),
        (Operation::Cut, Which::First),
        (Operation::Union, Which::Second),
        (Operation::Intersect, Which::Second),
    ];
    let mut met = 0;
    for turn in [0.0, 33.0] {
        let place = Affine::turn_x(turn).then(Affine::turn_z(2.0 * turn));
        let p = base.moved(place).unwrap();
        for n in 0..4 * 4 * 3 * 3 {
            let [x, y, z, size] = [n % 4, n / 4 % 4, n / 16 % 3, 1 + n / 48].map(f64::from);
            let q = cube(size, x - 1.0, y - 1.0, z).moved(place).unwrap();
            for (op, mover) in ways {
                let (wrong, crossings) = contradictions(&p, &q, op, mover);
                assert_eq!(wrong, 0, "{op:?} moving {mover:?} at {x} {y} {z}");
                met += usize::from(crossings > 0);
            }
        }
    }
    // how many of 1152 cross at all is what makes this a test
    assert!(met > 200, "{met}");
}

fn fixed(x: f64, y: f64, z: f64) -> Nudged {
    Nudged::still(v3(x, y, z))
}

/// A point of the first solid on the plane z = 1 that moves up or down
fn raised(up: f64) -> Nudged {
    Nudged::moving(v3(0.25, 0.25, 1.0), v3(0.0, 0.0, up))
}

#[test]
fn the_sign_of_a_volume_is_right_where_floats_see_zero() {
    let face = [
        fixed(0.1, 0.1, 0.1),
        fixed(0.3, 0.1, 0.1),
        fixed(0.1, 0.3, 0.1),
    ];
    let side = |z: f64| side_of_plane(face[0], face[1], face[2], fixed(0.2, 0.7, z));
    // one step of a float above and below the plane
    assert_eq!(side(0.100_000_000_000_000_02), Sign::Minus);
    assert_eq!(side(0.099_999_999_999_999_99), Sign::Plus);
    assert_eq!(side(0.1), Sign::Zero);
}

#[test]
fn a_point_on_a_plane_goes_where_the_imagined_move_takes_it() {
    let (a, b, c) = (
        fixed(0.0, 0.0, 1.0),
        fixed(1.0, 0.0, 1.0),
        fixed(0.0, 1.0, 1.0),
    );
    assert_eq!(side_of_plane(a, b, c, raised(1.0)), Sign::Minus);
    assert_eq!(side_of_plane(a, b, c, raised(-1.0)), Sign::Plus);
    // with no move along the normal the tinier one decides, and it goes up
    assert_eq!(side_of_plane(a, b, c, raised(0.0)), Sign::Minus);
}

#[test]
fn a_line_that_runs_past_a_box_at_an_angle_misses_it_and_one_through_a_corner_does_not() {
    let b = Bounds {
        low: v3(4.0, 0.0, -1.0),
        high: v3(5.0, 1.0, 1.0),
    };
    assert!(b.is_passed_by(ORIGIN, v3(5.0, 5.0, 0.0)));
    assert!(b.is_passed_by(ORIGIN, v3(5.0, 0.0, 5.0)));
    assert!(b.is_passed_by(v3(4.0, 5.0, 0.0), v3(4.5, 0.0, 5.0)));
    assert!(!b.is_passed_by(ORIGIN, v3(8.0, 1.0, 0.0)));
    assert!(!b.is_passed_by(ORIGIN, v3(4.0, 1.0, 0.0)));
    assert!(!b.is_passed_by(ORIGIN, ORIGIN));
    let sides: [(V3, V3, V3, Sign); 6] = [
        (ORIGIN, v3(3.0, 1.0, 9.0), v3(0.0, 1.0, 5.0), Sign::Plus),
        (ORIGIN, v3(3.0, 1.0, 9.0), v3(1.0, 0.0, -5.0), Sign::Minus),
        // on the line, and off it by less than the last digit can tell
        (ORIGIN, v3(3.0, 1.0, 9.0), v3(1.5, 0.5, 0.0), Sign::Zero),
        (
            v3(0.1, 0.1, 0.0),
            v3(0.7, 0.7, 0.0),
            v3(0.3, 0.300_000_000_000_000_04, 0.0),
            Sign::Zero,
        ),
        // off it by less than what counts as zero, and by more
        (ORIGIN, v3(0.0, 3.0, 1.0), v3(1e-100, 1.0, 0.0), Sign::Zero),
        (ORIGIN, v3(0.0, 3.0, 1.0), v3(1e-60, 1.0, 0.0), Sign::Minus),
    ];
    for (p, q, at, side) in sides {
        assert_eq!(clear_side([p, q, at].map(Nudged::still)), side, "{at:?}");
    }
}

/// What `pierce` puts together from questions about points and sides seen from above, against five
/// volumes in space: the ends lie on both sides of the plane, and the line turns the same way
/// around every side of the triangle. `Proofs/Pieces.lean` proves the parts and not this whole
#[test]
fn an_edge_crosses_a_triangle_just_where_five_volumes_say_so() {
    let base = cube(2.0, 0.0, 0.0, 0.0);
    let (mut crossed, mut beside) = (0, 0);
    for turn in [0.0, 33.0] {
        let place = Affine::turn_x(turn).then(Affine::turn_z(2.0 * turn));
        let p = base.moved(place).unwrap();
        for n in 0..4 * 4 * 3 * 3 {
            let [x, y, z, size] = [n % 4, n / 4 % 4, n / 16 % 3, 1 + n / 48].map(f64::from);
            let q = cube(size, x - 1.0, y - 1.0, z).moved(place).unwrap();
            let k = whole_pairing(&p, &q, Operation::Cut, Which::First);
            for own in Which::BOTH {
                let near = &k.near[own];
                let edges = near.corners.ids().filter(|&h| near.leads(h));
                let faces = || k.near[own.other()].triangles.ids();
                for (h, t) in edges.flat_map(|h| faces().map(move |t| (h, t))) {
                    let ends = [near.corners[h], near.corners[h.after()]];
                    let [from, to] = ends.map(|v| k.nudged(own, v));
                    let [a, b, c] = k.face_corners(own.other(), t);
                    let behind = side_of_plane(a, b, c, from).count();
                    let turns = [(a, b), (b, c), (c, a)]
                        .map(|(a, b)| side_of_plane(from, to, a, b).count());
                    let passes =
                        turns == [turns[0]; 3] && behind == -side_of_plane(a, b, c, to).count();
                    let change = k.pierce(own, h, t).map_or(0, |hit| hit.change);
                    assert_eq!(change, if passes { behind } else { 0 }, "{n} {own:?}");
                    crossed += usize::from(passes);
                    beside += usize::from(k.passes_beside(own, ends, t));
                }
            }
        }
    }
    assert!(crossed > 1_500 && beside > 40_000, "{crossed} {beside}");
}
