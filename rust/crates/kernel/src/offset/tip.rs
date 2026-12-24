//! Where a layer opens around the tip of a cone

use std::collections::HashMap;

use crate::edge::swing;
use crate::ids::{PointId, Side};
use crate::offset::layer::{Layer, LayerSide};
use crate::offset::plan::{LayerPlan, PlaceId, TipPlaces};
use crate::surface::Surface;
use crate::surface::beside::squared;
use crate::sweep::Soup;
use crate::topology::angle_between;
use crate::vector::V3;

/// The triangles of a slab around the tip of a cone
pub(super) struct TipFan {
    pub(super) sides: Vec<Side>,
    /// Away from the cone, along its axis
    pub(super) pole: V3,
    /// Whether the triangles go all around the tip
    pub(super) is_whole: bool,
    /// The tip on the near side
    pub(super) near: PointId,
}

impl Layer<'_> {
    /// The direction from the tip of a cone at a triangle corner, away from the cone, if the layer
    /// opens around it
    ///
    /// Every point of the layer is within its depth of the tip there, so it ends in a part of a
    /// ball. On the other side of the surface the layer closes, and the tip moves along the axis
    pub(super) fn opens_at(self, h: Side) -> Option<V3> {
        if !self.kept[h.triangle()] {
            return None;
        }
        let s = self.solid;
        let Surface::Cone { axis, hollow, .. } = s.surface_at(h) else {
            return None;
        };
        if hollow == (self.spec.side == LayerSide::Outside) {
            return None;
        }
        let way = axis.direction.vector();
        if squared(s.corner(h) - axis.through, way).len() > 1e-9 {
            return None;
        }
        let along = (s.corner(h.after()) - s.corner(h)).dot(way);
        Some(way * if along > 0.0 { -1.0 } else { 1.0 })
    }

    /// Gives each side that ends at the tip of a cone its own move there, which is the one along
    /// all of the side
    pub(super) fn part_tips(self, p: &mut LayerPlan) {
        let s = self.solid;
        for h in s.corners().ids() {
            if self.opens_at(h).is_none() {
                continue;
            }
            let near = p.near[p.place(h)];
            let place = |p: &mut LayerPlan, foot: Side, known: Option<PlaceId>| {
                known.unwrap_or_else(|| {
                    p.near.push(near);
                    p.far.push(match s.on_round(foot) {
                        Some(way) => way * self.spec.height(),
                        None => s.unit_normal(h) * p.heights[h.triangle()],
                    })
                })
            };
            // both triangles at a side share its place
            let joined = |side: Side| self.is_joined(side).then(|| s.pair()[side]);
            let known = joined(h).and_then(|k| p.tips.get(&k.after()).map(|t| t.back));
            let out = place(p, h.after(), known);
            let back = h.before();
            let known = joined(back).and_then(|k| p.tips.get(&k).map(|t| t.out));
            let back = place(p, back, known);
            p.tips.insert(h, TipPlaces { out, back });
        }
    }

    /// Ends the slab over a cone around its tip. A whole fan of triangles gets a part of a ball,
    /// and one that is cut off stays open like a funnel, for the ball that joins the wedges at its
    /// sides
    ///
    /// Writes down the points on the far side in `parted`, by their place
    pub(super) fn end_at_tip(
        self,
        p: &LayerPlan,
        tip: &TipFan,
        soup: &mut Soup,
        parted: &mut HashMap<PlaceId, PointId>,
    ) {
        let depth = self.spec.depth;
        let at = self.solid.corner(tip.sides[0]);
        let top = tip.pole * depth;
        let first = p.far[p.at_start(tip.sides[0])];
        let rings = self.spec.tolerance.facets(depth, angle_between(first, top));
        let (last, count) = if tip.is_whole {
            (soup.points.push(at + top), rings)
        } else {
            (tip.near, 1)
        };
        // the points from the end of each side up to the pole
        let mut columns: HashMap<PlaceId, Vec<PointId>> = HashMap::new();
        for &h in &tip.sides {
            let places = [p.at_start(h), p.at_end(h.before())];
            for place in places {
                if parted.contains_key(&place) {
                    continue;
                }
                let mut column: Vec<PointId> = (0..count)
                    .map(|i| {
                        let to = swing(p.far[place], top, i, rings, depth);
                        soup.points.push(at + to)
                    })
                    .collect();
                parted.insert(place, column[0]);
                column.push(last);
                columns.insert(place, column);
            }
            let [Some(a), Some(b)] = places.map(|place| columns.get(&place)) else {
                continue;
            };
            for (a, b) in a.windows(2).zip(b.windows(2)) {
                self.facing(soup, [a[0], b[0], b[1]]);
                self.facing(soup, [a[0], b[1], a[1]]);
            }
        }
    }
}
