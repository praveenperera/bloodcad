//! Shapes with corners where several rounds meet

use std::collections::HashMap;

use feruscad_kernel::{
    Affine, BoxPosition, ORIGIN, PointId, ShapeError, Solid, Triangle, V3, block, v3,
};

use super::{EdgeCase, EdgeWork, block_at};
use crate::dice::Dice;

/// A shape of some 30 mm
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerShape {
    /// A box
    Block,
    /// A box with a pocket
    Pocket,
    /// Two bars, one across the other
    Bars,
    /// A square post on a slab
    Post,
}

impl CornerShape {
    /// `skew` lets bars cross at another angle than 90 degrees
    pub fn build(self, d: &mut Dice, skew: f64) -> Result<Solid, ShapeError> {
        let corner = |size, at| block(size, BoxPosition::Corner(at));
        match self {
            Self::Block => corner(v3(20.0, 16.0, 12.0), ORIGIN),
            Self::Pocket => corner(v3(40.0, 36.0, 20.0), ORIGIN)?
                .cut(&corner(v3(20.0, 16.0, 20.0), v3(10.0, 10.0, 8.0))?),
            Self::Bars => {
                let bar = block_at(v3(40.0, 12.0, 8.0), ORIGIN)?;
                let turned = bar.moved(Affine::turn_z(90.0 + d.between(-skew, skew)))?;
                bar.union(&turned.moved(Affine::shift(v3(0.0, 0.0, 8.0)))?)
            }
            Self::Post => corner(v3(30.0, 30.0, 8.0), ORIGIN)?
                .union(&corner(v3(12.0, 12.0, 20.0), v3(9.0, 9.0, 0.0))?),
        }
    }
}

/// An edge between two flat faces
#[derive(Clone, Copy, Debug)]
pub struct FlatEdge {
    /// Where it ends
    pub ends: [V3; 2],
    /// The way out of the faces on its left and right
    pub sides: [V3; 2],
    /// Whether the solid is less than half of what is around the edge
    pub is_outward: bool,
}

impl FlatEdge {
    /// The place that picks it
    pub fn middle(&self) -> V3 {
        (self.ends[0] + self.ends[1]) * 0.5
    }

    /// How far a place is from the edge
    pub fn distance_to(&self, p: V3) -> f64 {
        let [a, b] = self.ends;
        let along = b - a;
        let share = ((p - a).dot(along) / along.dot(along)).clamp(0.0, 1.0);
        (a + along * share).distance_to(p)
    }
}

/// Every edge between two flat faces
pub fn flat_edges(s: &Solid) -> Vec<FlatEdge> {
    let points = s.points();
    let sides = |t| -> [[PointId; 2]; 3] {
        let [a, b, c] = Triangle::sides(t).map(|h| s.corners()[h]);
        [[a, b], [b, c], [c, a]]
    };
    let mut by_ends: HashMap<[PointId; 2], Triangle> = HashMap::new();
    for t in s.triangles() {
        by_ends.extend(sides(t).map(|ends| (ends, t)));
    }
    let mut out = Vec::new();
    for t in s.triangles() {
        for [a, b] in sides(t) {
            let other = by_ends[&[b, a]];
            let [one, two] = [t, other].map(|t| s.normal(t).unit());
            if a < b && one.dot(two) < 0.999 {
                let far = s.triangle(other).map(|p| one.dot(p - points[a]));
                out.push(FlatEdge {
                    ends: [points[a], points[b]],
                    sides: [one, two],
                    is_outward: far.into_iter().sum::<f64>() < 0.0,
                });
            }
        }
    }
    out
}

/// The place that picks each of these edges
pub fn middles(edges: &[FlatEdge]) -> Vec<V3> {
    edges.iter().map(FlatEdge::middle).collect()
}

/// Ten shapes with all edges rounded, by radii that a family allows
#[derive(Clone, Copy, Debug)]
pub struct Corners {
    /// What the shapes are
    pub shape: CornerShape,
    /// The least and the greatest radius
    pub radii: (f64, f64),
    /// Whether all edges of a shape get the same radius
    pub is_even: bool,
    /// How far bars may be off a right angle, in degrees
    pub skew: f64,
}

impl Corners {
    /// The cases of a seed
    pub fn cases(self, seed: u64) -> Result<Vec<EdgeCase>, ShapeError> {
        let mut d = Dice::new(seed);
        let (low, high) = self.radii;
        (0..10)
            .map(|i| {
                let mut solid = self.shape.build(&mut d, self.skew)?;
                if i > 0 {
                    solid = solid.moved(d.turn())?;
                }
                let r = d.between(low, high);
                let places = middles(&flat_edges(&solid));
                let radii = places
                    .iter()
                    .map(|_| {
                        if self.is_even {
                            r
                        } else {
                            d.between(low, high)
                        }
                    })
                    .collect();
                Ok(EdgeCase {
                    name: format!("shape {i}"),
                    solid,
                    places,
                    work: EdgeWork::Each(radii),
                })
            })
            .collect()
    }
}
