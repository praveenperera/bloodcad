//! Bodies and splines that several tests need

use std::collections::HashMap;

use bloodcad_kernel::{
    Axis, CornerNumber, Direction, EdgeCurve, EdgeNumber, EdgeUse, FaceNumber, Id, ORIGIN,
    ShapeError, Solid, Surface, SurfaceSpline, Tolerance, TrimmedBody, TrimmedEdge,
    TrimmedErrorKind, TrimmedFace, TrimmedSurface, V2, V3, v2, v3,
};

pub const Z_LINE: Axis = Axis {
    through: ORIGIN,
    direction: Direction::Z,
};

pub fn near(a: f64, b: f64, within: f64) {
    assert!((a - b).abs() <= within, "{a} is not within {within} of {b}");
}

/// A chord of 0.001 mm and a step of 0.05 radians
pub fn fine() -> Tolerance {
    Tolerance::new(0.001, 0.05f64.to_degrees()).unwrap()
}

/// A chord of 0.005 mm and a step of 0.12 radians
pub fn rough() -> Tolerance {
    Tolerance::new(0.005, 0.12f64.to_degrees()).unwrap()
}

pub fn corner(row: usize) -> CornerNumber {
    CornerNumber::new(row)
}

pub fn face(row: usize) -> FaceNumber {
    FaceNumber::new(row)
}

pub fn along(edge: usize) -> EdgeUse {
    EdgeUse {
        edge: EdgeNumber::new(edge),
        forward: true,
    }
}

pub fn back(edge: usize) -> EdgeUse {
    along(edge).turned()
}

pub fn edge(from: usize, to: usize, curve: EdgeCurve) -> TrimmedEdge {
    TrimmedEdge {
        from: corner(from),
        to: corner(to),
        curve,
        reversed: false,
    }
}

pub fn trimmed(surface: TrimmedSurface, outlines: Vec<Vec<EdgeUse>>) -> TrimmedFace {
    TrimmedFace {
        surface,
        outlines,
        is_open_side: false,
    }
}

pub fn plain(surface: Surface, outlines: Vec<Vec<EdgeUse>>) -> TrimmedFace {
    trimmed(TrimmedSurface::Plain(surface), outlines)
}

pub fn free(spline: SurfaceSpline, outward: bool) -> TrimmedSurface {
    TrimmedSurface::Spline { spline, outward }
}

/// A body of one face without an edge
pub fn alone(surface: TrimmedSurface) -> TrimmedBody {
    TrimmedBody {
        faces: vec![trimmed(surface, Vec::new())].into(),
        ..TrimmedBody::default()
    }
}

pub fn flat(through: V3, outward: V3) -> Surface {
    Surface::Flat {
        through,
        outward: Direction::new(outward).unwrap(),
    }
}

pub fn kind_of(b: &TrimmedBody) -> TrimmedErrorKind {
    b.to_solid(Tolerance::STANDARD).unwrap_err().kind
}

pub fn solid(b: &TrimmedBody, t: Tolerance) -> Solid {
    b.to_solid(t).unwrap()
}

/// A body with straight edges only, whose outlines are rows of corners
///
/// Outlines after the last surface are holes of the first two faces, in turn
pub fn boxed(corners: &[V3], sides: &[Vec<usize>], surfaces: &[Surface]) -> TrimmedBody {
    let mut b = TrimmedBody {
        corners: corners.to_vec().into(),
        ..TrimmedBody::default()
    };
    let mut known: HashMap<[usize; 2], EdgeNumber> = HashMap::new();
    for (f, side) in sides.iter().enumerate() {
        let outline = (0..side.len())
            .map(|i| {
                let (from, to) = (side[i], side[(i + 1) % side.len()]);
                let key = [from.min(to), from.max(to)];
                let edge = *known
                    .entry(key)
                    .or_insert_with(|| b.edges.push(edge(key[0], key[1], EdgeCurve::Line)));
                EdgeUse {
                    edge,
                    forward: from == key[0],
                }
            })
            .collect();
        if let Some(&s) = surfaces.get(f) {
            b.faces.push(plain(s, vec![outline]));
        } else {
            b.faces[face((f - surfaces.len()) % 2)]
                .outlines
                .push(outline);
        }
    }
    b
}

