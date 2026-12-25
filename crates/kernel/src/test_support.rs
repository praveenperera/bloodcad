//! Shapes that the tests of several modules use

use crate::affine::Affine;
use crate::ids::{PointId, Table};
use crate::mesh::Mesh;
use crate::plane::{Axis, Direction};
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cylinder, torus};
use crate::solid::Solid;
use crate::vector::{ORIGIN, V3, v3};

/// A cube around a point
pub(crate) fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

/// A box with its lowest corner in a place
pub(crate) fn stood(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

/// A thin plate with a hole and a ring on it, slanted, and with long triangles as well as many small
/// ones. Its lowest point is 1 mm over the bed
pub(crate) fn ringed_plate() -> Solid {
    let plate = block(v3(40.0, 40.0, 1.0), BoxPosition::Center(ORIGIN)).unwrap();
    let hole = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    let lean = Axis {
        through: ORIGIN,
        direction: Direction::new(v3(3.0, 1.0, 2.0)).unwrap(),
    };
    let ringed = plate
        .cut(&cylinder(6.0, 4.0, hole).unwrap())
        .and_then(|s| s.union(&torus(12.0, 3.0, RingOptions::default()).unwrap()))
        .and_then(|s| s.moved(Affine::turn(28.0, lean)))
        .unwrap();
    let up = v3(0.0, 0.0, 1.0 - ringed.bounds().low.z);
    ringed.moved(Affine::shift(up)).unwrap()
}

/// How the second of two solids goes into one with the first
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Beside {
    AsItIs,
    InsideOut,
}

/// Both solids as one, just as they lie, which [`Mesh::to_solid`](crate::Mesh::to_solid) would
/// refuse where they cross
pub(crate) fn both_of(a: &Solid, b: &Solid, way: Beside) -> Solid {
    let mut points: Table<PointId, V3> = a.points().clone();
    let later: Table<PointId, PointId> = b.points().iter().map(|&p| points.push(p)).collect();
    let own = a.triangles().map(|t| t.sides().map(|h| a.corners()[h]));
    let other = b.triangles().map(|t| {
        let [i, j, k] = t.sides().map(|h| later[b.corners()[h]]);
        if way == Beside::InsideOut {
            [i, k, j]
        } else {
            [i, j, k]
        }
    });
    Solid::from_triangles(points, own.chain(other).collect(), None).unwrap()
}

/// A square box that may be thinner than [`block`] allows
pub(crate) fn flat_box(size: f64, height: f64) -> Solid {
    let s = stood(size, size, 1.0, ORIGIN);
    let points = s.points().map(|p| v3(p.x, p.y, p.z * height));
    Solid::from_sides(&points, s.weaving(), None)
}

/// The same surface with every triangle cut in four, several times
pub(crate) fn finely_cut(s: &Solid, times: usize) -> Solid {
    let mut places: Vec<[V3; 3]> = s.places().collect();
    for _ in 0..times {
        places = places
            .into_iter()
            .flat_map(|[p, q, r]| {
                let [a, b, c] = [(p + q) * 0.5, (q + r) * 0.5, (r + p) * 0.5];
                [[p, a, c], [a, q, b], [c, b, r], [a, b, c]]
            })
            .collect();
    }
    Mesh::from_places(&places).unwrap().to_solid().unwrap()
}

/// Whether two points are as near as `slack` along every axis
pub(crate) fn are_close(a: V3, b: V3, slack: f64) -> bool {
    [a.x - b.x, a.y - b.y, a.z - b.z]
        .iter()
        .all(|d| d.abs() <= slack)
}

/// Compares maps by where they carry the origin and two unit points
pub(crate) fn is_same_place(a: Affine, b: Affine, slack: f64) -> bool {
    are_close(a.origin, b.origin, slack) && are_close(a.x, b.x, slack) && are_close(a.y, b.y, slack)
}
