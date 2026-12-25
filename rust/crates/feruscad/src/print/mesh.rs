//! The triangles of a body the way a file holds them

use std::f64::consts::PI;
use std::fmt;

use feruscad_kernel::trig::atan2;
use feruscad_kernel::{
    self as kernel, Bounds, Id, JoinedInFile, PlaceOrder, Side, Table, V3, find_fold, join_in_file,
    v3,
};

use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::text::{short, spot};

/// The most triangles in one mesh
pub(super) const MOST_TRIANGLES: usize = 2_000_000;

/// The farthest a point may be from the origin along an axis, in mm
pub(super) const MOST_DISTANCE: f64 = 100_000.0;

fn refused(reason: impl Into<String>) -> Fault {
    Fault::new(FaultCode::BadMesh, "mesh", reason)
}

pub(super) fn has_too_many() -> Fault {
    let reason = format!("it has more than {MOST_TRIANGLES} triangles");
    Fault::new(FaultCode::TooLarge, "mesh", reason)
}

/// Whether a point is near enough for a file. One that is no number is not
fn is_in_reach(p: V3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.abs() <= MOST_DISTANCE)
}

/// The box around points. There has to be one
pub(super) fn box_of(points: impl IntoIterator<Item = V3>) -> Bounds {
    points
        .into_iter()
        .map(at_point)
        .reduce(Bounds::join)
        .expect("a mesh has points")
}

fn at_point(p: V3) -> Bounds {
    Bounds { low: p, high: p }
}

/// Closed surfaces around solid material
///
/// Every edge joins exactly two triangles that agree on which side is out, no triangle is flat, and
/// the triangles go counterclockwise seen from outside. Positions have single precision, as in STL
/// files and slicers, so a file holds exactly the mesh that was checked. A surface that lies on
/// itself is refused, as with a wall too thin for the file, and so is a cavity that leaves no wall.
/// Bodies may touch. Surfaces that cross are not looked for, and a cavity is only tested at one of
/// its points
///
/// The points are in the order in which the triangles use them, where [`kernel::FileMesh`] keeps that
/// of the solid. Both leave out a triangle that rounding takes away
#[derive(Clone, PartialEq)]
pub(crate) struct Mesh {
    pub(super) points: Vec<V3>,
    pub(super) triangles: Vec<[u32; 3]>,
}

impl fmt::Debug for Mesh {
    /// How many triangles it has and where, since a list of all points tells nobody anything
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Bounds { low, high } = self.bounds();
        let count = self.triangles.len();
        write!(
            f,
            "Mesh({count} triangles from {} to {})",
            spot(low),
            spot(high)
        )
    }
}

/// A mesh with the numbers of the triangles that are left in it, out of the `of` that it was made
/// from
#[derive(Debug)]
pub(super) struct Traced {
    pub(super) mesh: Mesh,
    pub(super) kept: Vec<usize>,
    pub(super) of: usize,
}

impl Traced {
    /// Checks triangles, which name their corners by places in `points`
    ///
    /// Points at the same position become one, so a producer may repeat them along sharp edges.
    /// Points that differ stay apart, since moving them would hide a gap. A triangle with two
    /// corners in one position covers nothing and is left out, and the edges beside it still have
    /// to meet
    pub(super) fn new(points: &[V3], triangles: &[[u32; 3]]) -> Result<Self> {
        if triangles.len() > MOST_TRIANGLES || points.len() > 3 * MOST_TRIANGLES {
            return Err(has_too_many());
        }
        for (t, corners) in triangles.iter().enumerate() {
            if let Some(corner) = corners.iter().find(|&&c| c as usize >= points.len()) {
                return Err(refused(format!(
                    "triangle {t} names point {corner}, which does not exist"
                )));
            }
        }
        if let Some(at) = points.iter().position(|&p| !is_in_reach(p)) {
            let far = short(MOST_DISTANCE);
            return Err(refused(format!(
                "point {at} is not a position within {far} mm"
            )));
        }
        let (mesh, kept) = Mesh::joined(points, triangles);
        if mesh.triangles.is_empty() {
            return Err(refused("it has no triangles"));
        }
        // single precision differences and products are exact in double precision, so zero means
        // flat
        let is_flat = |t: &&[u32; 3]| mesh.normal(**t) == v3(0.0, 0.0, 0.0);
        if let Some(&flat) = mesh.triangles.iter().find(is_flat) {
            let place = spot(mesh.corners(flat)[0]);
            return Err(refused(format!("the triangle at {place} is flat")));
        }
        let shells = mesh.shells()?;
        mesh.check_shells(&shells)?;
        Ok(Self {
            mesh,
            kept,
            of: triangles.len(),
        })
    }
}

