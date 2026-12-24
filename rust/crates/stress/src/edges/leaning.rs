//! Feet of posts with round uprights that lean, against the balls that leave them

use bloodcad_kernel::{Affine, Direction, Solid, Tolerance, V3, v3};

use super::{CaseError, EdgeCase, EdgeWork, block_at};
use crate::dice::Dice;
use crate::edges::lids::{OutlinePlace, add_ball, quarter_turn};

/// A post of 2x by 2y mm that stands in a slab, turned about z and then tilted about x
#[derive(Clone, Debug)]
pub struct LeaningPost {
    x: f64,
    y: f64,
    /// The radius of each upright, counterclockwise from the one at +x +y
    soft: [f64; 4],
    stands: Affine,
    foot: f64,
}

impl LeaningPost {
    fn random(d: &mut Dice, tilt: f64) -> Self {
        let (x, y) = (d.between(4.0, 14.0), d.between(4.0, 26.0));
        let soft = std::array::from_fn(|_| d.between(0.2, 3.0).min(0.8 * x.min(y)));
        let turn = Affine::turn_z(d.between(0.0, 360.0));
        let stands = turn.then(Affine::turn_x(d.between(0.0, 1.0) * tilt));
        Self {
            x,
            y,
            soft,
            stands,
            foot: d.between(0.5, 6.0),
        }
    }

    /// Posts that lean by up to `tilt` degrees
    pub fn row(seed: u64, count: usize, tilt: f64) -> Vec<Self> {
        let mut d = Dice::new(seed);
        (0..count).map(|_| Self::random(&mut d, tilt)).collect()
    }

    /// Where the uprights are, before they are rounded
    fn corners(&self) -> [V3; 4] {
        let (x, y) = (self.x, self.y);
        [
            v3(x, y, 10.0),
            v3(-x, y, 10.0),
            v3(-x, -y, 10.0),
            v3(x, -y, 10.0),
        ]
    }

    /// The place `z` above the slab that lies above a point of the outline
    fn at_height(&self, x: f64, y: f64, z: f64) -> V3 {
        let low = self.stands.point(v3(x, y, 0.0));
        let up = self.stands.vector(Direction::Z.vector());
        low + up * ((z - low.z) / up.z)
    }

    fn on_slab(&self) -> Result<Solid, CaseError> {
        let mut post = block_at(v3(2.0 * self.x, 2.0 * self.y, 50.0), v3(0.0, 0.0, 10.0))?;
        for (at, r) in self.corners().into_iter().zip(self.soft) {
            post = post.fillet(&post.edges_at(&[at])?, r, Tolerance::STANDARD)?;
        }
        let slab = block_at(v3(200.0, 200.0, 40.0), v3(0.0, 0.0, -20.0))?;
        Ok(slab.union(&post.moved(self.stands)?)?)
    }

    /// The post on its slab with the round at its foot
    pub fn case(&self) -> Result<EdgeCase, CaseError> {
        let (x, y) = (self.x, self.y);
        Ok(EdgeCase {
            name: format!("foot {}", self.foot),
            solid: self.on_slab()?,
            places: [(x, 0.0), (0.0, y), (-x, 0.0), (0.0, -y)]
                .map(|(x, y)| self.at_height(x, y, 0.0))
                .to_vec(),
            work: EdgeWork::Round(self.foot),
        })
    }

    /// Points of the exact foot, on the balls that touch slab and post
    ///
    /// The way of the center comes from the outline alone, so nothing here depends on facets or on
    /// the code under test
    pub fn exact_foot(&self) -> Vec<V3> {
        let r = self.foot;
        let mut row: Vec<OutlinePlace> = Vec::new();
        for (k, (at, inner)) in self.corners().into_iter().zip(self.soft).enumerate() {
            let inside = |x: f64| x - if x < 0.0 { -inner } else { inner };
            row.extend(quarter_turn(
                inside(at.x),
                inside(at.y),
                inner,
                90.0 * k as f64,
            ));
        }
        // along the side behind each upright
        let n = row.len();
        for k in 0..4 {
            let (from, to) = (row[13 * k + 12], row[(13 * k + 13) % n]);
            for i in 1..8 {
                let t = f64::from(i) / 8.0;
                row.push(OutlinePlace {
                    x: from.x + (to.x - from.x) * t,
                    y: from.y + (to.y - from.y) * t,
                    ..from
                });
            }
        }
        let mut out = Vec::new();
        for on in row {
            let center = self.at_height(on.x + r * on.nx, on.y + r * on.ny, r);
            let to_post = self.stands.vector(v3(-on.nx, -on.ny, 0.0));
            add_ball(&mut out, center, [to_post, v3(0.0, 0.0, -1.0)], r);
        }
        out
    }
}

/// How far the farthest of these points lies off a surface
pub fn farthest_off(s: &Solid, points: &[V3]) -> f64 {
    let near = s.nearby();
    let off = points.iter().map(|&p| (near.nearest(p) - p).len());
    off.fold(0.0, f64::max)
}
