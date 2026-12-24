//! Free surfaces and the solids that they become, against the shapes that they follow

use std::collections::{HashMap, HashSet};

use bloodcad_kernel::{
    FaceNumber, FreeSurface, FreeformError, FreeformErrorKind, Id, LineEnds, ORIGIN, PointId, Side,
    Solid, SurfaceOptions, Tolerance, V3, trig::sin_cos_degrees, v3,
};

#[path = "freeform/controls.rs"]
mod controls;
#[path = "freeform/guides.rs"]
mod guides;
#[path = "freeform/lofts.rs"]
mod lofts;
#[path = "freeform/patches.rs"]
mod patches;
#[path = "freeform/surfaces.rs"]
mod surfaces;
#[path = "freeform/sweeps.rs"]
mod sweeps;

/// Rows that are rings, and open columns
const RINGS: SurfaceOptions = SurfaceOptions {
    rows: LineEnds::Ring,
    columns: LineEnds::Open,
};

/// Fails unless two numbers are close
#[track_caller]
fn assert_near(found: f64, wanted: f64, slack: f64) {
    assert!((found - wanted).abs() <= slack, "{found} is not {wanted}");
}

/// Fails unless a solid is closed, with each edge once, and does not pass through itself
#[track_caller]
fn assert_sound(s: &Solid) {
    let ends = |h| (s.corners()[h], s.corners()[Side::after(h)]);
    let mut seen: HashSet<(PointId, PointId)> = HashSet::new();
    for (h, &g) in s.pair().numbered() {
        let (from, to) = ends(h);
        assert_eq!(s.pair()[g], h);
        assert_eq!(ends(g), (to, from));
        assert!(
            seen.insert((from, to)),
            "an edge has more than two triangles"
        );
    }
    assert_eq!(s.self_crossing(), Ok(None));
}

/// How many closed surfaces a solid has
fn shell_count(s: &Solid) -> usize {
    fn top(of: &mut HashMap<PointId, PointId>, mut p: PointId) -> PointId {
        while let Some(&q) = of.get(&p) {
            p = q;
        }
        p
    }
    let mut above = HashMap::new();
    let mut count = s.points().len();
    for (h, &p) in s.corners().numbered() {
        let (a, b) = (top(&mut above, p), top(&mut above, s.corners()[h.after()]));
        if a != b {
            above.insert(a, b);
            count -= 1;
        }
    }
    count
}

#[track_caller]
fn refusal<T>(tried: Result<T, FreeformError>) -> FreeformError {
    match tried {
        Ok(_) => panic!("this works"),
        Err(e) => e,
    }
}

#[track_caller]
fn kind_of<T>(tried: Result<T, FreeformError>) -> FreeformErrorKind {
    refusal(tried).kind
}

/// Coarse facets, so that a test can compare every point with every triangle
fn coarse() -> Tolerance {
    Tolerance::new(0.05, 20.0).unwrap()
}

/// 80 x 80 mm, 30 mm high in the middle, with a radius of 50 mm there in both directions
fn saddle(count: usize) -> FreeSurface {
    FreeSurface::along(count, count, SurfaceOptions::default(), |u, v| {
        let (x, y) = (80.0 * u - 40.0, 80.0 * v - 40.0);
        v3(x, y, (x * x - y * y) / 100.0 + 30.0)
    })
    .unwrap()
}

/// Rings from the equator of a ball up to a share of the way to its top
fn ball(rows: usize, columns: usize, radius: f64, share: f64) -> FreeSurface {
    FreeSurface::along(rows, columns, RINGS, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (h, w) = sin_cos_degrees(90.0 * share * v);
        v3(radius * w * c, radius * w * s, radius * h)
    })
    .unwrap()
}

fn middle([a, b, c]: [V3; 3]) -> V3 {
    (a + b + c) * (1.0 / 3.0)
}

/// The distance from a point to a triangle, by its plane and its three sides
fn gap_to([a, b, c]: [V3; 3], p: V3) -> f64 {
    let n = (b - a).cross(c - a).unit();
    let is_over = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(q, r)| (r - q).cross(p - q).dot(n) >= 0.0);
    if is_over {
        return (p - a).dot(n).abs();
    }
    [(a, b), (b, c), (c, a)]
        .iter()
        .map(|&(q, r)| {
            let way = r - q;
            let share = ((p - q).dot(way) / way.dot(way)).clamp(0.0, 1.0);
            (p - q - way * share).len()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The triangles of one face
fn face(s: &Solid, f: FaceNumber) -> Vec<[V3; 3]> {
    s.face_numbers()
        .numbered()
        .filter(|(_, of)| **of == f)
        .map(|(t, _)| s.triangle(t))
        .collect()
}

fn gap_to_all(triangles: &[[V3; 3]], p: V3) -> f64 {
    triangles
        .iter()
        .map(|&t| gap_to(t, p))
        .fold(f64::INFINITY, f64::min)
}

/// The least and the most distance between middles of some triangles of one face and another face
fn wall_between(s: &Solid, from: FaceNumber, to: FaceNumber) -> [f64; 2] {
    let to = face(s, to);
    face(s, from)
        .into_iter()
        .step_by(7)
        .map(|t| gap_to_all(&to, middle(t)))
        .fold([f64::INFINITY, 0.0], |[low, high], gap| {
            [low.min(gap), high.max(gap)]
        })
}

#[test]
fn the_helpers_measure_what_they_say() {
    let t = [ORIGIN, v3(4.0, 0.0, 0.0), v3(0.0, 4.0, 0.0)];
    assert_near(gap_to(t, v3(1.0, 1.0, -3.0)), 3.0, 1e-12);
    assert_near(gap_to(t, v3(2.0, -3.0, 4.0)), 5.0, 1e-12);
    assert_near(gap_to(t, v3(-3.0, -4.0, 0.0)), 5.0, 1e-12);
    assert_eq!(PointId::new(3).row(), 3);
}
