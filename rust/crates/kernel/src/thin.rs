//! Shells that are thin all over

use crate::bounds::Bounds;
use crate::gap::point_triangle_gap2;
use crate::ids::{Id, Table, Triangle};
use crate::solid::{Shell, Shells, Solid};
use crate::vector::V3;

impl Solid {
    /// Each shell on its own. A hollow comes out with a negative volume
    pub(crate) fn shell_parts(&self, shells: &Shells) -> Table<Shell, Self> {
        if shells.count == 1 {
            return std::iter::once(self.clone()).collect();
        }
        (0..shells.count)
            .map(|i| self.without(&shells.of.map(|&n| n.row() != i)))
            .collect()
    }

    /// Whether no ball of this radius that touches the middle of a facet fits into a shell
    pub(crate) fn is_thin(&self, radius: f64) -> bool {
        let volume = self.volume();
        // a shell holds more than this for its surface as soon as most of it is thick
        if volume.abs() > radius * self.area() {
            return false;
        }
        let inward = if volume < 0.0 { 1.0 } else { -1.0 };
        let tree = self.tree(0.0);
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        // whether a triangle leaves too little room for the ball
        let is_in_the_way = |k: Triangle, center: V3| {
            let [a, b, c] = self.triangle(k);
            let gap = point_triangle_gap2(center, [a, b, c]).sqrt();
            // through a film the center comes out on the other side
            let is_outside = (center - a).dot(self.normal(k)) * inward <= 0.0;
            gap < 0.999 * radius || is_outside && gap < 1.001 * radius
        };
        (0..self.triangle_count()).map(Triangle::new).all(|t| {
            let [a, b, c] = self.triangle(t);
            let middle = (a + b + c) * (1.0 / 3.0);
            let center = middle + self.normal(t).unit() * (inward * radius);
            found.clear();
            tree.collect(
                Bounds::point(center).grown(1.001 * radius),
                &mut stack,
                &mut found,
            );
            found
                .iter()
                .any(|&k| is_in_the_way(Triangle::new(k as usize), center))
        })
    }
}