/// The sides of a block between four corners below and four above
pub fn six_sides() -> Vec<Vec<usize>> {
    [
        [3, 2, 1, 0],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ]
    .map(|s| s.to_vec())
    .to_vec()
}

/// A block of 4 by 3 by 2 mm with one corner in the origin
pub fn block() -> TrimmedBody {
    let low = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];
    let corners: Vec<V3> = [0.0, 2.0]
        .into_iter()
        .flat_map(|z| low.map(|(x, y)| v3(x, y, z)))
        .collect();
    boxed(
        &corners,
        &six_sides(),
        &[
            flat(ORIGIN, v3(0.0, 0.0, -1.0)),
            flat(v3(0.0, 0.0, 2.0), v3(0.0, 0.0, 1.0)),
            flat(ORIGIN, v3(0.0, -1.0, 0.0)),
            flat(v3(4.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)),
            flat(v3(0.0, 3.0, 0.0), v3(0.0, 1.0, 0.0)),
            flat(ORIGIN, v3(-1.0, 0.0, 0.0)),
        ],
    )
}

pub fn ellipse(center: V3, x: V3, y: V3) -> EdgeCurve {
    EdgeCurve::Ellipse { center, x, y }
}

pub fn circle_at(z: f64, radius: f64) -> EdgeCurve {
    ellipse(v3(0.0, 0.0, z), v3(radius, 0.0, 0.0), v3(0.0, radius, 0.0))
}

/// Controls in a plane with their weights and knots
pub struct Arc {
    pub controls: Vec<V2>,
    pub weights: Vec<f64>,
    pub knots: Vec<f64>,
}

/// A whole circle of radius 1
pub fn round() -> Arc {
    let w = 0.5f64.sqrt();
    Arc {
        controls: vec![
            v2(1.0, 0.0),
            v2(1.0, 1.0),
            v2(0.0, 1.0),
            v2(-1.0, 1.0),
            v2(-1.0, 0.0),
            v2(-1.0, -1.0),
            v2(0.0, -1.0),
            v2(1.0, -1.0),
            v2(1.0, 0.0),
        ],
        weights: vec![1.0, w, 1.0, w, 1.0, w, 1.0, w, 1.0],
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0],
    }
}

/// Half a circle of radius 1, from below to above
pub fn half_round() -> Arc {
    let w = 0.5f64.sqrt();
    Arc {
        controls: vec![
            v2(0.0, -1.0),
            v2(1.0, -1.0),
            v2(1.0, 0.0),
            v2(1.0, 1.0),
            v2(0.0, 1.0),
        ],
        weights: vec![1.0, w, 1.0, w, 1.0],
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0],
    }
}

/// A curve turned around z and stretched to `a` and `b` across it. Points of the curve are away from
/// the axis and up
pub fn turned(degree: usize, side: &Arc, [a, b]: [f64; 2]) -> Result<SurfaceSpline, ShapeError> {
    let around = round();
    let rows: Vec<Vec<V3>> = around
        .controls
        .iter()
        .map(|c| {
            side.controls
                .iter()
                .map(|p| v3(c.x * p.x * a, c.y * p.x * b, p.y))
                .collect()
        })
        .collect();
    let weights: Vec<f64> = around
        .weights
        .iter()
        .flat_map(|w| side.weights.iter().map(move |x| w * x))
        .collect();
    SurfaceSpline::weighted([2, degree], &rows, &around.knots, &side.knots, &weights)
}

/// The surface of an egg with these half axes
pub fn egg(a: f64, b: f64, c: f64) -> SurfaceSpline {
    let mut side = half_round();
    for p in &mut side.controls {
        p.y *= c;
    }
    turned(2, &side, [a, b]).unwrap()
}
