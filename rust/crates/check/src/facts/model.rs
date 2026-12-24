//! All parts of a file or a folder, where they belong when they are together

use std::fs::{metadata, read_dir};
use std::path::Path;

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::asked::Subject;
use super::found::Found;
use super::shape::Shape;
use super::skins::Skins;
use crate::mesh::Mesh;
use crate::overlap::{Owner, Solid};
use crate::point::{Point, axis};
use crate::read::{
    Limits, Listed, ReadError, bytes, corners_of, file_name, has_ending, placements, stem,
};
use crate::report::{Fault, USUAL_WORK};
use crate::text::{brief, spot};

/// What is known about one mesh before anything is asked of it
pub(super) struct Health {
    /// Triangles without area, which do no harm in a printed part, and other programs write some
    pub flat: u64,
    /// All else that is wrong with it, or that was not looked at
    pub troubles: Vec<Fault>,
    pub volume: f64,
    /// Its closed surfaces, or nothing when it has open edges
    pub skins: Option<Skins>,
}

impl Health {
    fn of(solid: &Solid) -> Self {
        let r = solid.mesh.report_with(&solid.tree, USUAL_WORK);
        let mut troubles = r.faults();
        troubles.retain(|f| !matches!(f, Fault::Flat(_)));
        if troubles.is_empty() {
            troubles.extend(r.unchecked().map(Fault::Unchecked));
        }
        Self {
            flat: r.flat.found().copied().unwrap_or(0),
            troubles,
            volume: r.sum,
            skins: Skins::of(&solid.mesh),
        }
    }
}

/// A mesh at its place with all that is known about it
pub(super) struct Member {
    pub solid: Solid,
    /// Which way is up when it prints
    pub up: Point,
    pub health: Health,
}

impl Member {
    fn new(solid: Solid, up: Point) -> Self {
        Self {
            health: Health::of(&solid),
            solid,
            up,
        }
    }
}

/// A mesh or some that move together, as `gap all` and the parts in the way of a movement count them
pub(super) struct Unit {
    pub name: String,
    pub solids: Vec<usize>,
}

/// A body with a name of its own, by the surfaces that it has in a solid
struct Named {
    name: String,
    solid: usize,
    skins: Vec<usize>,
}

/// All parts of a file or a folder, where they belong when they are together
///
/// Solids are known by their numbers in `solids`
pub struct Model {
    pub(super) solids: Vec<Member>,
    /// The parts, in the order of the file
    pub(super) parts: Vec<String>,
    /// What each name stands for. Bodies of a part have names too
    pub(super) names: FxHashMap<String, Vec<usize>>,
    /// The names of bodies, in order
    pub(super) bodies: Vec<String>,
    pub(super) units: Vec<Unit>,
    named: Vec<Named>,
}

/// A solid from the corners of triangles, or nothing when none has an area
///
/// A triangle that rounding made a line is left out, as its neighbors meet without it
fn solid_from(corners: &[[Point; 3]]) -> Option<Solid> {
    let is_whole = |t: &&[Point; 3]| {
        let [a, b, c] = t.map(Point::key);
        a != b && b != c && c != a
    };
    let kept: Vec<[Point; 3]> = corners.iter().filter(is_whole).copied().collect();
    Mesh::new(&kept).map(|mesh| Solid::new(mesh, Owner::Nobody))
}

/// Names that are in use, and the next number to try behind each
#[derive(Default)]
struct Names {
    all: FxHashMap<String, Vec<usize>>,
    next: FxHashMap<String, u32>,
}

impl Names {
    /// A name that nothing else has yet
    fn free(&mut self, name: String) -> String {
        if !self.all.contains_key(&name) {
            return name;
        }
        let k = self.next.entry(name.clone()).or_insert(2);
        loop {
            let other = format!("{name}-{k}");
            *k += 1;
            if !self.all.contains_key(&other) {
                return other;
            }
        }
    }
}

impl Model {
    /// Reads an STL file, a 3MF file, a folder with `parts.json`, or a folder with one of these for each part
    pub fn load(path: &Path, limits: &Limits) -> Result<Self, ReadError> {
        Self::of(load(path, limits)?)
    }

