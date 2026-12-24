//! Curves around an axis

use std::f64::consts::PI;

use bloodcad_kernel::{
    CornerNumber, EdgeUse, FaceNumber, Id, ShapeError, Surface, SurfaceSpline, TrimmedSurface, V2,
    trig::atan2, v2, v3,
};

use super::bench::{Bench, Bend};
use super::judge::Truth;
use super::prism::{Hole, Seams};
use super::sides::{Level, Shape, Side};
use super::{Dice, Made};

/// A circle around the axis, or the place where the outline meets it
struct Rim {
    /// One for each seam, or the only one
    corners: Vec<CornerNumber>,
    /// Counterclockwise from corner to corner. None on the axis
    edges: Vec<EdgeUse>,
}

pub(super) fn lathe(mut bench: Bench, d: &mut Dice) -> Result<Made, ShapeError> {
    let count = 1 + d.row(3);
    let mut stops = vec![v2(d.between(2.5, 9.0), 0.0)];
    for i in 0..count {
        let last = stops[i];
        let r = (last.x + d.between(-4.0, 4.0)).clamp(2.5, 9.0);
        // as wide as the last one is a cylinder
        let r = if d.one_in(4) { last.x } else { r };
        stops.push(v2(r, last.y + d.between(2.0, 6.0)));
    }
    for end in [0, count] {
        if d.one_in(3) {
            stops[end].x = 0.0;
        }
    }
    if count == 1 && stops.iter().all(|p| p.x == 0.0) {
        stops[0].x = 4.0;
    }
    let sides: Vec<Side> = (0..count)
        .map(|i| Side::turned(stops[i], stops[i + 1], d))
        .collect();
    let seams = Seams::new(d);
    let ways = match seams {
        Seams::None | Seams::One => vec![v2(1.0, 0.0)],
        Seams::Two => vec![v2(1.0, 0.0), v2(-1.0, 0.0)],
    };
    let rims: Vec<Rim> = stops
        .iter()
        .map(|&p| bench.rim(p, &ways, d))
        .collect::<Result<_, _>>()?;
    let mut is_unclear = false;
    for (side, rims) in sides.iter().zip(rims.windows(2)) {
        let mut ups = Vec::new();
        if seams != Seams::None {
            for (i, &way) in ways.iter().enumerate() {
                let ends = [&rims[0], &rims[1]].map(|r| r.corners[i % r.corners.len()]);
                ups.push(bench.edge(ends, &side.bend(Level::Upright { way }), d)?);
            }
        }
        let (surface, is_open_side) = bench.turned(side, d)?;
        is_unclear |= is_open_side && seams == Seams::None;
        for i in 0..ways.len() {
            let low = rims[0].edges.get(i).copied();
            let high = rims[1].edges.get(i).map(|u| u.turned());
            let outlines = if seams == Seams::None {
                low.into_iter().chain(high).map(|u| vec![u]).collect()
            } else {
                let next = ups[(i + 1) % ups.len()];
                let around = low.into_iter().chain([next]).chain(high);
                vec![around.chain([ups[i].turned()]).collect()]
            };
            bench.face(surface.clone(), outlines);
            let last = FaceNumber::new(bench.body.faces.len() - 1);
            bench.body.faces[last].is_open_side = is_open_side;
        }
    }
    let ends = [stops[0], stops[count]];
    let mut hole = None;
    let mut discs = [Vec::new(), Vec::new()];
    if ends.iter().all(|p| p.x > 0.0) && d.one_in(2) {
        let own = Hole {
            center: v2(0.0, 0.0),
            radius: d.between(0.4, 1.4),
        };
        let seams = Seams::new(d);
        let levels = ends.map(|p| Level::at(p.y));
        let [low, high] = bench.walls(&own.sides(seams), levels, seams, d)?;
        discs[0].push(low);
        discs[1].push(high);
        hole = Some(own);
    }
    let [low, high] = &mut discs;
    low.insert(0, rims[0].edges.iter().rev().map(|u| u.turned()).collect());
    high.insert(0, rims[count].edges.clone());
    let mut faces = bench.pieces_from(0);
    for (i, disc) in discs.into_iter().enumerate() {
        if ends[i].x > 0.0 {
            let out = v3(0.0, 0.0, if i == 0 { -1.0 } else { 1.0 });
            bench.face(bench.flat(v3(0.0, 0.0, ends[i].y), out), disc);
            faces += 1;
        }
    }
    Ok(Made {
        bench,
        truth: Truth::lathe(&sides, hole, faces),
        is_unclear,
    })
}

