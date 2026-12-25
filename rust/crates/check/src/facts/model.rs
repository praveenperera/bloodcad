//! All parts of a file or a folder, where they belong when they are together

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::asked::Subject;
use super::found::Found;
use super::shape::Shape;
use super::skins::Skins;
use crate::mesh::Mesh;
use crate::overlap::{Owner, Solid};
use crate::point::Point;
use crate::read::{Limits, Listed, ReadError, alone, load};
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
    pub(super) pressed: Pressed,
}

/// Which solids share material where they are. Most lines ask about the same pairs, and it is looked at once
#[derive(Default)]
pub(super) struct Pressed(Mutex<FxHashMap<[usize; 2], bool>>);

impl Pressed {
    pub(super) fn of(&self, a: usize, b: usize, ask: impl FnOnce() -> bool) -> bool {
        let pair = [a.min(b), a.max(b)];
        let known = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let found = known().get(&pair).copied();
        found.unwrap_or_else(|| {
            let is_pressed = ask();
            known().insert(pair, is_pressed);
            is_pressed
        })
    }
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
            pressed: Pressed::default(),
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
