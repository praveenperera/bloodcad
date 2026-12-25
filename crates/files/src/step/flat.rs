//! A body as flat faces with clear borders, the way a STEP file describes it

pub(super) mod border;
mod face;
pub(super) mod groups;
pub(super) mod mesh;
mod sides;
mod wall;

use std::collections::HashMap;

use feruscad_kernel::{Color, FaceNumber, PointId, Solid, Table, Triangle, V3};

pub(super) use self::face::{MOST_CORNERS, axes};
use self::groups::{Group, Groups, Join};
use self::mesh::FlatMesh;
use super::write::StepWriteError::{self, TooThin};

/// How far a face or an edge of a file may be from the solid, in mm. Programs that read the file
/// take places within this for one, and it is the usual number, since some of them do not look at
/// what the file says about it
pub(super) const SLACK: f64 = 1e-7;

/// How far a triangle may leave the plane of its face, and a point the edge that leaves it out.
/// Rounding adds a little more
const FLAT: f64 = 8e-8;

/// How far apart the sides of a face have to be, except at a corner that they share
const APART: f64 = 2.5e-7;

/// The least volume of a hollow for the area of its walls, in mm. One that is 0.000004 mm wide and
/// long has as much
///
/// The search for the thinnest wall leaves out places as small as the end of such a hollow, so
/// nobody could tell whether it touches a wall
const LEAST_HOLLOW: f64 = 1e-6;

/// A body the way a file describes it: flat faces that share their corners
pub(super) struct FlatBody {
    pub(super) points: Table<PointId, V3>,
    /// The faces around the outside
    pub(super) outside: Vec<FlatFace>,
    /// The faces around each hollow
    pub(super) hollows: Vec<Vec<FlatFace>>,
    /// How far a corner of the solid is from the faces and edges at most, in mm
    pub(super) off: f64,
}

/// A walk around a face from corner to corner. It passes none twice
pub(super) type Walk = Vec<PointId>;

/// A flat face
pub(super) struct FlatFace {
    pub(super) at: Anchor,
    pub(super) outward: V3,
    /// Digits behind the point that keep the plane in its place
    pub(super) decimals: usize,
    /// Runs counterclockwise from outside
    pub(super) outline: Walk,
    /// Each runs clockwise from outside
    pub(super) holes: Vec<Walk>,
    pub(super) color: Option<Color>,
}

/// A point of a plane
#[derive(Clone, Copy, Debug)]
pub(super) enum Anchor {
    /// A corner of the face, which takes no line of its own
    Corner(PointId),
    /// Another place, where no corner is exact enough
    Place(V3),
}

/// A plane as a point of it and the way out of the material, of length one
#[derive(Clone, Copy, Debug)]
pub(super) struct Flat {
    pub(super) through: V3,
    pub(super) outward: V3,
}

/// A place that keeps a face from being a clear piece of a plane
struct Flaw {
    group: Group,
    at: V3,
}

/// Decimals that keep the end of a direction of this length in its place
pub(super) fn decimals_for(length: f64) -> usize {
    let mut reach = 1.0;
    let mut decimals = 10;
    while reach < length && decimals < 15 {
        decimals += 1;
        reach *= 10.0;
    }
    decimals
}

impl FlatBody {
    /// The faces of one body, with every one of them proven to be a flat piece with clear borders
    ///
    /// A face that cannot be proven comes apart into pieces, those into triangles, and only a
    /// triangle that is no face either is an error
    pub(super) fn of(
        solid: &Solid,
        colors: &Table<FaceNumber, Option<Color>>,
    ) -> Result<Self, StepWriteError> {
        if let Some(at) = wall::lost_wall(solid)? {
            return Err(TooThin(at));
        }
        let mesh = FlatMesh::of(solid, colors);
        let mut join: Table<Triangle, Join> = Table::filled(mesh.count(), Join::Face);
        loop {
            let groups = mesh.grouped(&join);
            let borders = mesh.borders(&groups);
            let mut off = borders.off;
            let areas = groups.areas(&mesh);
            let mut faces: Table<Group, Option<FlatFace>> = Table::with_capacity(groups.len());
            let mut flaws: Vec<Flaw> = Vec::new();
            for group in groups.all() {
                match mesh.face(&borders.walks[group], &groups, group, areas[group]) {
                    Ok((face, away)) => {
                        off = off.max(away);
                        faces.push(Some(face));
                    }
                    Err(at) => {
                        faces.push(None);
                        flaws.push(Flaw { group, at });
                    }
                }
            }
            if flaws.is_empty() {
                flaws = unpaired_sides(&mesh, &borders.walks);
            }
            let Some(first) = flaws.first() else {
                return mesh.into_body(&groups, faces, off);
            };
            // two faces that do not go together are both in the list, and one of them may be a
            // triangle already
            let mut is_bad = Table::filled(groups.len(), false);
            for flaw in &flaws {
                is_bad[flaw.group] = true;
            }
            let mut has_changed = false;
            for (t, &group) in groups.of.numbered() {
                if is_bad[group] && groups.members(group).len() > 1 && join[t] != Join::Alone {
                    join[t] = join[t].weaker();
                    has_changed = true;
                }
            }
            if !has_changed {
                return Err(TooThin(first.at));
            }
        }
    }
}

