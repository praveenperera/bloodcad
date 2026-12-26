//! Triangles of an open or closed surface, and the walls, blocks and solids that they become

use std::collections::HashMap;

use super::error::{
    FreeformError,
    FreeformErrorKind::{BelowFloor, Crosses, Doubled, NotClosed, Overhang, Overlaps, TooFine},
};
use super::near::mean_of;
use crate::error::{
    Place, ShapeError,
    ShapeErrorKind::{SelfCrossing, StrayHole},
};
use crate::ids::{Id, PointId, Table};
use crate::mesh::six_volumes;
use crate::plane::{Direction, Plane};
use crate::region::{Region, polygon_area};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::{Soup, quad_twist};
use crate::tolerance::{LEVEL, MOST_POINTS, SPECK, Tolerance};
use crate::vector::{ORIGIN, V2, V3};

/// Triangles of an open or closed surface, with the directions in front of its points
///
/// `triangles` run counterclockwise seen from the front. `sides` says how many walls the borders may
/// give
#[derive(Clone, Debug)]
pub(crate) struct FreeSheet {
    pub(crate) at: Table<PointId, V3>,
    pub(crate) front: Table<PointId, V3>,
    pub(crate) triangles: Vec<[PointId; 3]>,
    pub(crate) borders: Vec<Border>,
    pub(crate) sides: usize,
}

/// A border as steps from point to point, with the surface on its left seen from the front
#[derive(Clone, Debug)]
pub(crate) struct Border {
    /// The number of the wall that it gets
    pub(crate) side: usize,
    pub(crate) path: Vec<PointId>,
}

impl Border {
    /// The points once, if it goes around
    fn ring(&self) -> Option<&[PointId]> {
        let (last, ring) = self.path.split_last()?;
        (ring.first() == Some(last)).then_some(ring)
    }

    fn steps(&self) -> impl Iterator<Item = [PointId; 2]> {
        self.path.windows(2).map(|w| [w[0], w[1]])
    }
}

/// Which way the triangles of a sheet go into a solid
#[derive(Clone, Copy, PartialEq, Eq)]
enum Facing {
    Front,
    Back,
}

/// The point `count` numbers later
fn later(p: PointId, count: usize) -> PointId {
    PointId::new(p.row() + count)
}

impl FreeSheet {
    /// Adds the triangles, with `first` in front of the point numbers
    fn fill(&self, soup: &mut Soup, first: usize, facing: Facing) {
        for t in &self.triangles {
            let [a, b, c] = t.map(|p| later(p, first));
            soup.triangle(match facing {
                Facing::Front => [a, b, c],
                Facing::Back => [c, b, a],
            });
        }
    }

    /// The wall between two distances in front of the surface, which may lie behind it
    ///
    /// The back is [`START_FACE`](crate::START_FACE), the front [`END_FACE`](crate::END_FACE), and
    /// the borders are the walls
    pub(crate) fn wall(
        &self,
        [low, high]: [f64; 2],
        tolerance: Tolerance,
    ) -> Result<Solid, FreeformError> {
        let count = self.at.len();
        let mut soup = Soup::default();
        for layer in [low, high] {
            let points = self.at.iter().zip(self.front.iter());
            soup.points.extend(points.map(|(&p, &f)| p + f * layer));
        }
        soup.begin(Surface::Free);
        self.fill(&mut soup, 0, Facing::Back);
        soup.begin(Surface::Free);
        self.fill(&mut soup, count, Facing::Front);
        // the edge twists where the direction in front turns along the border, so it gets more than
        // one strip
        let mut twist: f64 = 0.0;
        for [p, q] in self.borders.iter().flat_map(Border::steps) {
            let corners = [p, q, later(q, count), later(p, count)];
            let [a, b, c, d] = corners.map(|p| soup.points[p]);
            twist = twist.max(quad_twist(a, b, c, d));
        }
        let strips = (twist / tolerance.chord - 1e-9).ceil().max(1.0);
        let has_room = strips <= MOST_POINTS as f64;
        if !has_room {
            return Err(TooFine.into());
        }
        let strips = strips as usize;
        // the first of the points between back and front. A corner belongs to two borders
        let mut between: HashMap<PointId, PointId> = HashMap::new();
        for side in 0..self.sides {
            soup.begin(Surface::Free);
            for b in self.borders.iter().filter(|b| b.side == side) {
                for &p in &b.path {
                    if strips == 1 || between.contains_key(&p) {
                        continue;
                    }
                    between.insert(p, PointId::new(soup.points.len()));
                    let (from, to) = (soup.points[p], soup.points[later(p, count)]);
                    for k in 1..strips {
                        let share = k as f64 / strips as f64;
                        soup.points.push(from + (to - from) * share);
                    }
                }
                // the point on line `k` of the strips, counted from the back
                let on_line = |p: PointId, k: usize| match k {
                    0 => p,
                    k if k == strips => later(p, count),
                    k => later(between[&p], k - 1),
                };
                for [p, q] in b.steps() {
                    for k in 0..strips {
                        soup.quad([
                            on_line(p, k),
                            on_line(q, k),
                            on_line(q, k + 1),
                            on_line(p, k + 1),
                        ]);
                    }
                }
            }
        }
        proved(soup)
    }

