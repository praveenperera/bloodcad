//! What one mesh says about a case

use crate::case::{Case, Push};
use crate::deck::Solved;
use crate::mesh::Mesh;
use crate::patch::Sharp;
use crate::point::Point;
use crate::skin::{STEPS, Skin};
use crate::tensor::{Felt, Tensor};

/// How far from a sharp line the strain is looked at, in mm. The first one leaves nothing out
pub const AWAY: [f64; 5] = [0.0, 0.25, 0.5, 1.0, 2.0];

/// From where to where beside an inner edge the pull across the layers is looked at, in mm. It falls with the distance,
/// so the largest one is that of the nearest point, and a coarse mesh may have none much nearer than the end
const BESIDE: (f64, f64) = (0.25, 1.0);

/// The largest strain of a part in one step of the distance from sharp lines
#[derive(Clone, Copy, Debug, Default)]
pub struct Peak {
    /// By the strain itself
    pub strain: Felt,
    /// By the stress over the stiffness, which is what a bar under the same stress would show
    pub stress: Felt,
    /// Where the pull along the layers is largest
    pub along_at: Point,
    /// Where the pull across them is largest
    pub across_at: Point,
    /// Points that were looked at. Without any, the rest says nothing
    pub points: usize,
}

/// All that one mesh says about a case. Loads and strain belong together, so the answer for another load is a multiple
#[derive(Clone, Debug)]
pub struct Found {
    /// How many points the mesh has
    pub points: usize,
    /// How far the place of the first load moves along that load, as its mean, in mm. A twist moves it around its axis
    pub way: f64,
    /// How far any point moves
    pub farthest: f64,
    /// One for each distance of `AWAY`
    pub peaks: [Peak; 5],
    /// The same below the skin. Without points in a solid part
    pub core: [Peak; 5],
    /// The largest stress across the layers over the stiffness, 0.25 mm beside inner edges. `None` for a part without them
    pub beside_inner: Option<f64>,
    /// The largest stress of planes laid through the stress around each place
    pub fits: Vec<crate::around::Fitted>,
}

/// The way of each point, and the strain at each corner as the mean of the pieces that meet there
pub struct Field {
    /// The way of each point
    pub moved: Vec<Point>,
    /// The strain at each corner
    pub strain: Vec<Tensor>,
    /// Whether a point is a corner of a piece and not the middle of an edge
    pub is_corner: Vec<bool>,
    /// The strain at the four corners of each piece by itself. Only this one keeps the mean over a piece
    pub within: Vec<[Tensor; 4]>,
}

impl Solved {
    /// Turns the strain inside of the pieces into strain at their corners
    pub fn field(self, mesh: &Mesh) -> Field {
        let mut strain = vec![Tensor::default(); mesh.points.len()];
        let mut counts = vec![0.0f64; mesh.points.len()];
        let within: Vec<[Tensor; 4]> = (0..mesh.bricks.len()).map(|i| self.at_corners(i)).collect();
        for (ten, four) in mesh.bricks.iter().zip(&within) {
            for (a, own) in ten.iter().zip(four) {
                strain[*a] = strain[*a].plus(*own, 1.0);
                counts[*a] += 1.0;
            }
        }
        let is_corner: Vec<bool> = counts.iter().map(|n| *n > 0.0).collect();
        strain
            .iter_mut()
            .zip(&counts)
            .for_each(|(sum, n)| *sum = sum.times(1.0 / n.max(1.0)));
        Field {
            moved: self.moved,
            strain,
            is_corner,
            within,
        }
    }
}

/// Whether the pull at a place says something about an inner edge. Right at the edge of a hold it has no limit, whatever
/// the inner edge does
fn is_beside_inner(at: Point, sharp: &[Sharp]) -> bool {
    let to = |is_inner: bool| {
        let lines = sharp.iter().filter(|line| line.is_inner == is_inner);
        lines
            .map(|line| at.to_segment(line.from, line.to))
            .fold(f64::INFINITY, f64::min)
    };
    let least = BESIDE.0 - 1e-9;
    (least..=BESIDE.1).contains(&to(true)) && to(false) >= least
}

