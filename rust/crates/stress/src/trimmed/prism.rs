//! Walls over flat outlines

use bloodcad_kernel::{
    EdgeUse, ShapeError, Surface, SurfaceSpline, TrimmedSurface, V2, trig::sin_cos_degrees, v2, v3,
};

use super::bench::{Bench, Bend, one_piece};
use super::judge::Truth;
use super::sides::{Level, Shape, Side};
use super::{Dice, Made};

/// How a round wall is stored
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seams {
    /// Its rims are all it has
    None,
    /// Cut open along one line
    One,
    /// In two halves
    Two,
}

impl Seams {
    pub(super) fn new(d: &mut Dice) -> Self {
        match d.pick(3) {
            0 => Self::None,
            1 => Self::One,
            _ => Self::Two,
        }
    }
}

/// A round hole
pub(super) struct Hole {
    pub(super) center: V2,
    pub(super) radius: f64,
}

impl Hole {
    /// The sides around it, with the material on their left
    pub(super) fn sides(&self, seams: Seams) -> Vec<Side> {
        let ends = [1.0, -1.0].map(|x| self.center + v2(x * self.radius, 0.0));
        let shape = Shape::Round {
            center: self.center,
            hollow: true,
        };
        let side = |from: usize, to: usize| Side {
            from: ends[from],
            to: ends[to],
            shape: shape.clone(),
        };
        if seams == Seams::Two {
            vec![side(0, 1), side(1, 0)]
        } else {
            vec![side(0, 0)]
        }
    }
}

pub(super) fn prism(mut bench: Bench, d: &mut Dice) -> Result<Made, ShapeError> {
    let count = 4 + d.pick(4);
    let corners: Vec<V2> = (0..count)
        .map(|i| {
            let (s, k) = sin_cos_degrees(360.0 * (i as f64 + d.between(-0.1, 0.1)) / count as f64);
            let r = d.between(6.0, 12.0);
            v2(r * k, r * s)
        })
        .collect();
    let sides: Vec<Side> = (0..corners.len())
        .map(|i| Side::new(corners[i], corners[(i + 1) % corners.len()], 0.12, d))
        .collect();
    let low = Level::at(0.0);
    let slope = if d.one_in(2) {
        v2(0.0, 0.0)
    } else {
        v2(d.between(-0.2, 0.2), d.between(-0.2, 0.2))
    };
    let z = d.between(5.0, 10.0);
    let top = Level::Slanted { z, slope };
    let hole = d.one_in(2).then(|| Hole {
        center: v2(d.between(-0.6, 0.6), d.between(-0.6, 0.6)),
        radius: d.between(0.5, 1.2),
    });
    let seams = Seams::new(d);
    let [mut floor, mut lid] = [Vec::new(), Vec::new()];
    let [a, b] = bench.walls(&sides, [low, top], Seams::One, d)?;
    floor.push(a);
    lid.push(b);
    let first = bench.body.faces.len();
    if let Some(hole) = &hole {
        let [a, b] = bench.walls(&hole.sides(seams), [low, top], seams, d)?;
        floor.push(a);
        lid.push(b);
    }
    let pieces = bench.pieces_from(first);
    bench.face(bench.flat(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, -1.0)), floor);
    bench.face(
        bench.flat(v3(0.0, 0.0, z), v3(-slope.x, -slope.y, 1.0)),
        lid,
    );
    let faces = sides.len() + 2 + pieces;
    Ok(Made {
        bench,
        truth: Truth::prism(&sides, hole, z, slope, faces),
        is_unclear: false,
    })
}

impl Bench {
    /// Walls over closed outlines between two levels. Returns the outlines of the floor and the lid
    pub(super) fn walls(
        &mut self,
        sides: &[Side],
        levels: [Level; 2],
        seams: Seams,
        d: &mut Dice,
    ) -> Result<[Vec<EdgeUse>; 2], ShapeError> {
        let n = sides.len();
        let corners = levels
            .map(|l| -> Vec<_> { sides.iter().map(|s| self.corner(l.point(s.from))).collect() });
        let mut rims = [Vec::new(), Vec::new()];
        for ((level, corners), rim) in levels.iter().zip(&corners).zip(&mut rims) {
            for (i, s) in sides.iter().enumerate() {
                let ends = [corners[i], corners[(i + 1) % n]];
                rim.push(self.edge(ends, &s.bend(*level), d)?);
            }
        }
        let mut ups = Vec::new();
        if seams != Seams::None {
            for i in 0..n {
                ups.push(self.edge([corners[0][i], corners[1][i]], &Bend::Line, d)?);
            }
        }
        for (i, s) in sides.iter().enumerate() {
            let surface = self.wall(s, levels, d)?;
            let (low, high) = (rims[0][i], rims[1][i].turned());
            let outlines = if seams == Seams::None {
                vec![vec![low], vec![high]]
            } else {
                vec![vec![low, ups[(i + 1) % n], high, ups[i].turned()]]
            };
            self.face(surface, outlines);
        }
        let [low, high] = rims;
        Ok([low.into_iter().rev().map(EdgeUse::turned).collect(), high])
    }

    fn wall(
        &self,
        s: &Side,
        levels: [Level; 2],
        d: &mut Dice,
    ) -> Result<TrimmedSurface, ShapeError> {
        let way = s.to - s.from;
        let is_up = d.one_in(2);
        match &s.shape {
            Shape::Line => {
                return Ok(self.flat(levels[0].point(s.from), v3(way.y, -way.x, 0.0)));
            }
            &Shape::Round { center, hollow } => {
                if !d.one_in(3) {
                    return Ok(TrimmedSurface::Plain(Surface::Cylinder {
                        axis: self.upright(levels[0].point(center), is_up),
                        radius: (s.from - center).len(),
                        hollow,
                    }));
                }
            }
            Shape::Spline {
                controls, weights, ..
            } => {
                if d.one_in(2) {
                    let rows: Vec<Vec<_>> = controls
                        .iter()
                        .map(|&p| levels.map(|l| self.frame.point(l.point(p))).to_vec())
                        .collect();
                    let both: Vec<f64> = weights.iter().flat_map(|&w| [w, w]).collect();
                    let degree = controls.len() - 1;
                    let spline = SurfaceSpline::weighted(
                        [degree, 1],
                        &rows,
                        &one_piece(degree),
                        &one_piece(1),
                        &both,
                    )?;
                    return Ok(TrimmedSurface::Spline {
                        spline,
                        outward: true,
                    });
                }
            }
            Shape::Oval { .. } => unreachable!("only a lathe makes ovals"),
        }
        // the ends of the edges are not enough, as a slanted rim goes over them between
        let far = s.hull(levels[1]);
        let reach: Vec<_> = levels
            .iter()
            .flat_map(|l| far.iter().map(|&p| self.frame.point(l.point(p))))
            .collect();
        let profile = self.curve(&s.spline(levels[0]))?;
        let up = self.way(v3(0.0, 0.0, if is_up { 1.0 } else { -1.0 }));
        Ok(TrimmedSurface::Spline {
            spline: SurfaceSpline::pulled(&profile, up, &reach)?,
            outward: is_up,
        })
    }
}
