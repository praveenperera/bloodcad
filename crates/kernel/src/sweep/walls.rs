//! The exact surfaces that edges sweep

use std::sync::Arc;

use super::{Section, Soup};
use crate::affine::Affine;
use crate::curve::Curve;
use crate::faces::{FaceGeometry, FaceNumber, SmoothPatch, SurfaceAccuracy};
use crate::plane::{Axis, Direction};
use crate::surface::{Surface, slope_degrees, span_circle};
use crate::tolerance::{JOIN, LEVEL};
use crate::trimmed::SurfaceSpline;
use crate::vector::{ORIGIN, V2, V3, v3};

impl Affine {
    /// Where the point of the sketch plane goes
    fn flat(self, p: V2) -> V3 {
        self.point(p.at_height(0.0))
    }

    /// Where the direction in the sketch plane goes
    pub(crate) fn along(self, v: V2) -> V3 {
        self.vector(v.at_height(0.0))
    }
}

/// The surface that edge `e` of loop `l` sweeps from one section straight to the next
///
/// The material lies on the left of every edge. `forward` tells whether the sweep runs along the
/// normal of the sketch plane
pub(super) fn wall_between(
    from: &Section,
    to: &Section,
    l: usize,
    e: usize,
    forward: bool,
) -> Surface {
    let own = from.profile.loops()[l].curves()[e];
    match (own, to.profile.loops()[l].curves()[e]) {
        (Curve::Line { from: a, to: b }, Curve::Line { from: c, to: d }) => {
            let at = [
                from.place.flat(a),
                from.place.flat(b),
                to.place.flat(c),
                to.place.flat(d),
            ];
            let normal = (at[3] - at[0]).cross(at[2] - at[1]).unit();
            if !at.iter().all(|&p| (p - at[0]).dot(normal).abs() <= LEVEL) {
                return Surface::Free;
            }
            let outward = Direction::of_unit(if forward { normal } else { normal * -1.0 });
            Surface::Flat {
                through: at[0],
                outward,
            }
        }
        (
            Curve::Arc {
                from: a,
                center: p,
                u,
                v,
                sweep,
                ..
            },
            Curve::Arc {
                from: b,
                center: q,
                u: s,
                v: t,
                sweep: turn,
                ..
            },
        ) => {
            let low = from.place.flat(p);
            let high = to.place.flat(q);
            let (u, v, s, t) = (
                from.place.along(u),
                from.place.along(v),
                to.place.along(s),
                to.place.along(t),
            );
            if !span_circle(u, v) || !span_circle(s, t) || (sweep - turn).abs() > 1e-9 {
                return Surface::Free;
            }
            let along = (high - low).unit();
            let (r, w) = (u.len(), s.len());
            // both circles have to lie square to the line between their centers and start at one
            // angle
            let is_square = [u, v, s, t].iter().all(|d| d.dot(along).abs() <= LEVEL);
            if !is_square
                || ((from.place.flat(a) - low) * (w / r) - (to.place.flat(b) - high)).len() > LEVEL
            {
                return Surface::Free;
            }
            // an arc that turns left has the material on the side of its center
            let hollow = own.turns_right();
            if (r - w).abs() <= JOIN {
                return Surface::Cylinder {
                    axis: Axis {
                        through: low,
                        direction: Direction::of_unit(along),
                    },
                    radius: r,
                    hollow,
                };
            }
            let tip = low + (high - low) * (r / (r - w));
            let opens = Direction::of_unit(if w > r { along } else { along * -1.0 });
            Surface::Cone {
                axis: Axis {
                    through: tip,
                    direction: opens,
                },
                degrees: slope_degrees(w - r, (high - low).len()),
                hollow,
            }
        }
        _ => Surface::Free,
    }
}

/// The surface that an edge sweeps around the z axis, with the material on its left
pub(super) fn turned_surface(c: Curve) -> Surface {
    let any = Surface::Turned {
        axis: Axis::default(),
        curve: c,
        off: 0.0,
    };
    match c {
        Curve::Line { from, to } => {
            let d = to - from;
            let hollow = d.y < 0.0;
            if d.y.abs() <= JOIN {
                let outward = if d.x > 0.0 {
                    Direction::Z.reversed()
                } else {
                    Direction::Z
                };
                return Surface::Flat {
                    through: v3(0.0, 0.0, from.y),
                    outward,
                };
            }
            if d.x.abs() <= JOIN {
                return Surface::Cylinder {
                    axis: Axis::default(),
                    radius: from.x,
                    hollow,
                };
            }
            let tip = v3(0.0, 0.0, from.y - from.x * d.y / d.x);
            let opens = if d.x * d.y > 0.0 {
                Direction::Z
            } else {
                Direction::Z.reversed()
            };
            Surface::Cone {
                axis: Axis {
                    through: tip,
                    direction: opens,
                },
                degrees: slope_degrees(d.x, d.y),
                hollow,
            }
        }
        Curve::Arc { center, u, v, .. } => {
            if !span_circle(u.at_height(0.0), v.at_height(0.0)) {
                return any;
            }
            let at = ORIGIN + v3(0.0, 0.0, center.y);
            let hollow = c.turns_right();
            if center.x.abs() <= JOIN {
                return Surface::Sphere {
                    center: at,
                    radius: u.len(),
                    hollow,
                };
            }
            // the tube of a torus around the axis would pass through itself
            if center.x < 0.0 {
                return any;
            }
            let axis = Axis {
                through: at,
                ..Axis::default()
            };
            Surface::Torus {
                axis,
                ring_radius: center.x,
                tube_radius: u.len(),
                hollow,
            }
        }
        Curve::Bezier { .. } => any,
    }
}

impl Soup {
    /// Each pair of skew lines bounds a bilinear patch. One linear spline can cover
    /// consecutive spans of the same edge, with a knot at every section
    pub(super) fn ruled_patches(
        &mut self,
        sections: &[Section],
        walls: &[Vec<Vec<FaceNumber>>],
        forward: bool,
    ) {
        for (l, edges) in walls[0].iter().enumerate() {
            for e in 0..edges.len() {
                let curve = |s: &Section| s.profile.loops()[l].curves()[e];
                let face = |i: usize| walls[i][l][e].index();
                let mut start = 0;
                while start < walls.len() {
                    let mut end = start;
                    while end < walls.len()
                        && matches!(
                            self.runs[face(end)].geometry,
                            FaceGeometry::Plain(Surface::Free)
                        )
                        && curve(&sections[end]).is_line()
                        && curve(&sections[end + 1]).is_line()
                    {
                        end += 1;
                    }
                    if end > start {
                        let rows: Vec<_> = sections[start..=end]
                            .iter()
                            .map(|s| {
                                let line = curve(s);
                                vec![
                                    s.place.flat(line.from_point()),
                                    s.place.flat(line.to_point()),
                                ]
                            })
                            .collect();
                        let spans = end - start;
                        let mut knots = vec![0.0];
                        knots.extend((0..=spans).map(|i| i as f64));
                        knots.push(spans as f64);
                        if let Ok(spline) =
                            SurfaceSpline::new([1, 1], &rows, &knots, &[0.0, 0.0, 1.0, 1.0])
                        {
                            // u goes up the loft and v along the outline, opposite to the quad order
                            let patch = SmoothPatch::new(
                                Arc::new(spline),
                                !forward,
                                SurfaceAccuracy::Exact,
                            );
                            for i in start..end {
                                self.set_run_geometry(
                                    face(i),
                                    FaceGeometry::Spline(Box::new(patch.clone())),
                                );
                            }
                        }
                    }
                    start = end + 1;
                }
            }
        }
    }
}