    /// The block between the surface and a plane that lies below it
    pub(crate) fn block(&self, floor: Plane) -> Result<Solid, FreeformError> {
        let up = floor.normal().vector();
        let mut soup = Soup::default();
        soup.points = self.at.clone();
        let mut lowest = (f64::INFINITY, ORIGIN);
        for &p in self.at.iter() {
            let height = (p - floor.origin()).dot(up);
            if height < lowest.0 {
                lowest = (height, p);
            }
        }
        if lowest.0 <= SPECK {
            return Err(BelowFloor.at(lowest.1));
        }
        let facing = self.facing(up)?;
        let mut borders = self.borders.clone();
        if facing == Facing::Back {
            for b in &mut borders {
                b.path.reverse();
            }
        }
        let mut loops = closed_loops(&borders);
        // the outer line comes first. No two sides of the surface lie over each other if these lines
        // stay apart
        let mut flat: Vec<Vec<V2>> = loops
            .iter()
            .map(|l| l.iter().map(|&p| floor.to_local(self.at[p])).collect())
            .collect();
        if let [first, second] = flat.as_slice()
            && polygon_area(second).abs() > polygon_area(first).abs()
        {
            flat.reverse();
            loops.reverse();
        }
        let bottom = region(floor, flat)?;
        let mut low: HashMap<PointId, PointId> = HashMap::new();
        let mut feet: Vec<PointId> = Vec::new();
        for (&p, &q) in loops.iter().flatten().zip(bottom.loops().iter().flatten()) {
            let foot = soup.points.push(floor.to_world(q));
            feet.push(foot);
            low.insert(p, foot);
        }
        soup.begin(Surface::Flat {
            through: floor.origin(),
            outward: floor.normal().reversed(),
        });
        for [a, b, c] in bottom.triangles()? {
            soup.triangle([c, b, a].map(|p| feet[p.row()]));
        }
        soup.begin(Surface::Free);
        self.fill(&mut soup, 0, facing);
        for side in 0..self.sides {
            soup.begin(Surface::Free);
            for b in borders.iter().filter(|b| b.side == side) {
                for [p, q] in b.steps() {
                    soup.quad([low[&p], low[&q], q, p]);
                }
            }
        }
        proved(soup)
    }

    /// Which side of the surface shows upwards. It has to be the same one everywhere
    fn facing(&self, up: V3) -> Result<Facing, FreeformError> {
        let triangles = || {
            self.triangles
                .iter()
                .filter(|[a, b, c]| a != b && b != c && c != a)
        };
        let normal = |t: &[PointId; 3]| {
            let [a, b, c] = t.map(|p| self.at[p]);
            (b - a).cross(c - a)
        };
        let sum = triangles().fold(0.0, |sum, t| sum + normal(t).dot(up));
        let facing = if sum > 0.0 {
            Facing::Front
        } else {
            Facing::Back
        };
        for t in triangles() {
            let n = normal(t);
            let rise = match facing {
                Facing::Front => n.dot(up),
                Facing::Back => -n.dot(up),
            };
            let leans_up = rise > 1e-9 * n.len();
            if !leans_up {
                return Err(Overhang.at(self.at[t[0]]));
            }
        }
        Ok(facing)
    }