/// Which surface each triangle belongs to, by the number of its first triangle
struct Shells(Vec<usize>);

/// One closed surface, with a point on it and six times the volume that it goes around
struct Shell {
    first: usize,
    bounds: Bounds,
    size: f64,
    noise: f64,
    widest: f64,
    on: V3,
}

/// An edge from its lower point to its higher one, a side `3 * t + i` of a triangle on it, and
/// whether that side runs down. Those on one edge sort next to each other
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct EdgeSide {
    edge: (u32, u32),
    side: usize,
    runs_down: bool,
}

impl Mesh {
    /// The mesh of a solid, as it lies. Fails when the solid has a wall too thin for a file
    pub(crate) fn of(solid: &kernel::Solid) -> Result<Self> {
        let number =
            |h: Side| u32::try_from(solid.corners()[h].row()).expect("a point has 32 bits");
        let triangles: Vec<[u32; 3]> = solid.triangles().map(|t| t.sides().map(number)).collect();
        Self::new(solid.points().as_slice(), &triangles)
    }

    /// Checks triangles, which name their corners by places in `points`
    pub(super) fn new(points: &[V3], triangles: &[[u32; 3]]) -> Result<Self> {
        Ok(Traced::new(points, triangles)?.mesh)
    }

    /// Rounds the points and gives those at one position one number, as every file of a part does. Gives
    /// the numbers of the triangles that are left too
    fn joined(points: &[V3], triangles: &[[u32; 3]]) -> (Self, Vec<usize>) {
        let (points, triangles) = (points.iter().copied(), triangles.iter().copied());
        let JoinedInFile {
            points,
            triangles,
            kept,
        } = join_in_file(points, triangles, PlaceOrder::Used);
        (Self { points, triangles }, kept)
    }

    pub(super) fn corners(&self, t: [u32; 3]) -> [V3; 3] {
        t.map(|p| self.points[p as usize])
    }

    /// The corners of each triangle
    pub(crate) fn places(&self) -> impl ExactSizeIterator<Item = [V3; 3]> {
        self.triangles.iter().map(|&t| self.corners(t))
    }

    pub(super) fn normal(&self, t: [u32; 3]) -> V3 {
        let [a, b, c] = self.corners(t);
        (b - a).cross(c - a)
    }

    /// Numbers the surface of each triangle, where triangles that share an edge share a surface
    fn shells(&self) -> Result<Shells> {
        let mut sides: Vec<EdgeSide> = self
            .triangles
            .iter()
            .enumerate()
            .flat_map(|(t, corners)| {
                (0..3).map(move |i| {
                    let (from, to) = (corners[i], corners[(i + 1) % 3]);
                    EdgeSide {
                        edge: (from.min(to), from.max(to)),
                        side: 3 * t + i,
                        runs_down: from > to,
                    }
                })
            })
            .collect();
        sides.sort_unstable();
        let mut shell: Vec<usize> = (0..self.triangles.len()).collect();
        let mut pair: Table<Side, Side> = (0..sides.len()).map(Side::new).collect();
        for on_edge in sides.chunk_by(|a, b| a.edge == b.edge) {
            let name = || self.named_edge(on_edge[0].edge);
            let (a, b) = match on_edge {
                [_] => return Err(refused(format!("{} is open", name()))),
                [a, b] => (a, b),
                more => {
                    let count = more.len();
                    return Err(refused(format!(
                        "{} joins {count} triangles in place of 2",
                        name()
                    )));
                }
            };
            if a.runs_down == b.runs_down {
                return Err(refused(format!(
                    "the triangles at {} disagree on which side is out",
                    name()
                )));
            }
            pair[Side::new(a.side)] = Side::new(b.side);
            pair[Side::new(b.side)] = Side::new(a.side);
            let first = root(&mut shell, a.side / 3);
            let second = root(&mut shell, b.side / 3);
            shell[first.max(second)] = first.min(second);
        }
        for t in 0..shell.len() {
            shell[t] = root(&mut shell, t);
        }
        let places: Vec<[V3; 3]> = self.places().collect();
        // a limit of the budget ends the search, and says nothing about the mesh
        match find_fold(&places, &pair).step("mesh")? {
            Some(place) => Err(refused(format!(
                "triangles at {} lie folded onto each other. A wall, a gap or an edge is too thin there",
                spot(place)
            ))),
            None => Ok(Shells(shell)),
        }
    }

