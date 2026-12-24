//! `print/mesh.blood`: the triangles that go into a 3MF file, checked once more

use kernel::{Bounds, FileError, Solid, V3, fold_in_file, v3};

pub const MAX_TRIANGLES: usize = 2_000_000;
pub const MAX_DISTANCE: f64 = 100_000.0;

pub struct Mesh {
    pub points: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// The mesh of a solid, as it lies. Fails when the solid has a wall too thin for a file
    pub fn of(solid: &Solid) -> Result<Mesh, FileError> {
        let triangles: Vec<[u32; 3]> = solid.corners().as_chunks::<3>().0.iter().map(|t| t.map(|c| c as u32)).collect();
        Mesh::new(solid.points(), &triangles)
    }
    pub fn new(points: &[V3], triangles: &[[u32; 3]]) -> Result<Mesh, FileError> {
        if triangles.len() > MAX_TRIANGLES || points.len() > 3 * MAX_TRIANGLES {
            return Err(FileError::TooLarge);
        }
        if triangles.iter().flatten().any(|&c| c as usize >= points.len()) {
            return Err(FileError::BadMesh);
        }
        let rounded = points.iter().map(|&p| single(p)).collect::<Result<Vec<V3>, FileError>>()?;
        let mesh = joined(&rounded, triangles);
        if mesh.triangles.is_empty() {
            return Err(FileError::BadMesh);
        }
        for &t in &mesh.triangles {
            // single precision differences and products are exact in double precision, so zero means flat
            let n = mesh.normal(t);
            if n.x == 0.0 && n.y == 0.0 && n.z == 0.0 {
                return Err(FileError::BadMesh);
            }
        }
        let shell = mesh.shells()?;
        mesh.check_shells(&shell)?;
        Ok(mesh)
    }
    pub fn bounds(&self) -> Bounds {
        Bounds::of(&self.points)
    }
    fn at(&self, t: [u32; 3]) -> [V3; 3] {
        t.map(|c| self.points[c as usize])
    }
    fn normal(&self, t: [u32; 3]) -> V3 {
        let [a, b, c] = self.at(t);
        b.minus(a).cross(c.minus(a))
    }

    /// Numbers the surface of each triangle, where triangles that share an edge share a surface
    fn shells(&self) -> Result<Vec<usize>, FileError> {
        let mut sides: Vec<Side> = vec![];
        for (t, corners) in self.triangles.iter().enumerate() {
            for i in 0..3 {
                let from = u64::from(corners[i]);
                let to = u64::from(corners[(i + 1) % 3]);
                let number = (3 * t + i) as u64;
                sides.push(if from < to {
                    Side { edge: from << 32 | to, number_way: number << 1 }
                } else {
                    Side { edge: to << 32 | from, number_way: number << 1 | 1 }
                });
            }
        }
        sides.sort_unstable();
        let mut shell: Vec<usize> = (0..self.triangles.len()).collect();
        let mut pair: Vec<usize> = (0..sides.len()).collect();
        for own in sides.chunk_by(|a, b| a.edge == b.edge) {
            let &[Side { number_way: a, .. }, Side { number_way: b, .. }] = own else { return Err(FileError::BadMesh) };
            if a & 1 == b & 1 {
                return Err(FileError::BadMesh);
            }
            let (a, b) = ((a >> 1) as usize, (b >> 1) as usize);
            pair[a] = b;
            pair[b] = a;
            let first = root(&mut shell, a / 3);
            let second = root(&mut shell, b / 3);
            shell[first.max(second)] = first.min(second);
        }
        for t in 0..shell.len() {
            shell[t] = root(&mut shell, t);
        }
        let places: Vec<[V3; 3]> = self.triangles.iter().map(|&t| self.at(t)).collect();
        if fold_in_file(&places, &pair).is_some() {
            return Err(FileError::FoldedTriangles);
        }
        Ok(shell)
    }

