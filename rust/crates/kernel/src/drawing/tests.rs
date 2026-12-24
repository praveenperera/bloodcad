//! What only the inside of the engine can see of drawings

use super::mix::{Contact, Mix, Winding, mix_strands};
use super::{Drawing, FillRule};
use crate::curve::Curve;
use crate::path::Loop;
use crate::region::flat_height;
use crate::tolerance::Tolerance;
use crate::vector::{V2, v2};

/// A symmetric bowl on the origin, whose right side is this curve and then goes up to `top`
fn bowl(a: V2, b: V2, end: V2, top: f64) -> Loop {
    let mirrored = |p: V2| v2(-p.x, p.y);
    let bent = |from, a, b, to| Curve::Bezier { from, a, b, to };
    let line = |from, to| Curve::Line { from, to };
    let start = v2(0.0, 0.0);
    let corner = v2(end.x, top);
    Loop::from_curves(&[
        bent(start, a, b, end),
        line(end, corner),
        line(corner, mirrored(corner)),
        line(mirrored(corner), mirrored(end)),
        bent(mirrored(end), mirrored(b), mirrored(a), start),
    ])
    .unwrap()
}

#[test]
fn curves_that_leave_a_point_in_the_same_direction_keep_their_order() {
    // two bowls on the origin. The place at the same share of both curves lies at quite different
    // distances
    let deep = bowl(
        v2(5.0 / 3.0, 0.0),
        v2(10.0 / 3.0, 2.5 / 3.0),
        v2(5.0, 2.5),
        8.0,
    );
    let flat = bowl(v2(0.05, 0.0), v2(3.0, 0.0015), v2(5.0, 3.5), 9.0);
    let strands: Vec<_> = deep
        .strands(Winding::FIRST)
        .chain(flat.strands(Winding::SECOND))
        .collect();
    let parts = mix_strands(&strands, Mix::Cut, Contact::Part).unwrap();
    let areas: Vec<f64> = parts.iter().map(Loop::area).collect();
    assert_eq!(areas.len(), 2);
    assert!(areas.iter().all(|a| (a - 1.40932).abs() < 1e-5));
}

#[test]
fn corners_of_different_loops_on_one_line_leave_no_flat_triangle() {
    // the upper sides of the notch and of the hole lie on one line, but for a rounding
    let polygon = |points: &[(f64, f64)]| {
        let points: Vec<V2> = points.iter().map(|&(x, y)| v2(x, y)).collect();
        Drawing::from_loops(&[Loop::polygon(&points).unwrap()], FillRule::EvenOdd).unwrap()
    };
    let plate = polygon(&[
        (1.0, -1.75),
        (5.0, -1.75),
        (5.0, 4.25),
        (3.0, 4.25),
        (3.0, 1.75),
        (1.0, 1.75),
    ]);
    let notch = polygon(&[(4.0, -0.5), (6.0, -0.5), (6.0, 2.5), (4.0, 2.5)]);
    let low = -0.50000003;
    let hole = polygon(&[(2.25, low), (3.75, low), (3.75, 1.5), (2.25, 1.5)]);
    let made = plate.cut_all(&[&notch, &hole]).unwrap();
    let region = &made.regions(Tolerance::STANDARD).unwrap()[0];
    let points: Vec<V2> = region.loops().iter().flatten().copied().collect();
    let triangles = region.triangles().unwrap();
    assert!(region.is_covered(&triangles));
    assert_eq!(
        triangles.len(),
        region.point_count() + 2 * region.loops().len() - 4
    );
    for corners in triangles {
        assert!(flat_height(&points, corners) > 0.1);
    }
}
