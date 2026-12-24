//! Every body of a file with its names and its places

use std::collections::{HashMap, HashSet};

use bloodcad_kernel::Placement;

use super::book::{Book, Id};
use super::fault::StepFault;
use super::groups::Groups;
use super::links::{BODIES, is_body};
use super::units::Units;
use crate::error::{
    ImportError,
    ImportErrorKind::{Cycle, TooDeep, TooMany},
};

/// Most groups inside each other
const MOST_DEEP: usize = 64;
/// Most places of all groups together
const MOST_VISITS: usize = 100_000;
/// Most places of all bodies together, as a group can hold any number of them
const MOST_PLACES: usize = 1_000_000;

/// The items of a list that are no shape, or that stand for one that comes elsewhere
const QUIET: [&str; 4] = [
    "AXIS2_PLACEMENT_3D",
    "MAPPED_ITEM",
    "STYLED_ITEM",
    "CARTESIAN_POINT",
];

/// The record of a body
#[derive(Debug)]
pub(super) struct Leaf {
    pub(super) id: Id,
    pub(super) name: String,
    pub(super) places: Vec<Placement>,
    /// Without them nobody knows how large the body is
    pub(super) units: Option<Units>,
    pub(super) fault: Option<StepFault>,
    /// The surface model that this is one of several shells of
    pub(super) model: Option<Id>,
    /// Its only place is that of a list which nobody uses, so any place in an assembly counts more
    is_bare: bool,
}

/// A body as a list of shapes names it
#[derive(Debug)]
struct Body {
    id: Id,
    units: Option<Units>,
    model: Option<Id>,
    fault: Option<StepFault>,
}

impl Body {
    fn solid(id: Id, units: Option<Units>) -> Self {
        Self {
            id,
            units,
            model: None,
            fault: None,
        }
    }
}

/// Whether a program wrote this name because nobody gave one
fn is_no_name(name: &str) -> bool {
    name.starts_with("=>[")
        || name.starts_with("NAUO")
        || matches!(
            name,
            "" | "SOLID" | "COMPOUND" | "COMPSOLID" | "SHELL" | "NONE"
        )
}

/// A name, or nothing for one that nobody gave
fn given(name: &str) -> &str {
    if is_no_name(name) { "" } else { name }
}

/// A word of the format as people say it, such as `geometric curve set`
pub(super) fn plain_word(word: &str) -> Box<str> {
    if word.is_empty() {
        return "unknown shape".into();
    }
    word.replace('_', " ").to_ascii_lowercase().into()
}

/// A group on the way down through the assembly
#[derive(Clone, Copy)]
struct Step<'g> {
    group: usize,
    /// The name of its place in the assembly
    name: &'g str,
    /// The closest name above it
    around: &'g str,
    /// None when the file stretches or mirrors it there
    place: Option<Placement>,
}

/// Goes down through the groups and collects bodies with their places
struct Walk<'b> {
    book: &'b Book<'b>,
    groups: &'b Groups,
    /// The bodies of each group
    bodies: Vec<Vec<Body>>,
    leaves: Vec<Leaf>,
    /// Which leaf a record has
    found: HashMap<Id, usize>,
    /// The groups that the present one is in
    open: Vec<usize>,
    visits: usize,
    places: usize,
    /// The groups that were visited
    seen: Vec<bool>,
}

impl Book<'_> {
    /// The bodies that the file places, and those that it only holds, in the order of the assembly
    pub(super) fn leaves(&self) -> Result<Vec<Leaf>, ImportError> {
        let groups = Groups::of(self)?;
        let bodies = groups.all.iter().map(|g| self.bodies(&g.items, &groups));
        let mut walk = Walk {
            book: self,
            bodies: bodies.collect::<Result<_, _>>()?,
            leaves: Vec::new(),
            found: HashMap::new(),
            open: Vec::new(),
            visits: 0,
            places: 0,
            seen: vec![false; groups.all.len()],
            groups: &groups,
        };
        let tops = groups.all.iter().enumerate().filter(|(_, g)| !g.is_below);
        for (group, _) in tops {
            walk.visit(Step {
                group,
                name: "",
                around: "",
                place: Some(Placement::STILL),
            })?;
        }
        // groups that only hold each other have no place
        if !walk.seen.iter().all(|&seen| seen) {
            return Err(Cycle.into());
        }
        // a body in no list is there all the same, in the units that all lists agree on
        for &id in BODIES.iter().flat_map(|word| self.all(word)) {
            if !walk.found.contains_key(&id) {
                let body = Body::solid(id, groups.common);
                walk.leaf(&body, || self.label(id), Some(Placement::STILL))?;
            }
        }
        let mut leaves = walk.leaves;
        number_names(&mut leaves);
        Ok(leaves)
    }

    /// The bodies among the items of a group, and those things that a person may take for one
    fn bodies(&self, items: &[Id], groups: &Groups) -> Result<Vec<Body>, ImportError> {
        let mut out = Vec::new();
        for &item in items {
            let units = groups.units_of.get(&item).copied();
            match self.word(item) {
                word if is_body(word) => out.push(Body::solid(item, units)),
                // some programs write a closed body as nothing but its surface
                "SHELL_BASED_SURFACE_MODEL" => {
                    let shells = self.record(item)?.ids(1)?;
                    let model = (shells.len() > 1).then_some(item);
                    out.extend(shells.iter().map(|&id| Body {
                        id,
                        units,
                        model,
                        fault: (self.word(id) != "CLOSED_SHELL").then(|| StepFault::Loose {
                            kind: "surfaces".into(),
                        }),
                    }));
                }
                word if QUIET.contains(&word) => {}
                word => out.push(Body {
                    fault: Some(StepFault::Loose {
                        kind: plain_word(word),
                    }),
                    ..Body::solid(item, units)
                }),
            }
        }
        Ok(out)
    }

    /// The name that a record gives itself
    fn label(&self, id: Id) -> String {
        let name = self.record(id).map(|r| r.name(0)).unwrap_or_default();
        given(&name).to_owned()
    }
}