    /// Requires that each surface goes around material, or around a hole inside of material
    fn check_shells(&self, shell: &[usize]) -> Result<(), FileError> {
        let mut places = vec![0; shell.len()];
        let mut found: Vec<Shell> = vec![];
        for t in 0..shell.len() {
            let triangle = self.triangles[t];
            let [a, b, c] = self.at(triangle);
            if shell[t] == t {
                places[t] = found.len();
                found.push(Shell { first: t, room: Bounds::of(&[a]), size: 0.0, noise: 0.0, widest: -1.0, on: a });
            }
            let own = &mut found[places[shell[t]]];
            let start = self.at(self.triangles[shell[t]])[0];
            let part = a.minus(start).dot(b.minus(start).cross(c.minus(start)));
            let n = self.normal(triangle);
            let area = n.dot(n);
            own.size += part;
            own.noise += part.abs() * 1e-12;
            own.room = own.room.join(Bounds::of(&[a, b, c]));
            if area > own.widest {
                own.widest = area;
                own.on = a.plus(b).plus(c).times(1.0 / 3.0);
            }
        }
        for s in &found {
            if s.size.abs() <= s.noise || s.size < 0.0 && !self.inside_others(shell, &places, &found, s) {
                return Err(FileError::BadMesh);
            }
        }
        Ok(())
    }

    /// Counts how often the other surfaces go around a point on this one, from the angles that they cover
    fn inside_others(&self, shell: &[usize], places: &[usize], found: &[Shell], s: &Shell) -> bool {
        let mut angle = 0.0;
        for t in 0..shell.len() {
            if shell[t] == s.first || !holds(&found[places[shell[t]]].room, s.on) {
                continue;
            }
            let [a, b, c] = self.at(self.triangles[t]).map(|p| p.minus(s.on));
            let (la, lb, lc) = (a.dot(a).sqrt(), b.dot(b).sqrt(), c.dot(c).sqrt());
            angle += 2.0 * a.dot(b.cross(c)).atan2(la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb);
        }
        angle > 2.0 * std::f64::consts::PI
    }
}

/// Side `i` of triangle `t`, as `3 * t + i`, and whether it runs down. Those on one edge sort next to each other
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Side {
    edge: u64,
    number_way: u64,
}

/// One closed surface, with a point on it and six times the volume that it goes around
struct Shell {
    first: usize,
    room: Bounds,
    size: f64,
    noise: f64,
    widest: f64,
    on: V3,
}

fn holds(b: &Bounds, p: V3) -> bool {
    p.x >= b.low.x && p.x <= b.high.x && p.y >= b.low.y && p.y <= b.high.y && p.z >= b.low.z && p.z <= b.high.z
}

fn single(p: V3) -> Result<V3, FileError> {
    // comparisons with a number that is not finite are false
    if !(p.x.abs() <= MAX_DISTANCE && p.y.abs() <= MAX_DISTANCE && p.z.abs() <= MAX_DISTANCE) {
        return Err(FileError::BadMesh);
    }
    let round = |x: f64| f64::from(x as f32) + 0.0;
    Ok(v3(round(p.x), round(p.y), round(p.z)))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Spot {
    xy: u64,
    z_place: u64,
}

/// Gives equal positions one number, in the order in which the triangles use them
fn joined(points: &[V3], triangles: &[[u32; 3]]) -> Mesh {
    const UNUSED: u32 = u32::MAX;
    let bits = |x: f64| u64::from((x as f32).to_bits());
    let place = |s: Spot| (s.z_place & 0xffff_ffff) as usize;
    let mut spots: Vec<Spot> = points
        .iter()
        .enumerate()
        .map(|(i, p)| Spot { xy: bits(p.x) << 32 | bits(p.y), z_place: bits(p.z) << 32 | i as u64 })
        .collect();
    spots.sort_unstable();
    let mut same: Vec<usize> = (0..points.len()).collect();
    for w in spots.windows(2) {
        if w[0].xy == w[1].xy && w[0].z_place >> 32 == w[1].z_place >> 32 {
            same[place(w[1])] = same[place(w[0])];
        }
    }
    let mut numbers = vec![UNUSED; points.len()];
    let mut mesh = Mesh { points: vec![], triangles: vec![] };
    for t in triangles {
        let c = t.map(|i| same[i as usize]);
        if c[0] == c[1] || c[1] == c[2] || c[2] == c[0] {
            continue;
        }
        for i in c {
            if numbers[i] == UNUSED {
                numbers[i] = mesh.points.len() as u32;
                mesh.points.push(points[i]);
            }
        }
        mesh.triangles.push(c.map(|i| numbers[i]));
    }
    mesh
}

fn root(parent: &mut [usize], of: usize) -> usize {
    let mut at = of;
    while parent[at] != at {
        parent[at] = parent[parent[at]];
        at = parent[at];
    }
    at
}