    /// The space between a surface and the lids on its flat borders
    ///
    /// Lids of a first row or column are [`START_FACE`](crate::START_FACE), and those of a last one
    /// [`END_FACE`](crate::END_FACE)
    pub(crate) fn filled(&self) -> Result<Solid, FreeformError> {
        let mut soup = Soup::default();
        soup.points = self.at.clone();
        let mut starts: Vec<Vec<PointId>> = Vec::new();
        let mut ends: Vec<Vec<PointId>> = Vec::new();
        for b in &self.borders {
            if let Some(ring) = b.ring() {
                let is_start = b.side == 0 || b.side == 3;
                let lids = if is_start { &mut starts } else { &mut ends };
                lids.push(ring.to_vec());
            }
        }
        // the borders of an open sheet share one lid
        if starts.is_empty() && ends.is_empty() {
            starts = closed_loops(&self.borders);
        }
        for lids in [starts, ends] {
            if lids.is_empty() {
                soup.begin(Surface::Free);
            }
            for path in lids {
                self.close(&mut soup, &path)?;
            }
        }
        soup.begin(Surface::Free);
        self.fill(&mut soup, 0, Facing::Front);
        proved(soup)
    }

    /// Adds a flat lid on a border
    fn close(&self, soup: &mut Soup, path: &[PointId]) -> Result<(), FreeformError> {
        let points: Vec<V3> = path.iter().map(|&p| self.at[p]).collect();
        let first = points[0];
        let normal = (0..points.len()).fold(ORIGIN, |sum, i| {
            sum + (points[i] - first).cross(points[(i + 1) % points.len()] - first)
        });
        let direction = Direction::new(normal)?;
        let plane = Plane::facing(mean_of(&points), direction)?;
        for &p in &points {
            if (p - plane.origin()).dot(direction.vector()).abs() > LEVEL {
                return Err(NotClosed.at(p));
            }
        }
        let flat = points.iter().map(|&p| plane.to_local(p)).collect();
        let lid = region(plane, vec![flat])?;
        soup.begin(Surface::Flat {
            through: plane.origin(),
            outward: direction.reversed(),
        });
        // the lid runs along the border the other way around
        for [a, b, c] in lid.triangles()? {
            soup.triangle([c, b, a].map(|p| path[p.row()]));
        }
        Ok(())
    }
}

/// The region inside of borders, seen from the front of their plane
fn region(plane: Plane, flat: Vec<Vec<V2>>) -> Result<Region, FreeformError> {
    Region::new(flat).map_err(|e: ShapeError| {
        let mut error = match e.kind {
            SelfCrossing | StrayHole => Overlaps.into(),
            _ => FreeformError::from(e),
        };
        if let Some(Place::Sketch(p)) = e.place {
            error.place = Some(plane.to_world(p));
        }
        error
    })
}

/// Proves the triangles closed, facing outward and free of crossings
fn proved(mut soup: Soup) -> Result<Solid, FreeformError> {
    let Some(first) = soup.triangles.first() else {
        return Err(Doubled.into());
    };
    let o = soup.points[first[0]];
    let triangles = soup.triangles.iter().map(|t| t.map(|p| soup.points[p]));
    if six_volumes(triangles, o) < 0.0 {
        soup.turn_over();
    }
    let made = soup.into_solid()?;
    match made.self_crossing()? {
        Some(p) => Err(Crosses.at(p)),
        None => Ok(made),
    }
}

/// The borders as closed lines. The four sides of an open sheet make one
fn closed_loops(borders: &[Border]) -> Vec<Vec<PointId>> {
    let rings: Vec<Vec<PointId>> = borders
        .iter()
        .filter_map(|b| b.ring().map(<[_]>::to_vec))
        .collect();
    let Some(first) = borders.first().filter(|_| rings.is_empty()) else {
        return rings;
    };
    // put end to end, whichever way they run
    let mut at = first.path[0];
    let mut left: Vec<&Border> = borders.iter().collect();
    let mut round = Vec::new();
    while let Some(k) = left.iter().position(|b| b.path[0] == at) {
        if let Some((&last, path)) = left.remove(k).path.split_last() {
            round.extend(path);
            at = last;
        }
    }
    vec![round]
}
