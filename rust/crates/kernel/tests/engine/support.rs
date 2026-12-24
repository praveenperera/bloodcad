//! Shapes and questions that several modules use

use std::collections::HashSet;
use std::fmt::Debug;

use bloodcad_kernel::{
    Affine, Affine2, BoxPosition, Curve, Drawing, Loop, Mesh, ORIGIN, PointId, Profile,
    RectanglePosition, ShapeError, ShapeErrorKind, Solid, Table, Tolerance, V2, V3, block, v2, v3,
};

#[track_caller]
pub fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
pub fn assert_close(found: V2, x: f64, y: f64, off: f64) {
    assert!(
        found.distance_to(v2(x, y)) <= off,
        "{found:?} instead of ({x}, {y})"
    );
}

#[track_caller]
pub fn assert_refused<T: Debug>(made: Result<T, ShapeError>, kind: ShapeErrorKind) {
    assert_eq!(made.expect_err("this has to be refused").kind, kind);
}

/// Every edge has two triangles that run along it in opposite ways, and no other one does
#[track_caller]
pub fn assert_sound(s: &Solid) {
    let mut seen = HashSet::new();
    for h in s.pair().ids() {
        let g = s.pair()[h];
        let (from, to) = (s.corners()[h], s.corners()[h.after()]);
        assert_eq!(s.pair()[g], h);
        assert_eq!((s.corners()[g], s.corners()[g.after()]), (to, from));
        assert!(seen.insert((from, to)), "an edge comes twice");
    }
    assert_eq!(s.self_crossing().unwrap(), None);
}

pub fn tolerance(chord: f64, degrees: f64) -> Tolerance {
    Tolerance::new(chord, degrees).unwrap()
}

pub fn shift(x: f64, y: f64, z: f64) -> Affine {
    Affine::shift(v3(x, y, z))
}

/// A cube around a point
pub fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

/// A box with its lowest corner in a place
pub fn stood(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

/// A box in the corner between the axes
pub fn cornered(x: f64, y: f64, z: f64) -> Solid {
    stood(x, y, z, ORIGIN)
}

pub fn rectangle(width: f64, height: f64) -> Loop {
    Loop::rectangle(width, height, RectanglePosition::default()).unwrap()
}

pub fn circle(radius: f64) -> Loop {
    Loop::circle(radius).unwrap()
}

pub fn polygon(points: &[V2]) -> Loop {
    Loop::polygon(points).unwrap()
}

pub fn profile(outline: Loop) -> Profile {
    Profile::new(outline).unwrap()
}

pub fn drawing(outline: Loop) -> Drawing {
    profile(outline).into()
}

/// An outline moved in its sketch
pub fn aside(l: &Loop, x: f64, y: f64) -> Loop {
    l.moved(Affine2::shift(x, y)).unwrap()
}

/// Where the curves of an outline start
pub fn corners_of(l: &Loop) -> Vec<V2> {
    l.curves().iter().map(|c| c.from_point()).collect()
}

/// The arc through three points
pub fn arc(points: [V2; 3]) -> Curve {
    let mut p = bloodcad_kernel::Path::start(points[0]).unwrap();
    p.arc_through(points[1], points[2]).unwrap();
    p.curves()[0]
}

/// The point numbers of each triangle of a solid
pub fn numbers_of(s: &Solid) -> Vec<[u32; 3]> {
    let number = |p: PointId| u32::try_from(bloodcad_kernel::Id::row(p)).unwrap();
    s.to_mesh()
        .triangles()
        .iter()
        .map(|t| t.map(number))
        .collect()
}

pub fn places_of(points: &Table<PointId, V3>) -> Vec<V3> {
    points.iter().copied().collect()
}

/// The surfaces of two solids in one mesh, however they lie, the second one turned inside out if
/// asked
pub fn mesh_of_two(a: &Solid, b: &Solid, inward: bool) -> Mesh {
    let mut points = places_of(a.points());
    let first = u32::try_from(points.len()).unwrap();
    points.extend(b.points().iter());
    let mut triangles = numbers_of(a);
    triangles.extend(numbers_of(b).into_iter().map(|t| {
        let [i, j, k] = t.map(|c| c + first);
        if inward { [i, k, j] } else { [i, j, k] }
    }));
    Mesh::new(points, triangles).unwrap()
}

/// Repeatable random numbers (Lehmer)
pub struct Rolls(pub u64);

impl Rolls {
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0 * 48271 % 2_147_483_647;
        low + (high - low) * self.0 as f64 / 2_147_483_647.0
    }
}
