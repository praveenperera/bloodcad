//! The usual rounds: along the outline of a rounded rectangle, inside and outside, above and below

use bloodcad_kernel::{Affine, ShapeError, Solid, v3};

use super::lids::rounded_block;
use super::{EdgeCase, EdgeWork, block_at};
use crate::dice::Dice;

/// Where the round runs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlainEdge {
    /// Around the bottom of a plate
    Bottom,
    /// The rim of a pocket
    Rim,
    /// The floor of a pocket
    Floor,
    /// The foot of a boss
    Foot,
}

/// One plate, pocket or boss with a round along its outline
#[derive(Clone, Debug)]
pub struct Plain {
    /// The solid and its round
    pub case: EdgeCase,
    edge: PlainEdge,
    x: f64,
    y: f64,
    soft: f64,
    radius: f64,
    degrees: f64,
}

impl Plain {
    /// Thirty of them
    pub fn row(seed: u64, edge: PlainEdge) -> Result<Vec<Self>, ShapeError> {
        let mut d = Dice::new(seed);
        (0..30).map(|_| Self::random(&mut d, edge)).collect()
    }

    fn random(d: &mut Dice, edge: PlainEdge) -> Result<Self, ShapeError> {
        let soft = d.between(1.0, 12.0);
        let (x, y) = (soft + d.between(3.0, 30.0), soft + d.between(3.0, 30.0));
        // inside of the corners the ball has to be smaller than they are
        let radius = if matches!(edge, PlainEdge::Rim | PlainEdge::Foot) {
            d.between(0.4, 8.0)
        } else {
            soft * d.between(0.1, 0.95)
        };
        let degrees = d.between(0.0, 90.0);
        let turn = Affine::turn_z(degrees);
        let shape = rounded_block(2.0 * x, 2.0 * y, soft, 20.0)?.moved(turn)?;
        let solid = match edge {
            PlainEdge::Bottom => shape,
            PlainEdge::Rim => block_at(v3(140.0, 140.0, 15.0), v3(0.0, 0.0, 7.5))?
                .cut(&shape.moved(Affine::shift(v3(0.0, 0.0, -2.0)))?)?,
            PlainEdge::Floor => block_at(v3(140.0, 140.0, 20.0), v3(0.0, 0.0, 5.0))?.cut(&shape)?,
            PlainEdge::Foot => {
                block_at(v3(140.0, 140.0, 20.0), v3(0.0, 0.0, -10.0))?.union(&shape)?
            }
        };
        let height = if edge == PlainEdge::Rim { 15.0 } else { 0.0 };
        Ok(Self {
            case: EdgeCase {
                name: format!("outline {x} x {y} with corners of {soft}, round {radius}"),
                solid,
                places: vec![turn.point(v3(x, 0.0, height))],
                work: EdgeWork::Round(radius),
            },
            edge,
            x,
            y,
            soft,
            radius,
            degrees,
        })
    }

    /// How far the points of the round are off the exact torus and cylinder, and how many there are
    pub fn off(&self, made: &Solid) -> (f64, usize) {
        let (r, soft) = (self.radius, self.soft);
        // the height of the edge, and that of the center of the ball
        let (edge, middle) = match self.edge {
            PlainEdge::Rim => (15.0_f64, 15.0 - r),
            _ => (0.0, r),
        };
        let is_outside = matches!(self.edge, PlainEdge::Rim | PlainEdge::Foot);
        let away = Affine::turn_z(-self.degrees);
        made.points()
            .iter()
            .filter(|p| p.z >= middle.min(edge) + 1e-6 && p.z <= middle.max(edge) - 1e-6)
            .filter_map(|&p| {
                let q = away.point(p);
                let (a, b) = (q.x.abs() - self.x + soft, q.y.abs() - self.y + soft);
                let out = if a > 0.0 && b > 0.0 {
                    v3(a, b, 0.0).len()
                } else {
                    a.max(b)
                } - soft;
                let far = if is_outside { out - r } else { out + r };
                (out <= r + 1.0).then(|| (v3(far, p.z - middle, 0.0).len() - r).abs())
            })
            .fold((0.0, 0), |(most, count), off| (off.max(most), count + 1))
    }
}
