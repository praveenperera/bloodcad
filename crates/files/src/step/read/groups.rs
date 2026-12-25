//! The parts of a file and the places that they have in each other

use std::collections::{HashMap, HashSet};

use feruscad_kernel::Placement;

use super::book::{Book, Id};
use super::links::{Joined, Link};
use super::units::Units;
use crate::error::{
    ImportError,
    ImportErrorKind::{Cycle, Missing, Unsupported},
};

/// The shapes that the file places as one, such as those of a part. It may name them in several
/// lists
#[derive(Debug, Default)]
pub(super) struct Group {
    pub(super) items: Vec<Id>,
    pub(super) name: String,
    pub(super) below: Vec<Below>,
    /// It lies in another group
    pub(super) is_below: bool,
}

/// Another group inside of a group
#[derive(Debug)]
pub(super) struct Below {
    pub(super) group: usize,
    pub(super) name: String,
    /// None when the file stretches or mirrors it there
    pub(super) place: Option<Placement>,
}

/// All groups of a file
#[derive(Debug)]
pub(super) struct Groups {
    pub(super) all: Vec<Group>,
    /// The units of each shape in a list, as the lists of one group may differ in them
    pub(super) units_of: HashMap<Id, Units>,
    /// What all lists count in, unless they differ
    pub(super) common: Option<Units>,
}

/// A list of shapes
#[derive(Clone, Copy)]
struct List {
    group: usize,
    /// None is right for a list that holds nothing but a note
    units: Option<Units>,
}

/// What the file says about a placed part besides its place
struct Use {
    name: String,
    part: Id,
}

/// The smallest list that hangs together with a list
fn root_of(same: &mut [usize], mut i: usize) -> usize {
    while same[i] != i {
        // each look makes the next way shorter
        same[i] = same[same[i]];
        i = same[i];
    }
    i
}

/// The group of each list, where the lists with a link and no place are one
fn group_numbers(lists: &[Id], links: &[Link]) -> Vec<usize> {
    let mut same: Vec<usize> = (0..lists.len()).collect();
    for link in links.iter().filter(|l| l.way.is_none()) {
        let ends = [link.from, link.to].map(|id| lists.binary_search(&id));
        if let [Ok(i), Ok(j)] = ends {
            let (x, y) = (root_of(&mut same, i), root_of(&mut same, j));
            same[x.max(y)] = x.min(y);
        }
    }
    // a root comes before all lists that hang together with it
    let mut count = 0;
    let mut numbers = Vec::with_capacity(lists.len());
    for i in 0..lists.len() {
        let root = root_of(&mut same, i);
        numbers.push(if root == i { count } else { numbers[root] });
        count += usize::from(root == i);
    }
    numbers
}

/// Collects the groups of a file
struct Maker<'b> {
    book: &'b Book<'b>,
    lists: HashMap<Id, List>,
    groups: Groups,
}

impl Groups {
    pub(super) fn of(book: &Book<'_>) -> Result<Self, ImportError> {
        let joined = Joined::of(book)?;
        let ids = book.lists(&joined)?;
        let links = book.links(&joined)?;
        let numbers = group_numbers(&ids, &links);
        let count = numbers.iter().max().map_or(0, |last| last + 1);
        let mut maker = Maker {
            book,
            lists: HashMap::new(),
            groups: Self {
                all: (0..count).map(|_| Group::default()).collect(),
                units_of: HashMap::new(),
                common: None,
            },
        };
        maker.fill(&ids, &numbers)?;
        maker.place_links(&links)?;
        maker.place_maps()?;
        Ok(maker.groups)
    }
}

