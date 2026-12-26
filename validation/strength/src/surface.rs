//! A closed surface of triangles from an STL file

use std::collections::{HashMap, HashSet};

use crate::Trouble;
use crate::point::{Point, bounds, point};

/// A closed surface of triangles, whose corners share their points
#[derive(Clone, Debug)]
pub struct Surface {
    /// The places of the corners
    pub points: Vec<Point>,
    /// The three corners of each triangle, counterclockwise from outside
    pub corners: Vec<[usize; 3]>,
}

/// The two ends of an edge, the lower number first
pub fn edge_of(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

/// The three edges of a triangle in its own direction
pub fn edges([a, b, c]: [usize; 3]) -> [(usize, usize); 3] {
    [(a, b), (b, c), (c, a)]
}

fn shown(a: Point) -> String {
    crate::words::of_point(a)
}

impl Surface {
    /// Reads an STL file, binary or text, and refuses one that is not closed
    pub fn read(bytes: &[u8]) -> Result<Self, Trouble> {
        let surface = Self::triangles(bytes)?;
        surface.must_be_closed()?;
        Ok(surface)
    }

    /// Reads an STL file whose triangles may face any way
    pub fn triangles(bytes: &[u8]) -> Result<Self, Trouble> {
        let mut out = Self {
            points: vec![],
            corners: vec![],
        };
        let mut known: HashMap<[u64; 3], usize> = HashMap::new();
        let mut add = |out: &mut Self, at: Point| {
            // adding zero turns -0 into 0
            *known
                .entry(at.array().map(|x| (x + 0.0).to_bits()))
                .or_insert_with(|| {
                    out.points.push(at);
                    out.points.len() - 1
                })
        };
        let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|k| bytes[at + k]));
        // the length tells a binary file. Some programs begin those with the word "solid" as well
        let is_binary = bytes.len() >= 84 && bytes.len() as u64 == 84 + 50 * u64::from(word(80));
        if is_binary {
            for t in 0..word(80) as usize {
                let number = |k: usize| f64::from(f32::from_bits(word(84 + 50 * t + 12 + 4 * k)));
                let places =
                    [0, 1, 2].map(|k| point(number(3 * k), number(3 * k + 1), number(3 * k + 2)));
                if places.iter().any(|a| !a.len().is_finite()) {
                    return Err(Trouble::Unreadable(
                        "the STL file has a corner nowhere".into(),
                    ));
                }
                let corner = places.map(|a| add(&mut out, a));
                out.corners.push(corner);
            }
            return Ok(out);
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| Trouble::Unreadable("the STL file is neither binary nor text".into()))?;
        let mut open = vec![];
        for mut row in crate::words::rows(text) {
            if row.takes("vertex") {
                open.push(add(&mut out, row.place()?));
            }
            if let [a, b, c] = open[..] {
                out.corners.push([a, b, c]);
                open.clear();
            }
        }
        Ok(out)
    }

    /// The surface as a binary STL file
    pub fn to_stl(&self) -> Vec<u8> {
        let mut out = vec![0; 80];
        out.extend((self.corners.len() as u32).to_le_bytes());
        for t in 0..self.corners.len() {
            let [a, b, c] = self.places(t);
            for at in [self.normal(t), a, b, c] {
                at.array()
                    .iter()
                    .for_each(|x| out.extend((*x as f32).to_le_bytes()));
            }
            out.extend([0, 0]);
        }
        out
    }

    fn must_be_closed(&self) -> Result<(), Trouble> {
        if self.corners.is_empty() {
            return Err(Trouble::Unreadable("the STL file has no triangles".into()));
        }
        let mut all = HashSet::new();
        for (a, b) in self.corners.iter().flat_map(|c| edges(*c)) {
            if !all.insert((a, b)) {
                let at = shown(self.points[a]);
                return Err(Trouble::Shape(format!(
                    "the surface touches itself at {at}"
                )));
            }
        }
        if let Some((a, _)) = all.iter().find(|(a, b)| !all.contains(&(*b, *a))) {
            let at = shown(self.points[*a]);
            return Err(Trouble::Shape(format!("the surface is open at {at}")));
        }
        if self.volume() > 0.0 {
            Ok(())
        } else {
            Err(Trouble::Shape("the surface is inside out".into()))
        }
    }

    /// The places of the corners of a triangle
    pub fn places(&self, t: usize) -> [Point; 3] {
        self.corners[t].map(|c| self.points[c])
    }
    /// The way out of a triangle, twice as long as its area
    pub fn around(&self, t: usize) -> Point {
        let [a, b, c] = self.places(t);
        (b - a).cross(c - a)
    }
    /// The way out of a triangle, or no way when it is flat
    pub fn normal(&self, t: usize) -> Point {
        let n = self.around(t);
        if n.len() > 0.0 { n.unit() } else { n }
    }
    /// The middle of a triangle
    pub fn middle(&self, t: usize) -> Point {
        let [a, b, c] = self.places(t);
        (a + b + c) * (1.0 / 3.0)
    }
    /// What the surface encloses, in mm3
    pub fn volume(&self) -> f64 {
        let o = self.points[0];
        let of = |t: usize| {
            let [a, b, c] = self.places(t).map(|a| a - o);
            a.cross(b).dot(c) / 6.0
        };
        (0..self.corners.len()).map(of).sum()
    }
    /// The lowest and the highest corner
    pub fn bounds(&self) -> (Point, Point) {
        bounds(self.points.iter().copied())
    }

    /// The same surface with all triangles facing out. gmsh writes some faces the other way round
    pub fn oriented(&self) -> Result<Self, Trouble> {
        let mut of_edge: HashMap<_, Vec<usize>> = HashMap::new();
        for (t, c) in self.corners.iter().enumerate() {
            edges(*c)
                .iter()
                .for_each(|(a, b)| of_edge.entry(edge_of(*a, *b)).or_default().push(t));
        }
        let mut out = self.clone();
        let mut seen = vec![false; self.corners.len()];
        let mut open = vec![0];
        seen[0] = true;
        while let Some(t) = open.pop() {
            for (a, b) in edges(out.corners[t]) {
                for &next in &of_edge[&edge_of(a, b)] {
                    if std::mem::replace(&mut seen[next], true) {
                        continue;
                    }
                    // a neighbor goes along the common edge the other way
                    if edges(out.corners[next]).contains(&(a, b)) {
                        out.corners[next].swap(1, 2);
                    }
                    open.push(next);
                }
            }
        }
        if seen.contains(&false) {
            return Err(Trouble::Shape("the surface has several pieces".into()));
        }
        if out.volume() < 0.0 {
            out.corners.iter_mut().for_each(|c| c.swap(1, 2));
        }
        out.must_be_closed()?;
        Ok(out)
    }

    /// The thinnest wall, looked for straight behind the middle of each larger triangle
    pub fn thinnest(&self) -> f64 {
        let mut best = f64::INFINITY;
        for t in 0..self.corners.len() {
            // slivers of a curve say nothing that their neighbors do not say
            if self.around(t).len() < 0.2 {
                continue;
            }
            let (from, way) = (self.middle(t), -self.normal(t));
            for other in 0..self.corners.len() {
                // a wall has two sides that look away from each other, and an edge has not
                if other == t || self.normal(other).dot(way) < 0.7 {
                    continue;
                }
                if let Some(far) = self.hit(other, from, way).filter(|far| *far > 1e-6) {
                    best = best.min(far);
                }
            }
        }
        best
    }

    /// How far away a ray meets a triangle
    pub fn hit(&self, t: usize, from: Point, way: Point) -> Option<f64> {
        let [a, b, c] = self.places(t);
        let (u, v) = (b - a, c - a);
        let across = way.cross(v);
        let size = u.dot(across);
        if size.abs() < 1e-12 {
            return None;
        }
        let off = from - a;
        let turned = off.cross(u);
        let (i, j) = (off.dot(across) / size, way.dot(turned) / size);
        (i >= 0.0 && j >= 0.0 && i + j <= 1.0).then(|| v.dot(turned) / size)
    }

    /// A box from the origin, as twelve triangles
    pub fn cuboid(x: f64, y: f64, z: f64) -> Self {
        let points = (0..8)
            .map(|i| {
                let on = |bit: usize, size: f64| if i & bit > 0 { size } else { 0.0 };
                point(on(1, x), on(2, y), on(4, z))
            })
            .collect();
        let sides = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [1, 3, 7, 5],
            [3, 2, 6, 7],
            [2, 0, 4, 6],
        ];
        let corners = sides
            .iter()
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
            .collect();
        Self { points, corners }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_survives_its_file() {
        let own = Surface::cuboid(20.0, 6.0, 4.0);
        let read = Surface::read(&own.to_stl()).unwrap();
        assert_eq!((read.points.len(), read.corners.len()), (8, 12));
        assert!((read.volume() - 480.0).abs() < 1e-9);
        assert!((read.thinnest() - 4.0).abs() < 1e-9);
    }
    #[test]
    fn an_open_or_turned_surface_is_refused() {
        let mut open = Surface::cuboid(1.0, 1.0, 1.0);
        open.corners.pop();
        assert!(
            Surface::read(&open.to_stl())
                .unwrap_err()
                .to_string()
                .contains("open at")
        );
        let mut inside_out = Surface::cuboid(1.0, 1.0, 1.0);
        inside_out.corners.iter_mut().for_each(|c| c.swap(0, 1));
        assert!(Surface::read(&inside_out.to_stl()).is_err());
        inside_out.corners[3].swap(0, 1);
        assert!((inside_out.oriented().unwrap().volume() - 1.0).abs() < 1e-12);
    }
}