    /// Parts by their names and the corners of their triangles, all with z up. A name that comes again gets a number
    pub fn from_corners(parts: Vec<(String, Vec<[Point; 3]>)>) -> Result<Self, ReadError> {
        Self::of(
            parts
                .into_iter()
                .map(|(name, corners)| alone(name, corners))
                .collect(),
        )
    }

    fn of(loaded: Vec<Listed>) -> Result<Self, ReadError> {
        let mut names = Names::default();
        let (mut solids, mut parts, mut bodies, mut units) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for l in loaded {
            let name = names.free(l.name);
            let mut own = Vec::new();
            let is_several = l.bodies.len() > 1;
            for (body, corners) in l.bodies {
                let solid = solid_from(&corners).ok_or_else(|| ReadError::NoArea(name.clone()))?;
                own.push(solids.len());
                if is_several {
                    let is_taken = names.all.contains_key(&body) || body == name;
                    let full = names.free(if is_taken {
                        format!("{name}.{body}")
                    } else {
                        body
                    });
                    names.all.insert(full.clone(), vec![solids.len()]);
                    bodies.push(full);
                }
                solids.push((solid, l.up));
            }
            names.all.insert(name.clone(), own.clone());
            parts.push(name.clone());
            units.push(Unit { name, solids: own });
        }
        let solids = solids
            .into_par_iter()
            .map(|(solid, up)| Member::new(solid, up))
            .collect();
        Ok(Self {
            solids,
            parts,
            names: names.all,
            bodies,
            units,
            named: Vec::new(),
        })
    }

    /// The numbers of all solids that names stand for
    pub(super) fn solids_of(&self, about: &Subject) -> Vec<usize> {
        about
            .names
            .iter()
            .filter_map(|n| self.names.get(n))
            .flatten()
            .copied()
            .collect()
    }

    pub(super) fn members_of(&self, about: &Subject) -> impl Iterator<Item = &Member> {
        self.solids_of(about).into_iter().map(|i| &self.solids[i])
    }

    pub(super) fn shape(&self, about: &Subject) -> Shape<'_> {
        Shape::new(self.members_of(about).map(|m| &m.solid).collect())
    }

    /// The surfaces of a part, each with its solid
    fn surfaces(&self, part: &Subject) -> impl Iterator<Item = (usize, &Skins)> {
        self.solids_of(part)
            .into_iter()
            .filter_map(|i| Some((i, self.solids[i].health.skins.as_ref()?)))
    }

    /// Gives the body at a place a name, with the hollows in it
    pub(super) fn name_body(&mut self, part: &Subject, name: &str, at: Point) -> Found {
        let there = spot(at);
        let mut best: Option<(usize, usize, f64)> = None;
        for (i, skins) in self.surfaces(part) {
            for (k, s) in skins.all.iter().enumerate() {
                let is_smaller = best.is_none_or(|(_, _, volume)| s.volume < volume);
                if s.is_body() && is_smaller && skins.is_around(&self.solids[i].solid.mesh, k, at) {
                    best = Some((i, k, s.volume));
                }
            }
        }
        let shape = self.shape(part);
        let Some((i, k, _)) = best else {
            let n = shape.nearest(at);
            return Found::wrong(format!(
                "there is no material at {there}. The nearest begins {} mm away, at {}",
                brief(n.far),
                spot(n.at)
            ));
        };
        if !shape.holds(at) {
            let near = spot(shape.nearest(at).at);
            return Found::wrong(format!(
                "{there} lies in a hollow. The nearest material is at {near}"
            ));
        }
        if let Some(c) = self
            .named
            .iter()
            .find(|c| c.solid == i && c.skins.contains(&k))
        {
            return Found::wrong(format!("this body has the name {} already", c.name));
        }
        let Member { solid, up, health } = &self.solids[i];
        let mut mine = vec![k];
        let mut corners = Vec::new();
        if let Some(skins) = &health.skins {
            let is_own =
                |&h: &usize| !skins.all[h].is_body() && skins.owner(&solid.mesh, h) == Some(k);
            mine.extend((0..skins.all.len()).filter(is_own));
            corners = skins.corners(&solid.mesh, &mine);
        }
        let Some(solid) = solid_from(&corners) else {
            return Found::wrong(format!("the body at {there} has no area"));
        };
        let body = Member::new(solid, *up);
        let said = format!("a body of {} mm3", brief(body.health.volume));
        self.named.push(Named {
            name: name.to_owned(),
            solid: i,
            skins: mine,
        });
        let own = vec![self.solids.len()];
        self.names.insert(name.to_owned(), own.clone());
        self.bodies.push(name.to_owned());
        self.units.push(Unit {
            name: name.to_owned(),
            solids: own,
        });
        self.solids.push(body);
        Found::right(said)
    }

    /// Leaves the named bodies out of their parts where movements are concerned, so that nothing is in its own way
    pub(super) fn take_bodies_apart(&mut self) {
        let mut units = Vec::new();
        for u in std::mem::take(&mut self.units) {
            let mut own = Vec::new();
            for i in u.solids {
                let gone: Vec<usize> = self
                    .named
                    .iter()
                    .filter(|c| c.solid == i)
                    .flat_map(|c| &c.skins)
                    .copied()
                    .collect();
                let member = &self.solids[i];
                let Some(skins) = member.health.skins.as_ref().filter(|_| !gone.is_empty()) else {
                    own.push(i);
                    continue;
                };
                let left: Vec<usize> = (0..skins.all.len()).filter(|k| !gone.contains(k)).collect();
                if let Some(rest) = solid_from(&skins.corners(&member.solid.mesh, &left)) {
                    own.push(self.solids.len());
                    self.solids.push(Member::new(rest, member.up));
                }
            }
            if !own.is_empty() {
                units.push(Unit {
                    name: u.name,
                    solids: own,
                });
            }
        }
        self.units = units;
    }
}