impl Maker<'_> {
    /// Puts the shapes of each list into its group
    fn fill(&mut self, ids: &[Id], numbers: &[usize]) -> Result<(), ImportError> {
        let mut known: HashMap<Id, Option<Units>> = HashMap::new();
        let mut seen = HashSet::new();
        for (&id, &group) in ids.iter().zip(numbers) {
            let list = self.book.part(id, "REPRESENTATION")?;
            let context = list.id(2)?;
            let units = match known.get(&context) {
                Some(units) => *units,
                None => *known
                    .entry(context)
                    .insert_entry(self.book.units(context)?)
                    .get(),
            };
            self.lists.insert(id, List { group, units });
            for item in list.ids(1)? {
                if seen.insert((group, item)) {
                    self.groups.all[group].items.push(item);
                }
                if let Some(units) = units {
                    self.groups.units_of.insert(item, units);
                }
            }
        }
        let mut told = ids.iter().filter_map(|id| self.lists[id].units);
        let first = told.next();
        self.groups.common = first.filter(|&first| told.all(|units| units == first));
        Ok(())
    }

    /// Names the groups that are parts, and gives the part of each
    fn name_parts(&mut self) -> Result<HashMap<usize, Id>, ImportError> {
        let mut parts = HashMap::new();
        for &id in self.book.all("SHAPE_DEFINITION_REPRESENTATION") {
            let r = self.book.record(id)?;
            let Some(&List { group, .. }) = self.lists.get(&r.id(1)?) else {
                continue;
            };
            let about = self.book.record(r.id(0)?)?;
            if about.word() != "PRODUCT_DEFINITION_SHAPE" {
                continue;
            }
            let part = about.id(2)?;
            if self.book.word(part) == "PRODUCT_DEFINITION" {
                parts.insert(group, part);
                self.groups.all[group].name = self.part_name(part)?;
            }
        }
        Ok(parts)
    }

    /// The name of the product behind a definition
    fn part_name(&self, definition: Id) -> Result<String, ImportError> {
        let version = self.book.record(definition)?.id(2)?;
        let product = self.book.record(self.book.record(version)?.id(2)?)?;
        let name = match product.name(1) {
            name if name.is_empty() => product.name(0),
            name => name,
        };
        // what a well known writer puts there when nobody named the part
        let is_made_up = name.starts_with("Open CASCADE STEP translator");
        Ok(if is_made_up { String::new() } else { name })
    }

    /// The uses of parts, by the link that places them
    fn uses(&self) -> Result<HashMap<Id, Use>, ImportError> {
        let mut out = HashMap::new();
        for &id in self.book.all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
            let r = self.book.record(id)?;
            let used = self.book.record(r.id(1)?)?.id(2)?;
            if self.book.word(used) != "NEXT_ASSEMBLY_USAGE_OCCURRENCE" {
                continue;
            }
            let used = self.book.record(used)?;
            let (name, part) = (used.name(1), used.id(4)?);
            out.insert(r.id(0)?, Use { name, part });
        }
        Ok(out)
    }

    fn units_in(&self, id: Id) -> Result<Units, ImportError> {
        self.lists[&id].units.ok_or_else(|| self.book.no_unit(id))
    }

    /// Where a frame is, which counts in the units of the list that it stands in
    fn frame_in(&self, frame: Id, list: Id) -> Result<Placement, ImportError> {
        let units = match self.groups.units_of.get(&frame) {
            Some(&units) => units,
            None => self.units_in(list)?,
        };
        self.book.placement(frame, units)
    }

    fn put(&mut self, outer: usize, below: Below) {
        self.groups.all[below.group].is_below = true;
        self.groups.all[outer].below.push(below);
    }

    /// Puts parts into each other that a link places
    fn place_links(&mut self, links: &[Link]) -> Result<(), ImportError> {
        let parts = self.name_parts()?;
        let mut uses = self.uses()?;
        for link in links {
            let Some(way) = link.way else { continue };
            let about = uses.remove(&link.id);
            let ends = [link.from, link.to].map(|id| self.lists.get(&id));
            let [Some(low), Some(high)] = ends.map(|l| l.map(|l| l.group)) else {
                // a part whose place gets lost would lie somewhere else without a word
                if about.is_some() {
                    return Err(self.book.fault(link.id, Unsupported));
                }
                continue;
            };
            // mostly the part comes first and the assembly second, but some programs do it the
            // other way round
            let turned = about.as_ref().is_some_and(|u| {
                parts.get(&high) == Some(&u.part) && parts.get(&low) != Some(&u.part)
            });
            let place = self.link_place(link, way, turned)?;
            let (inner, outer) = if turned { (high, low) } else { (low, high) };
            if inner == outer {
                return Err(self.book.fault(link.id, Cycle));
            }
            let below = Below {
                group: inner,
                name: about.map_or_else(String::new, |u| u.name),
                place,
            };
            self.put(outer, below);
        }
        Ok(())
    }

    fn link_place(
        &self,
        link: &Link,
        way: Id,
        turned: bool,
    ) -> Result<Option<Placement>, ImportError> {
        let r = self.book.record(way)?;
        Ok(match r.word() {
            "CARTESIAN_TRANSFORMATION_OPERATOR_3D" => {
                let place = self.book.operator(&r, self.units_in(link.to)?)?;
                place.map(|p| if turned { p.inverse() } else { p })
            }
            "ITEM_DEFINED_TRANSFORMATION" => {
                let from = self.frame_in(r.id(2)?, link.from)?;
                let to = self.frame_in(r.id(3)?, link.to)?;
                let (first, last) = if turned { (to, from) } else { (from, to) };
                Some(first.inverse().then(last))
            }
            _ => None,
        })
    }

    /// Puts lists into each other that an item names as a map
    fn place_maps(&mut self) -> Result<(), ImportError> {
        for outer in 0..self.groups.all.len() {
            let maps: Vec<Id> = self.groups.all[outer]
                .items
                .iter()
                .copied()
                .filter(|&item| self.book.word(item) == "MAPPED_ITEM")
                .collect();
            for item in maps {
                let below = self.map(item)?;
                if below.group == outer {
                    return Err(self.book.fault(item, Cycle));
                }
                self.put(outer, below);
            }
        }
        Ok(())
    }

    fn map(&self, item: Id) -> Result<Below, ImportError> {
        let r = self.book.record(item)?;
        let source = self.book.record(r.id(1)?)?;
        let list = source.id(1)?;
        let group = self
            .lists
            .get(&list)
            .ok_or_else(|| source.fault(Missing))?
            .group;
        let (from, to) = (source.id(0)?, r.id(2)?);
        let of_item = || {
            let units = self.groups.units_of.get(&item).copied();
            units.ok_or_else(|| self.book.no_unit(item))
        };
        let there = match self.book.word(to) {
            "AXIS2_PLACEMENT_3D" => {
                let units = match self.groups.units_of.get(&to) {
                    Some(&units) => units,
                    None => of_item()?,
                };
                Some(self.book.placement(to, units)?)
            }
            "CARTESIAN_TRANSFORMATION_OPERATOR_3D" => {
                self.book.operator(&self.book.record(to)?, of_item()?)?
            }
            _ => None,
        };
        let place = match there {
            Some(there) if self.book.word(from) == "AXIS2_PLACEMENT_3D" => {
                Some(self.frame_in(from, list)?.inverse().then(there))
            }
            _ => None,
        };
        Ok(Below {
            group,
            name: r.name(0),
            place,
        })
    }
}