impl Field {
    /// The field of the same loads, so many times as large
    pub fn times(&self, k: f64) -> Self {
        Self {
            moved: self.moved.iter().map(|way| *way * k).collect(),
            strain: self.strain.iter().map(|own| own.times(k)).collect(),
            is_corner: self.is_corner.clone(),
            within: (self.within.iter())
                .map(|four| four.map(|own| own.times(k)))
                .collect(),
        }
    }

    /// Looks for the largest strain, in steps of the distance from sharp lines
    pub fn found(&self, mesh: &Mesh, case: &Case, skin: &Skin, sharp: &[Sharp]) -> Found {
        let (mut peaks, mut core) = ([Peak::default(); 5], [Peak::default(); 5]);
        let mut beside_inner: Option<f64> = None;
        for (a, at) in mesh
            .points
            .iter()
            .enumerate()
            .filter(|(a, _)| self.is_corner[*a])
        {
            let to_line = |line: &Sharp| at.to_segment(line.from, line.to);
            let far = sharp.iter().map(to_line).fold(f64::INFINITY, f64::min);
            let (all, stuff) = if skin.points[a] {
                (&mut peaks, case.stuff_at(STEPS))
            } else {
                (&mut core, case.stuff_at(0))
            };
            let by_strain = self.strain[a].felt(case.up);
            // each over the stiffness in its own direction
            let by_stress = stuff
                .stress(self.strain[a], case.up)
                .felt(case.up)
                .over(stuff);
            // the core has a limit of its own, while an edge lies in the skin
            if skin.points[a] && is_beside_inner(*at, sharp) {
                let most = beside_inner.unwrap_or(0.0).max(by_stress.across);
                beside_inner = Some(most);
            }
            for (peak, away) in all.iter_mut().zip(AWAY) {
                // a point on the edge of a circle of this size counts
                if far < away - 1e-9 {
                    continue;
                }
                if by_strain.along > peak.strain.along {
                    peak.along_at = *at;
                }
                if by_strain.across > peak.strain.across {
                    peak.across_at = *at;
                }
                peak.strain = peak.strain.most(by_strain);
                peak.stress = peak.stress.most(by_stress);
                peak.points += 1;
            }
        }
        let farthest = self.moved.iter().map(|way| way.len()).fold(0.0, f64::max);
        let way = self.way_of(mesh, case);
        Found {
            points: mesh.points.len(),
            way,
            farthest,
            peaks,
            core,
            beside_inner,
            fits: vec![],
        }
    }

    fn way_of(&self, mesh: &Mesh, case: &Case) -> f64 {
        let (mut area, mut turned, mut sum) = (0.0, 0.0, Point::default());
        for six in mesh.skins_of(case.holds.len()) {
            let size = mesh.skin(six).len() / 2.0;
            area += size;
            // over a triangle, the shapes of the corners add up to nothing
            for a in &six[3..] {
                sum = sum + self.moved[*a] * (size / 3.0);
                if let Push::Twist { at, axis, .. } = case.loads[0].1 {
                    let around = axis.cross(mesh.points[*a] - at);
                    if around.len() > 1e-9 {
                        turned += self.moved[*a].dot(around.unit()) * size / 3.0;
                    }
                }
            }
        }
        let mean = sum * (1.0 / area);
        match case.loads[0].1 {
            Push::Force(way) => mean.dot(way.unit()),
            Push::Pressure(_) => mean.len(),
            Push::Twist { .. } => turned / area,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_beside_an_inner_edge_is_not_at_the_edge_of_a_hold() {
        let line = |x: f64, is_inner: bool| Sharp {
            from: Point { x, y: 0.0, z: 0.0 },
            to: Point { x, y: 9.0, z: 0.0 },
            is_inner,
        };
        let sharp = [line(0.0, true), line(1.0, false)];
        let is_beside = |x: f64| is_beside_inner(Point { x, y: 4.0, z: 0.0 }, &sharp);
        assert_eq!(
            [0.1, 0.25, 0.75, 0.9, 1.0].map(is_beside),
            [false, true, true, false, false]
        );
        assert!(!is_beside(-1.1) && is_beside(-1.0));
    }
}