    /// An edge in words. That takes longer than to check it, so only a wrong one gets them
    fn named_edge(&self, (from, to): (u32, u32)) -> String {
        let at = |p: u32| spot(self.points[p as usize]);
        format!("the edge from {} to {}", at(from), at(to))
    }

    /// Requires that each surface goes around material, or around a hole inside of material
    fn check_shells(&self, shells: &Shells) -> Result<()> {
        let mut places = vec![0; shells.0.len()];
        let mut found: Vec<Shell> = Vec::new();
        for (t, [a, b, c]) in self.places().enumerate() {
            let first = shells.0[t];
            if first == t {
                places[t] = found.len();
                found.push(Shell {
                    first,
                    bounds: at_point(a),
                    size: 0.0,
                    noise: 0.0,
                    widest: -1.0,
                    on: a,
                });
            }
            let start = self.corners(self.triangles[first])[0];
            let part = (a - start).dot((b - start).cross(c - start));
            let n = self.normal(self.triangles[t]);
            let area = n.dot(n);
            let own = &mut found[places[first]];
            own.size += part;
            own.noise += part.abs() * 1e-12;
            own.bounds = [a, b, c]
                .map(at_point)
                .into_iter()
                .fold(own.bounds, Bounds::join);
            if area > own.widest {
                own.widest = area;
                own.on = (a + b + c) * (1.0 / 3.0);
            }
        }
        for s in &found {
            let is_wrong = |what: &str| {
                let reason = format!("the surface at {} {what}", spot(s.on));
                Err(refused(reason))
            };
            if s.size.abs() <= s.noise {
                return is_wrong("has no volume");
            }
            if s.size < 0.0 && !self.is_inside_others(shells, &places, &found, s) {
                return is_wrong("is inside out");
            }
        }
        Ok(())
    }

    /// Counts how often the other surfaces go around a point on this one, from the angles that they
    /// cover
    fn is_inside_others(
        &self,
        shells: &Shells,
        places: &[usize],
        found: &[Shell],
        s: &Shell,
    ) -> bool {
        let mut angle = 0.0;
        for (corners, &first) in self.places().zip(&shells.0) {
            if first == s.first || !found[places[first]].bounds.holds(at_point(s.on)) {
                continue;
            }
            let [a, b, c] = corners.map(|p| p - s.on);
            let [la, lb, lc] = [a, b, c].map(|v| v.dot(v).sqrt());
            angle += 2.0
                * atan2(
                    a.dot(b.cross(c)),
                    la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb,
                );
        }
        angle > 2.0 * PI
    }

    /// The number of triangles
    pub(crate) fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// The smallest box around the mesh
    pub(crate) fn bounds(&self) -> Bounds {
        box_of(self.points.iter().copied())
    }

    /// The volume of the material in mm³
    pub(crate) fn volume(&self) -> f64 {
        let start = self.points[0];
        let sum = self.places().fold(0.0, |sum, [a, b, c]| {
            sum + (a - start).dot((b - start).cross(c - start))
        });
        sum / 6.0
    }
}

fn root(parent: &mut [usize], of: usize) -> usize {
    let mut at = of;
    while parent[at] != at {
        parent[at] = parent[parent[at]];
        at = parent[at];
    }
    at
}

#[cfg(kani)]
mod proofs;
