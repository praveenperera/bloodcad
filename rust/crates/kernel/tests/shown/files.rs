//! What a file does to the numbers of a part

use bloodcad_kernel::{Id, Mesh, ShapeError, Solid, Triangle, V3, v3};

/// The same triangles with other places for their corners
pub(crate) fn with_points(s: &Solid, at: impl FnMut(&V3) -> V3) -> Result<Solid, ShapeError> {
    let corners = |t: Triangle| t.sides().map(|h| s.corners()[h].row() as u32);
    let points = s.points().iter().map(at).collect();
    Mesh::new(points, s.triangles().map(corners).collect())?.to_solid()
}

/// The solid out of a binary file
pub(crate) fn stored(s: &Solid) -> Solid {
    let short = |x: f64| f64::from(x as f32);
    with_points(s, |p| v3(short(p.x), short(p.y), short(p.z))).unwrap()
}

/// The solid out of a text file with this many decimals
pub(crate) fn written(s: &Solid, decimals: usize) -> Solid {
    let cut = |x: f64| format!("{x:.decimals$}").parse().unwrap();
    with_points(s, |p| v3(cut(p.x), cut(p.y), cut(p.z))).unwrap()
}

/// The solid as each kind of file holds it
pub(crate) fn each_file(s: &Solid) -> [Solid; 3] {
    [written(s, 3), written(s, 4), stored(s)]
}