impl Side {
    /// A side of an outline around the axis
    fn turned(from: V2, to: V2, d: &mut Dice) -> Self {
        let is_tip = from.x == 0.0 || to.x == 0.0;
        let kind = d.pick(4);
        let side = Self::new(from, to, 0.12, d);
        let shape = match (kind, is_tip) {
            (0, _) => {
                // a ball with its middle on the axis
                let up = to.y - from.y;
                let wide = to.x * to.x - from.x * from.x;
                Shape::Round {
                    center: v2(0.0, (from.y + to.y) * 0.5 + wide / (2.0 * up)),
                    hollow: false,
                }
            }
            (1, true) => {
                let rim = if from.x == 0.0 { to } else { from };
                let tip = if from.x == 0.0 { from } else { to };
                let middle = rim.y + (rim.y - tip.y) * d.between(0.0, 0.5);
                let high = (tip.y - middle).abs();
                let share = (rim.y - middle) / high;
                Shape::Oval {
                    middle,
                    wide: rim.x / (1.0 - share * share).sqrt(),
                    high,
                }
            }
            (2, true) => {
                let way = to - from;
                let out = v2(way.y, -way.x);
                Shape::Spline {
                    controls: vec![
                        from,
                        from + way * 0.3 + out * d.between(0.0, 0.2),
                        from + way * 0.7 + out * d.between(0.0, 0.2),
                        to,
                    ],
                    weights: vec![1.0; 4],
                    conic: super::sides::Conic::None,
                }
            }
            (_, true) => Shape::Line,
            (_, false) => match side.shape {
                // a tube that would reach the axis is no ring
                Shape::Round { center, .. } if center.x < 0.3 + (from - center).len() => {
                    Shape::Line
                }
                other => other,
            },
        };
        Self { from, to, shape }
    }
}

impl Bench {
    fn rim(&mut self, p: V2, ways: &[V2], d: &mut Dice) -> Result<Rim, ShapeError> {
        if p.x == 0.0 {
            return Ok(Rim {
                corners: vec![self.corner(v3(0.0, 0.0, p.y))],
                edges: Vec::new(),
            });
        }
        let corners: Vec<_> = ways
            .iter()
            .map(|&way| self.corner(Level::Upright { way }.point(p)))
            .collect();
        let circle = Bend::Ellipse {
            center: v3(0.0, 0.0, p.y),
            x: v3(p.x, 0.0, 0.0),
            y: v3(0.0, p.x, 0.0),
        };
        let mut edges = Vec::new();
        for i in 0..corners.len() {
            let ends = [corners[i], corners[(i + 1) % corners.len()]];
            edges.push(self.edge(ends, &circle, d)?);
        }
        Ok(Rim { corners, edges })
    }

    /// The surface that a side leaves behind on a turn around z, and whether nobody can tell its
    /// outside
    fn turned(&self, side: &Side, d: &mut Dice) -> Result<(TrimmedSurface, bool), ShapeError> {
        let is_up = d.one_in(2);
        let (from, to) = (side.from, side.to);
        let on_axis = |z: f64| v3(0.0, 0.0, z);
        let plain = |s: Surface| Ok((TrimmedSurface::Plain(s), false));
        match side.shape {
            Shape::Line if from.x == to.x => plain(Surface::Cylinder {
                axis: self.upright(on_axis(0.0), is_up),
                radius: from.x,
                hollow: false,
            }),
            Shape::Line => {
                let (wide, high) = (to.x - from.x, to.y - from.y);
                plain(Surface::Cone {
                    axis: self.upright(on_axis(from.y - from.x * high / wide), wide > 0.0),
                    degrees: atan2(wide.abs(), high) * (180.0 / PI),
                    hollow: false,
                })
            }
            Shape::Round { center, .. } if center.x == 0.0 => plain(Surface::Sphere {
                center: self.frame.point(on_axis(center.y)),
                radius: (from - center).len(),
                hollow: false,
            }),
            Shape::Round { center, hollow } => plain(Surface::Torus {
                axis: self.upright(on_axis(center.y), is_up),
                ring_radius: center.x,
                tube_radius: (from - center).len(),
                hollow,
            }),
            Shape::Spline { .. } | Shape::Oval { .. } => {
                let level = Level::Upright { way: v2(1.0, 0.0) };
                let profile = self.curve(&side.spline(level))?;
                let ends = [from, to].map(|p| self.frame.point(level.point(p)));
                let is_told = d.one_in(2);
                let made = SurfaceSpline::turned(
                    &profile,
                    self.upright(on_axis(0.0), is_up),
                    &ends,
                    is_told.then_some(ends),
                )?;
                Ok((
                    TrimmedSurface::Spline {
                        spline: made.spline,
                        outward: is_up,
                    },
                    made.is_open_side,
                ))
            }
        }
    }
}
