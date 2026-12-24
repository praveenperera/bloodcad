//! Broken meshes, and what a repaired one has to be

use bloodcad_kernel::{
    BoxPosition, Id, Mesh, Plane, PlaneName, RepairErrorKind, RepairOptions, Repaired, Solid,
    Triangle, V3, block, v3,
};

use crate::support::assert_near;

/// A cube around a place
pub(crate) fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

/// A mesh with loose triangles: no two share a point number
pub(crate) fn loose(s: &Solid, skip: &[usize], turn: &[usize]) -> Mesh {
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    for t in s.triangles().filter(|t| !skip.contains(&t.row())) {
        let first = points.len() as u32;
        points.extend(if turn.contains(&t.row()) {
            turned(s.triangle(t))
        } else {
            s.triangle(t)
        });
        triangles.push([first, first + 1, first + 2]);
    }
    Mesh::new(points, triangles).unwrap()
}

/// The triangles with a property
pub(crate) fn those(s: &Solid, fits: impl Fn([V3; 3]) -> bool) -> Vec<usize> {
    let mine = s.triangles().filter(|&t| fits(s.triangle(t)));
    mine.map(Triangle::row).collect()
}

/// A mesh without the triangles whose middle fits
pub(crate) fn torn(s: &Solid, gone: impl Fn(V3) -> bool) -> Mesh {
    let middle = |[a, b, c]: [V3; 3]| (a + b + c) * (1.0 / 3.0);
    loose(s, &those(s, |t| gone(middle(t))), &[])
}

/// The triangle seen from behind
pub(crate) fn turned([a, b, c]: [V3; 3]) -> [V3; 3] {
    [c, b, a]
}

/// The triangles of several solids and some more, where equal places are one point
pub(crate) fn soup(parts: &[&Solid], more: &[[V3; 3]]) -> Mesh {
    let mut places: Vec<[V3; 3]> = parts.iter().flat_map(|s| s.places()).collect();
    places.extend(more);
    Mesh::from_places(&places).unwrap()
}

/// The triangles of several solids, each with its own points
pub(crate) fn heap(parts: &[&Solid]) -> Mesh {
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    for s in parts {
        let first = points.len() as u32;
        let ids = |t: Triangle| t.sides().map(|h| first + s.corners()[h].row() as u32);
        triangles.extend(s.triangles().map(ids));
        points.extend(s.points().iter().copied());
    }
    Mesh::new(points, triangles).unwrap()
}

/// Four corners of a level square around the z axis, counterclockwise from above
pub(crate) fn square_at(half: f64, z: f64) -> [V3; 4] {
    [
        v3(-half, -half, z),
        v3(half, -half, z),
        v3(half, half, z),
        v3(-half, half, z),
    ]
}

/// The plane at a height, with what lies above it in front
pub(crate) fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

/// What of a solid lies above a height
pub(crate) fn above(s: &Solid, z: f64) -> Solid {
    let rest = BoxPosition::Corner(v3(-500.0, -500.0, z - 1000.0));
    s.cut(&block(v3(1000.0, 1000.0, 1000.0), rest).unwrap())
        .unwrap()
}

/// Leaves any doubt to the caller
pub(crate) fn doubted(most: f64) -> RepairOptions {
    RepairOptions {
        largest_doubt: most,
        ..RepairOptions::default()
    }
}

pub(crate) fn cut_at(plane: Plane) -> RepairOptions {
    RepairOptions {
        cut: Some(plane),
        ..RepairOptions::default()
    }
}

/// Repairs with the standard limits
#[track_caller]
pub(crate) fn mended(m: &Mesh) -> Repaired {
    mended_with(m, &RepairOptions::default())
}

/// Repairs, and looks whether the solid is closed, clean and as large as reported
#[track_caller]
pub(crate) fn mended_with(m: &Mesh, options: &RepairOptions) -> Repaired {
    let r = m.repair(options).unwrap();
    for (h, &other) in r.solid.pair().numbered() {
        let ends = |h: bloodcad_kernel::Side| [h, h.after()].map(|h| r.solid.corners()[h]);
        let [from, to] = ends(h);
        assert_eq!(r.solid.pair()[other], h);
        assert_eq!(ends(other), [to, from]);
    }
    assert_eq!(r.solid.self_crossing(), Ok(None));
    assert!(r.solid.volume() > 0.0);
    assert_near(r.solid.volume(), r.report.volume_after, 1e-9);
    assert_near(r.solid.area(), r.report.area_after, 1e-9);
    r
}

/// Why a repair fails
#[track_caller]
pub(crate) fn refusal(m: &Mesh, options: &RepairOptions) -> RepairErrorKind {
    m.repair(options).unwrap_err().kind
}

/// Whether the repair fails because the holes leave the volume open
#[track_caller]
pub(crate) fn assert_doubted(m: &Mesh) {
    let error = m.repair(&RepairOptions::default()).unwrap_err();
    assert!(
        matches!(error.kind, RepairErrorKind::UncertainVolume { share, most } if share > most),
        "{error:?}"
    );
    assert!(error.place.is_some());
}