/// A part of one mesh, which prints as it lies in its file
fn alone(name: String, corners: Vec<[Point; 3]>) -> Listed {
    Listed {
        bodies: vec![(name.clone(), corners)],
        name,
        up: axis(2),
    }
}

fn load(path: &Path, limits: &Limits) -> Result<Vec<Listed>, ReadError> {
    let mut left = *limits;
    let io = |source| ReadError::Io {
        path: path.to_owned(),
        source,
    };
    if !metadata(path).map_err(io)?.is_dir() {
        return load_file(path, &mut left);
    }
    if let Some(all) = Listed::read_all(path, limits)? {
        return Ok(all);
    }
    let mut names = Vec::new();
    for entry in read_dir(path).map_err(io)? {
        names.push(entry.map_err(io)?.file_name());
    }
    let of_kind = |ending: &str| {
        let mut own: Vec<_> = names
            .iter()
            .filter(|n| has_ending(&n.to_string_lossy(), ending))
            .collect();
        own.sort();
        (!own.is_empty()).then_some(own)
    };
    let own = of_kind(".stl")
        .or_else(|| of_kind(".3mf"))
        .ok_or_else(|| ReadError::EmptyFolder(path.to_owned()))?;
    let all: Result<Vec<Vec<Listed>>, ReadError> = own
        .into_iter()
        .map(|n| load_file(&path.join(n), &mut left))
        .collect();
    Ok(all?.into_iter().flatten().collect())
}

/// The parts of one file. What it takes of the limit is gone for the next one
fn load_file(path: &Path, left: &mut Limits) -> Result<Vec<Listed>, ReadError> {
    let data = bytes(path, left)?;
    let name = file_name(path);
    let stem = stem(&name).to_owned();
    let out = if has_ending(&name, ".3mf") {
        // each placed mesh is a part. An object with several of them has a name for all
        placements(&data, left)?
            .into_iter()
            .map(|p| {
                alone(
                    if p.name.is_empty() {
                        stem.clone()
                    } else {
                        p.name
                    },
                    p.corners,
                )
            })
            .collect()
    } else {
        vec![alone(stem, corners_of(&data, &name, left)?)]
    };
    let taken: usize = out
        .iter()
        .flat_map(|l| &l.bodies)
        .map(|(_, corners)| corners.len())
        .sum();
    left.triangles = left.triangles.saturating_sub(taken);
    Ok(out)
}
