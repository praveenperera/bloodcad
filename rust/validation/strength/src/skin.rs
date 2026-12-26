//! What lies near the surface of a mesh, and whether a mesh is the body of its file

use crate::Trouble;
use crate::case::{Case, Inside};
use crate::mesh::Mesh;
use crate::point::{Point, bounds, point};
use crate::surface::Surface;
use crate::tensor::Stuff;
use crate::words::{of_point, short};

/// Triangles in boxes, to find those that lie within `reach` of a place
struct Walls {
    reach: f64,
    low: Point,
    side: f64,
    count: [usize; 3],
    boxes: Vec<Vec<usize>>,
    triangles: Vec<[Point; 3]>,
}

impl Walls {
    fn new(triangles: Vec<[Point; 3]>, reach: f64) -> Self {
        let (low, high) = bounds(triangles.iter().flatten().copied());
        let size = high - low;
        let side = reach.max(size.x.max(size.y).max(size.z) / 60.0);
        let count = size.array().map(|x| (x / side) as usize + 3);
        let low = low - point(side, side, side);
        let boxes = vec![vec![]; count.iter().product()];
        let mut out = Self {
            reach,
            low,
            side,
            count,
            boxes,
            triangles,
        };
        let more = point(reach, reach, reach);
        for t in 0..out.triangles.len() {
            let (from, to) = bounds(out.triangles[t]);
            let (from, to) = (out.box_of(from - more), out.box_of(to + more));
            for i in from[0]..=to[0] {
                for j in from[1]..=to[1] {
                    for k in from[2]..=to[2] {
                        let at = out.number([i, j, k]);
                        out.boxes[at].push(t);
                    }
                }
            }
        }
        out
    }
    /// The box of a place, and outside of all boxes the nearest one
    fn box_of(&self, at: Point) -> [usize; 3] {
        let to = ((at - self.low) * (1.0 / self.side)).array();
        std::array::from_fn(|k| (to[k].max(0.0) as usize).min(self.count[k] - 1))
    }
    fn number(&self, [i, j, k]: [usize; 3]) -> usize {
        (i * self.count[1] + j) * self.count[2] + k
    }
    /// Whether a wall lies within reach
    fn are_near(&self, at: Point) -> bool {
        let own = &self.boxes[self.number(self.box_of(at))];
        own.iter()
            .any(|t| at.to_triangle(self.triangles[*t]) <= self.reach)
    }
}

/// In how many steps a piece of the mesh goes from the core to the skin
pub const STEPS: usize = 5;

/// What lies where in a mesh
pub struct Skin {
    /// For each piece how many of the steps are skin
    pub steps: Vec<usize>,
    /// For each point whether it is in the skin
    pub points: Vec<bool>,
}

impl Skin {
    /// Pieces that reach over the border get a stuff between both, so that the border does not become a stair
    pub fn of(mesh: &Mesh, inside: Inside) -> Self {
        let Inside::Core { skin, .. } = inside else {
            let (steps, points) = (
                vec![STEPS; mesh.bricks.len()],
                vec![true; mesh.points.len()],
            );
            return Self { steps, points };
        };
        let near = Walls::new(mesh.triangles(), skin);
        let step = |brick| {
            let corners = mesh.corners(brick);
            let middle = corners.iter().fold(Point::default(), |sum, a| sum + *a) * 0.25;
            // four places inside, each halfway from the middle to a corner
            let four = corners
                .iter()
                .filter(|a| near.are_near((middle + **a) * 0.5))
                .count();
            four + usize::from(near.are_near(middle))
        };
        Self {
            steps: (0..mesh.bricks.len()).map(step).collect(),
            points: mesh.points.iter().map(|at| near.are_near(*at)).collect(),
        }
    }
}

impl Case {
    /// The stuff of a piece with so many steps of skin
    pub fn stuff_at(&self, steps: usize) -> Stuff {
        match self.inside {
            Inside::Solid => self.stuff,
            Inside::Core { stuff, .. } => self.stuff.mixed(stuff, steps as f64 / STEPS as f64),
        }
    }
}

/// How far the mesh may lie from the surface of the file, in mm
const SAME: f64 = 0.002;

impl Mesh {
    /// Fails unless the mesh is the body that the file has, by its volume and by the distance both ways
    pub fn must_be(&self, s: &Surface) -> Result<(), Trouble> {
        let (own, file) = (self.volume(), s.volume());
        if (own / file - 1.0).abs() > 1e-4 {
            let why = format!(
                "the mesh has {} mm3, and the file {}",
                short(own),
                short(file)
            );
            return Err(Trouble::Contradiction(why));
        }
        let (mine, theirs) = (
            self.triangles(),
            (0..s.corners.len()).map(|t| s.places(t)).collect(),
        );
        let (mesh, file) = (Walls::new(mine, SAME), Walls::new(theirs, SAME));
        for (one, other, name) in [(&mesh, &file, "file"), (&file, &mesh, "mesh")] {
            let places = one
                .triangles
                .iter()
                .flat_map(|[a, b, c]| [*a, (*a + *b + *c) * (1.0 / 3.0)]);
            if let Some(at) = places.into_iter().find(|at| !other.are_near(*at)) {
                let why = format!(
                    "the {name} has no wall at {}, where the other has one",
                    of_point(at)
                );
                return Err(Trouble::Contradiction(why));
            }
        }
        Ok(())
    }
}