/// Faces that have the same side twice in one direction, or a side without its other half
fn unpaired_sides(mesh: &FlatMesh, walks: &Table<Group, Vec<Walk>>) -> Vec<Flaw> {
    let sides = || {
        walks.numbered().flat_map(|(group, walks)| {
            let steps = walks.iter().flat_map(|w| steps_of(w));
            steps.map(move |(from, to)| (group, from, to))
        })
    };
    let mut owner: HashMap<(PointId, PointId), Group> = HashMap::new();
    let mut flaws = Vec::new();
    for (group, from, to) in sides() {
        if let Some(other) = owner.insert((from, to), group) {
            let at = mesh.points[from];
            flaws.extend([group, other].map(|group| Flaw { group, at }));
        }
    }
    for (group, from, to) in sides() {
        if !owner.contains_key(&(to, from)) {
            let at = mesh.points[from];
            flaws.push(Flaw { group, at });
        }
    }
    flaws
}

/// The steps of a walk from each corner to the next, and from the last to the first
pub(super) fn steps_of(walk: &[PointId]) -> impl Iterator<Item = (PointId, PointId)> {
    let next = walk.iter().cycle().skip(1);
    walk.iter().copied().zip(next.copied())
}

/// The shell of each triangle, and the triangles in an order in which every one touches an earlier
/// one of its shell
struct Shells {
    /// 0 for the outside, and from 1 on for the hollows
    of: Table<Triangle, usize>,
    count: usize,
    order: Vec<Triangle>,
}

impl FlatMesh {
    /// The shells of a body: around the outside first, then around each hollow. Fails with a place
    /// in a hollow that has less room than [`LEAST_HOLLOW`]
    fn shells(&self) -> Result<Shells, StepWriteError> {
        let mut of: Table<Triangle, Option<usize>> = Table::filled(self.count(), None);
        let mut order: Vec<Triangle> = Vec::with_capacity(self.count());
        let mut volumes: Vec<f64> = Vec::new();
        let mut narrow = None;
        for seed in of.ids() {
            if of[seed].is_some() {
                continue;
            }
            // a corner of its own keeps the volume of a tiny hollow exact
            let [o, ..] = self.triangle(seed);
            let (mut six, mut twice) = (0.0, 0.0);
            let id = volumes.len();
            of[seed] = Some(id);
            let mut at = order.len();
            order.push(seed);
            while let Some(&t) = order.get(at) {
                at += 1;
                let [a, b, c] = self.triangle(t);
                six += (a - o).dot((b - o).cross(c - o));
                twice += self.normal(t).len();
                for other in t.sides().map(|h| self.pair[h].triangle()) {
                    if of[other].is_none() {
                        of[other] = Some(id);
                        order.push(other);
                    }
                }
            }
            if six <= 0.0 && -six / 6.0 < LEAST_HOLLOW * twice / 2.0 {
                narrow = Some(o);
            }
            volumes.push(six);
        }
        if let Some(at) = narrow {
            return Err(TooThin(at));
        }
        let mut outside = 0;
        for (i, &volume) in volumes.iter().enumerate() {
            if volume > volumes[outside] {
                outside = i;
            }
        }
        let place = |shell: Option<usize>| match shell {
            Some(i) if i < outside => i + 1,
            Some(i) if i > outside => i,
            _ => 0,
        };
        Ok(Shells {
            of: of.map(|&shell| place(shell)),
            count: volumes.len(),
            order,
        })
    }

    /// The faces around the outside, and then those around each hollow
    ///
    /// Open CASCADE puts a shell together again from its faces, and looks through all that are left
    /// for each one that touches none before it. Large parts take it minutes without this order
    pub(super) fn grouped_shells(
        &self,
        groups: &Groups,
    ) -> Result<Vec<Vec<Group>>, StepWriteError> {
        let shells = self.shells()?;
        let mut made: Vec<Vec<Group>> = vec![Vec::new(); shells.count];
        let mut is_done = Table::filled(groups.len(), false);
        for t in shells.order {
            let group = groups.of[t];
            if !is_done[group] {
                is_done[group] = true;
                made[shells.of[t]].push(group);
            }
        }
        Ok(made)
    }

    /// Where the plane of a face goes through in the file
    pub(super) fn anchor_place(&self, at: Anchor) -> V3 {
        match at {
            Anchor::Corner(p) => self.points[p],
            Anchor::Place(p) => p,
        }
    }

    /// Puts the proven faces into their shells
    fn into_body(
        self,
        groups: &Groups,
        mut faces: Table<Group, Option<FlatFace>>,
        off: f64,
    ) -> Result<FlatBody, StepWriteError> {
        let shells = self.grouped_shells(groups)?.into_iter();
        let mut made: Vec<Vec<FlatFace>> = shells
            .map(|own| own.into_iter().filter_map(|g| faces[g].take()).collect())
            .collect();
        let hollows = made.split_off(1);
        Ok(FlatBody {
            points: self.points,
            outside: made.pop().unwrap_or_default(),
            hollows,
            off,
        })
    }
}