impl<'b> Walk<'b> {
    fn visit(&mut self, step: Step<'b>) -> Result<(), ImportError> {
        if self.open.contains(&step.group) {
            return Err(Cycle.into());
        }
        if self.open.len() >= MOST_DEEP {
            return Err(TooDeep { most: MOST_DEEP }.into());
        }
        self.open.push(step.group);
        self.seen[step.group] = true;
        let group = &self.groups.all[step.group];
        // Open CASCADE calls a part SOLID when only what is around it has a name
        let own = match given(&group.name) {
            "" => given(step.name),
            name => name,
        };
        let home = if own.is_empty() { step.around } else { own };
        let bodies = std::mem::take(&mut self.bodies[step.group]);
        for (i, body) in bodies.iter().enumerate() {
            let is_alone = bodies.len() == 1;
            let book = self.book;
            let name = || match (book.label(body.id), own) {
                (inner, "") if !inner.is_empty() => inner,
                _ if is_alone => home.to_owned(),
                (inner, _) if inner.is_empty() || inner == own => match home {
                    "" => String::new(),
                    home => format!("{home} {}", i + 1),
                },
                (inner, own) => format!("{own}/{inner}"),
            };
            self.leaf(body, name, step.place)?;
        }
        self.bodies[step.group] = bodies;
        for below in &group.below {
            self.visits += 1;
            if self.visits > MOST_VISITS {
                return Err(TooMany { most: MOST_VISITS }.into());
            }
            let ways = below.place.zip(step.place);
            self.visit(Step {
                group: below.group,
                name: &below.name,
                around: home,
                place: ways.map(|(first, next)| first.then(next)),
            })?;
        }
        self.open.pop();
        Ok(())
    }

    /// Notes a body at a place. Only its first place asks for its name
    fn leaf(
        &mut self,
        body: &Body,
        name: impl FnOnce() -> String,
        place: Option<Placement>,
    ) -> Result<(), ImportError> {
        // a list that nobody uses says nothing about the place
        let is_bare = self.open.len() < 2;
        let leaf = if let Some(&at) = self.found.get(&body.id) {
            let leaf = &mut self.leaves[at];
            if is_bare {
                return Ok(());
            }
            if leaf.is_bare {
                leaf.is_bare = false;
                leaf.name = name();
                leaf.places.clear();
            }
            leaf
        } else {
            self.found.insert(body.id, self.leaves.len());
            self.leaves.push(Leaf {
                id: body.id,
                name: name(),
                places: Vec::new(),
                units: body.units,
                fault: body.fault.clone(),
                model: body.model,
                is_bare,
            });
            let last = self.leaves.len() - 1;
            &mut self.leaves[last]
        };
        self.places += 1;
        if self.places > MOST_PLACES {
            return Err(TooMany { most: MOST_PLACES }.into());
        }
        match place {
            Some(place) => leaf.places.push(place),
            None => {
                leaf.fault.get_or_insert(StepFault::BadPlace);
            }
        }
        Ok(())
    }
}

/// Makes every name of a body the only one of its kind
fn number_names(leaves: &mut [Leaf]) {
    let mut used = HashSet::new();
    // the last number behind each name, so that a thousand screws take a thousand looks
    let mut last: HashMap<String, usize> = HashMap::new();
    for leaf in leaves {
        if leaf.name.is_empty() {
            leaf.name.push_str("body");
        }
        let n = last.entry(leaf.name.clone()).or_insert(1);
        let mut shown = leaf.name.clone();
        while used.contains(&shown) {
            *n += 1;
            shown = format!("{} {n}", leaf.name);
        }
        used.insert(shown.clone());
        leaf.name = shown;
    }
}
