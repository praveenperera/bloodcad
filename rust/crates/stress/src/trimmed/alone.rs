//! Faces that need no edge, or only one

use bloodcad_kernel::{ShapeError, Surface, SurfaceSpline, TrimmedSurface, V2, V3, v2, v3};

use super::bench::{Bench, Bend};
use super::judge::Truth;
use super::sides::{Shape, Side};
use super::{Dice, Made};

/// The controls and weights of a circle through these places, which are a quarter of it apart
fn arc(ways: &[V2]) -> Vec<(V2, f64)> {
    let mut out = vec![(ways[0], 1.0)];
    for pair in ways.windows(2) {
        out.push((pair[0] + pair[1], 0.5f64.sqrt()));
        out.push((pair[1], 1.0));
    }
    out
}

const RIGHT: V2 = v2(1.0, 0.0);
const UP: V2 = v2(0.0, 1.0);
const LEFT: V2 = v2(-1.0, 0.0);
const DOWN: V2 = v2(0.0, -1.0);

fn circle() -> Vec<(V2, f64)> {
    arc(&[RIGHT, UP, LEFT, DOWN, RIGHT])
}

const CIRCLE_KNOTS: [f64; 12] = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0];
const HALF_KNOTS: [f64; 8] = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0];

/// Half an oval around the origin, from its lowest place to its highest one
fn round(center: V2, wide: f64, high: f64) -> Side {
    let shape = Shape::Oval {
        middle: center.y,
        wide,
        high,
    };
    let from = v2(0.0, center.y - high);
    Side {
        from,
        to: v2(0.0, center.y + high),
        shape,
    }
}

pub(super) fn alone(mut bench: Bench, d: &mut Dice) -> Result<Made, ShapeError> {
    let kind = d.pick(6);
    let (wide, high) = (d.between(1.0, 4.0), d.between(1.0, 5.0));
    let far = wide + d.between(0.5, 5.0);
    let is_up = d.one_in(2);
    let stretch = [d.between(0.6, 1.6), d.between(0.6, 1.6)];
    let axis = bench.upright(v3(0.0, 0.0, 0.0), is_up);
    let origin = v2(0.0, 0.0);
    let free = |spline: SurfaceSpline, outward: bool| TrimmedSurface::Spline { spline, outward };
    let mut is_unclear = false;
    let truth = match kind {
        0 => {
            let center = bench.frame.point(v3(0.0, 0.0, 0.0));
            let ball = Surface::Sphere {
                center,
                radius: wide,
                hollow: false,
            };
            bench.face(TrimmedSurface::Plain(ball), Vec::new());
            Truth::turned(&round(origin, wide, wide), [1.0; 2])
        }
        1 => {
            let ring = Surface::Torus {
                axis,
                ring_radius: far,
                tube_radius: wide,
                hollow: false,
            };
            bench.face(TrimmedSurface::Plain(ring), Vec::new());
            Truth::ring(v2(far, 0.0), wide, wide, [1.0; 2])
        }
        2 => {
            // an oval around its middle or beside the axis
            let is_ring = d.one_in(2);
            let center = v3(if is_ring { far } else { 0.0 }, 0.0, 0.0);
            let oval = bench.curve(&Bend::Ellipse {
                center,
                x: v3(wide, 0.0, 0.0),
                y: v3(0.0, 0.0, high),
            })?;
            let made = SurfaceSpline::turned(&oval, axis, &[], None)?;
            // counterclockwise beside the axis, with the axis on its left
            let outward = if is_ring { is_up } else { d.one_in(2) };
            // the other half of an oval runs the other way
            is_unclear = made.is_open_side;
            bench.face(free(made.spline, outward), Vec::new());
            for f in bench.body.faces.iter_mut() {
                f.is_open_side = made.is_open_side;
            }
            if is_ring {
                Truth::ring(v2(far, 0.0), wide, high, [1.0; 2])
            } else {
                Truth::turned(&round(origin, wide, high), [1.0; 2])
            }
        }
        3 => {
            let tube: Vec<(V2, f64)> = circle()
                .into_iter()
                .map(|(p, w)| (v2(far + wide * p.x, high * p.y), w))
                .collect();
            let spline = bench.stretched(&tube, &CIRCLE_KNOTS, stretch)?;
            bench.face(free(spline, true), Vec::new());
            Truth::ring(v2(far, 0.0), wide, high, stretch)
        }
        _ => {
            let half: Vec<(V2, f64)> = arc(&[DOWN, RIGHT, UP])
                .into_iter()
                .map(|(p, w)| (v2(wide * p.x, high * p.y), w))
                .collect();
            let egg = free(bench.stretched(&half, &HALF_KNOTS, stretch)?, true);
            let whole = round(origin, wide, high);
            if kind == 4 {
                bench.face(egg, Vec::new());
                Truth::turned(&whole, stretch)
            } else {
                let [a, b] = stretch.map(|by| by * wide);
                let corner = bench.corner(v3(a, 0.0, 0.0));
                let oval = Bend::Ellipse {
                    center: v3(0.0, 0.0, 0.0),
                    x: v3(a, 0.0, 0.0),
                    y: v3(0.0, b, 0.0),
                };
                let rim = bench.edge([corner, corner], &oval, d)?;
                let (above, below) = if is_up {
                    (rim, rim.turned())
                } else {
                    (rim.turned(), rim)
                };
                let out = v3(0.0, 0.0, if is_up { -1.0 } else { 1.0 });
                bench.face(bench.flat(v3(0.0, 0.0, 0.0), out), vec![vec![below]]);
                bench.face(egg, vec![vec![above]]);
                let middle = v2(wide, 0.0);
                let own = if is_up {
                    Side {
                        from: middle,
                        ..whole
                    }
                } else {
                    Side {
                        to: middle,
                        ..whole
                    }
                };
                Truth::turned(&own, stretch)
            }
        }
    };
    Ok(Made {
        bench,
        truth,
        is_unclear,
    })
}

impl Bench {
    /// A profile turned around z, whose circles are stretched to ovals
    fn stretched(
        &self,
        profile: &[(V2, f64)],
        knots: &[f64],
        [a, b]: [f64; 2],
    ) -> Result<SurfaceSpline, ShapeError> {
        let around = circle();
        let rows: Vec<Vec<V3>> = around
            .iter()
            .map(|&(c, _)| {
                let place = |p: V2| v3(c.x * p.x * a, c.y * p.x * b, p.y);
                profile
                    .iter()
                    .map(|&(p, _)| self.frame.point(place(p)))
                    .collect()
            })
            .collect();
        let weights: Vec<f64> = around
            .iter()
            .flat_map(|&(_, w)| profile.iter().map(move |&(_, x)| w * x))
            .collect();
        SurfaceSpline::weighted([2, 2], &rows, &CIRCLE_KNOTS, knots, &weights)
    }
}
