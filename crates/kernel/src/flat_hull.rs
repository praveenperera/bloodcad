//! The smallest convex outline around points on one plane

use crate::bounds::Bounds;
use crate::curve::by_place;
use crate::tolerance::JOIN;
use crate::vector::{V2, V3, v2, v3};

/// The corners of the smallest convex outline around points that lie on one plane, in order
///
/// `normal` is that of the plane, or zero for a sliver, which has none
pub(crate) fn hull_of(points: &[V3], normal: V3) -> Vec<V3> {
    // the view from the side that shows the most of it. A sliver is seen along its shortest side
    let away = if normal.dot(normal) > 0.0 {
        v3(normal.x.abs(), normal.y.abs(), normal.z.abs())
    } else {
        Bounds::of(points).size() * -1.0
    };
    let seen = |p: V3| {
        if away.x >= away.y && away.x >= away.z {
            v2(p.y, p.z)
        } else if away.y >= away.z {
            v2(p.x, p.z)
        } else {
            v2(p.x, p.y)
        }
    };
    let mut keyed: Vec<(V2, V3)> = points.iter().map(|&p| (seen(p), p)).collect();
    keyed.sort_by(|a, b| by_place(&a.0.x, &b.0.x));
    // points of an edge that is upright in the view differ by rounding only. They get one place
    // across, or their order would be up and down, and a corner at the end of the edge could be
    // lost
    let mut before = f64::NEG_INFINITY;
    for k in 0..keyed.len() {
        let own = keyed[k].0.x;
        if own - before <= JOIN {
            keyed[k].0.x = keyed[k - 1].0.x;
        }
        before = own;
    }
    keyed.sort_by(|a, b| by_place(&a.0.x, &b.0.x).then(by_place(&a.0.y, &b.0.y)));
    let mut out: Vec<(V2, V3)> = Vec::new();
    let mut add_half = |half: &mut dyn Iterator<Item = &(V2, V3)>| {
        let first = out.len();
        for &next in half {
            while let [.., a, b] = &out[first..]
                && !bends_left(a.0, b.0, next.0)
            {
                out.pop();
            }
            out.push(next);
        }
        // it starts the other half
        out.pop();
    };
    add_half(&mut keyed.iter());
    add_half(&mut keyed.iter().rev());
    out.into_iter().map(|(_, p)| p).collect()
}

fn bends_left(a: V2, b: V2, c: V2) -> bool {
    let way = c - a;
    // a corner that stands out by less than the kernel can tell is none
    way.x * (b.y - a.y) - way.y * (b.x - a.x) < -JOIN * (way.x * way.x + way.y * way.y).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_corners_stay() {
        let mut points = vec![
            v3(0.0, 0.0, 5.0),
            v3(4.0, 0.0, 5.0),
            v3(4.0, 3.0, 5.0),
            v3(0.0, 3.0, 5.0),
        ];
        let corners = points.clone();
        points.extend([v3(2.0, 0.0, 5.0), v3(1.0, 1.0, 5.0), v3(4.0, 1.0, 5.0)]);
        let hull = hull_of(&points, v3(0.0, 0.0, 1.0));
        assert_eq!(hull.len(), 4);
        assert!(corners.iter().all(|c| hull.contains(c)), "{hull:?}");
        // the same standing on an edge, seen from the side
        let upright: Vec<V3> = points.iter().map(|p| v3(p.z, p.x, p.y)).collect();
        assert_eq!(hull_of(&upright, v3(1.0, 0.0, 0.0)).len(), 4);
    }

    #[test]
    fn the_corners_of_edges_stay_whose_points_are_off_by_rounding() {
        let mut points = Vec::new();
        for k in 0..=8 {
            // up and down by some 1e-15 along the two edges that are upright in the view
            let (y, off) = (
                -20.0 + 5.0 * f64::from(k),
                4e-15 * f64::from((k * 3 + 1) % 5),
            );
            points.extend([v3(-20.0 - off, y, 0.0), v3(20.0 + off, -y, 0.0)]);
        }
        let hull = hull_of(&points, v3(0.0, 0.0, 1.0));
        for (x, y) in [(-20.0, -20.0), (20.0, -20.0), (20.0, 20.0), (-20.0, 20.0)] {
            let found = hull.iter().filter(|&&p| (p - v3(x, y, 0.0)).len() < 1e-9);
            assert_eq!(found.count(), 1);
        }
    }
}
