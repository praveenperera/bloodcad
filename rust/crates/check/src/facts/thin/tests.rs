//! What a search says when it cannot look at everything, and walks along surfaces of very low triangles

use super::*;
use crate::overlap::Owner;
use crate::test_support::{brick, cavity, globe, mesh};

fn solid(triangles: &[[Point; 3]]) -> Solid {
    Solid::new(mesh(triangles), Owner::Nobody)
}

fn searched(solids: &[&Solid], most: f64, work: u64) -> Searched {
    thinnest(&Shape::new(solids.to_vec()), most, None, work)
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
