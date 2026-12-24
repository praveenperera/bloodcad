//! Facets for an opening in the wall of a cylinder or a cone

use std::cmp::Ordering;

use super::{RemoveError, flat_loop};
use crate::ids::{Id, PointId};
use crate::plane::Axis;
use crate::region::{Region, encloses};
use crate::solid::Solid;
use crate::trig::atan2;
use crate::vector::{ORIGIN, V2, V3, v2};

impl Solid {
    /// How far one point lies around an axis behind another, in radians
    fn turn_between(&self, a: PointId, b: PointId, axis: Axis) -> f64 {
        let [a, b] = [a, b].map(|v| axis.view(self.points()[v]).way);
        atan2(a.cross(b).dot(axis.direction.vector()), a.dot(b))
    }

    /// How far a closed line of points runs around an axis, in radians
    pub(super) fn turn_of(&self, line: &[PointId], axis: Axis) -> f64 {
        let next = line.iter().cycle().skip(1);
        line.iter()
            .zip(next)
            .fold(0.0, |sum, (&a, &b)| sum + self.turn_between(a, b, axis))
    }

    /// One line around the band between two rims: along the first, over to the second where a facet
    /// ends on both, and back
    pub(super) fn ring_joined(
        &self,
        a: &[PointId],
        b: &[PointId],
        axis: Axis,
    ) -> Result<Vec<PointId>, RemoveError> {
        let way = |v: PointId| axis.view(self.points()[v]).way;
        let runs_back = self.turn_of(a, axis) * self.turn_of(b, axis) < 0.0;
        let bridge = || {
            (0..a.len()).find_map(|i| {
                let near = |&v: &PointId| (way(a[i]) - way(v)).len() <= 1e-5;
                b.iter().position(near).map(|k| (i, k))
            })
        };
        let no_edge = RemoveError::NoEdge(self.points()[a[0]]);
        let (i, k) = Some(())
            .filter(|()| runs_back)
            .and_then(|()| bridge())
            .ok_or(no_edge)?;
        let around = |line: &[PointId], from: usize| -> Vec<PointId> {
            (0..=line.len())
                .map(|j| line[(from + j) % line.len()])
                .collect()
        };
        Ok([around(a, i), around(b, k)].concat())
    }

    /// The facets that a cylinder or a cone has within a rim on its wall, which look the way of
    /// `normal`
    ///
    /// The lines between facets run along the wall, and each crosses the rim at two of its points.
    /// Between two lines all is flat
    pub(super) fn wall_cap(
        &self,
        line: &[PointId],
        normal: Option<V3>,
        axis: Axis,
    ) -> Result<Vec<[PointId; 3]>, RemoveError> {
        let n = line.len();
        let no_edge = RemoveError::NoEdge(self.points()[line[0]]);
        let seen = |v: PointId| axis.view(self.points()[v]);
        let wide = line.iter().fold(0.0, |sum, &v| sum + seen(v).out) / n as f64;
        // the wall unrolled: the way around it in mm, and along it
        let mut turn = 0.0;
        let mut places = Vec::with_capacity(n);
        for (i, &v) in line.iter().enumerate() {
            places.push(v2(turn * wide, seen(v).along));
            turn += self.turn_between(v, line[(i + 1) % n], axis);
        }
        if turn.abs() > 1.0 {
            return Err(no_edge);
        }
        let near = 1e-5 + 3.0 * self.rounding().min(2e-3);
        let mut out = Vec::new();
        let mut work: Vec<Vec<usize>> = vec![(0..n).collect()];
        while let Some(piece) = work.pop() {
            let shape: Vec<V2> = piece.iter().map(|&i| places[i]).collect();
            if let Some((a, b)) = chord_of(&shape, near) {
                work.push(piece[a..=b].to_vec());
                work.push([&piece[b..], &piece[..=a]].concat());
                continue;
            }
            let row: Vec<PointId> = piece.iter().map(|&i| line[i]).collect();
            let next = row.iter().cycle().skip(1);
            let up = row.iter().zip(next).fold(ORIGIN, |sum, (&a, &b)| {
                sum + self.points()[a].cross(self.points()[b])
            });
            // the cap looks the same way as the wall around it
            if normal.is_some_and(|normal| up.dot(normal) <= 0.0) {
                return Err(no_edge);
            }
            let filled = Region::new(vec![flat_loop(self.points(), &row, up)])?.triangles()?;
            out.extend(filled.into_iter().map(|t| t.map(|c| row[c.row()])));
        }
        Ok(out)
    }
}

/// Two corners of an outline right above each other with nothing but the inside between them, the
/// lower number first
fn chord_of(shape: &[V2], near: f64) -> Option<(usize, usize)> {
    let n = shape.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let by_place = shape[a].x.partial_cmp(&shape[b].x);
        by_place.unwrap_or(Ordering::Equal)
    });
    for (i, &first) in order.iter().enumerate() {
        for &second in &order[i + 1..] {
            if shape[second].x - shape[first].x > near {
                break;
            }
            let (a, b) = (first.min(second), first.max(second));
            if b - a < 2 || b - a == n - 1 {
                continue;
            }
            let (low, high) = (shape[a].y.min(shape[b].y), shape[a].y.max(shape[b].y));
            let is_between = |(m, p): (usize, &V2)| {
                m != a && m != b && (p.x - shape[a].x).abs() <= near && p.y >= low && p.y <= high
            };
            let middle = (shape[a] + shape[b]) * 0.5;
            if !shape.iter().enumerate().any(is_between) && encloses(shape, middle) {
                return Some((a, b));
            }
        }
    }
    None
}
