//! Trees of named parts, each with its place

mod clearance;
mod print;

use std::fmt;
use std::sync::Arc;

use crate::error::ShapeError;
use crate::placement::Placement;
use crate::solid::Solid;

pub use clearance::{ClearanceError, PartFit};
pub use print::PrintPart;

/// A change that would break an assembly
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssemblyError {
    /// A name needs 1 to 64 lowercase letters, digits and single dashes, and starts with a letter
    BadName {
        /// The name as it was given
        name: String,
    },
    /// Names are unique in a tree, because mates, files and slicers find parts by name
    DuplicateName {
        /// The name that is taken
        name: String,
    },
    /// The tree has no node with this name, or the node has no such child
    NoSuchNode {
        /// The name that was looked for
        name: String,
    },
}

impl fmt::Display for AssemblyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadName { name } => write!(
                f,
                "\"{name}\" is no name: use 1 to 64 lowercase letters, digits and single dashes, with a letter first"
            ),
            Self::DuplicateName { name } => write!(f, "two parts have the name {name}"),
            Self::NoSuchNode { name } => write!(f, "no part has the name {name}"),
        }
    }
}

impl std::error::Error for AssemblyError {}

/// A named part or group of parts, with everything under it
///
/// Every name in the tree is unique. The functions that start with `with_` give the same tree with
/// one thing more
#[derive(Clone, Debug)]
pub struct Assembly {
    name: String,
    shape: Option<Arc<Solid>>,
    placement: Placement,
    on_plate: Placement,
    notes: Vec<(String, String)>,
    is_rigid: bool,
    children: Vec<Self>,
}

/// A node of a tree on a walk through it
#[derive(Clone, Copy, Debug)]
pub struct Visited<'a> {
    /// The node, with everything under it
    pub node: &'a Assembly,
    /// How many nodes are above it
    pub depth: usize,
    /// Its place in the frame around the tree, which applies its own placement and then those of
    /// all nodes above it
    pub world: Placement,
    /// The name of the topmost rigid node among it and all nodes above it. Everything with the same one
    /// moves as one body
    pub rigid: Option<&'a str>,
}

/// A named solid in its place
#[derive(Clone, Debug)]
pub struct PlacedPart {
    /// The name of its node
    pub name: String,
    /// The solid where it sits in the finished object
    pub solid: Solid,
}

/// The longest name of a node
const MOST_LETTERS: usize = 64;

fn is_name(name: &str) -> bool {
    let has_known_letters = name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    has_known_letters
        && name.len() <= MOST_LETTERS
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && !name.ends_with('-')
        && !name.contains("--")
}

impl Assembly {
    /// A group without a shape, placed where its parent is
    pub fn new(name: &str) -> Result<Self, AssemblyError> {
        let name = name.to_owned();
        if !is_name(&name) {
            return Err(AssemblyError::BadName { name });
        }
        Ok(Self {
            name,
            shape: None,
            placement: Placement::STILL,
            on_plate: Placement::STILL,
            notes: Vec::new(),
            is_rigid: false,
            children: Vec::new(),
        })
    }

    /// Sets the solid of the part
    #[must_use]
    pub fn with_shape(self, shape: impl Into<Arc<Solid>>) -> Self {
        Self {
            shape: Some(shape.into()),
            ..self
        }
    }

    /// Sets where the node sits in its parent, once everything is put together
    #[must_use]
    pub fn with_placement(self, placement: Placement) -> Self {
        Self { placement, ..self }
    }

    /// Sets where the part lies while it prints. x = y = 0 is the middle of the bed
    ///
    /// Only the turn and the sideways move count, because [`Assembly::print_parts`] lets the part
    /// down onto the bed
    #[must_use]
    pub fn with_print_placement(self, on_plate: Placement) -> Self {
        Self { on_plate, ..self }
    }

    /// Adds or replaces one note about the node
    #[must_use]
    pub fn with_note(mut self, key: &str, value: &str) -> Self {
        match self.notes.iter_mut().find(|(k, _)| k == key) {
            Some((_, old)) => value.clone_into(old),
            None => self.notes.push((key.to_owned(), value.to_owned())),
        }
        self
    }

    /// Binds the node and everything under it together, so that mates move all of it as one body
    #[must_use]
    pub fn with_rigid(self) -> Self {
        Self {
            is_rigid: true,
            ..self
        }
    }

    /// Adds a child and everything under it
    pub fn with_child(mut self, child: Self) -> Result<Self, AssemblyError> {
        let taken = child.walk().find(|v| self.find(&v.node.name).is_some());
        if let Some(Visited { node, .. }) = taken {
            return Err(AssemblyError::DuplicateName {
                name: node.name.clone(),
            });
        }
        self.children.push(child);
        Ok(self)
    }

    /// Removes a direct child and everything under it
    pub fn without_child(mut self, name: &str) -> Result<Self, AssemblyError> {
        let at = self
            .children
            .iter()
            .position(|c| c.name == name)
            .ok_or_else(|| AssemblyError::NoSuchNode {
                name: name.to_owned(),
            })?;
        self.children.remove(at);
        Ok(self)
    }

    /// The node with this name, anywhere in the tree
    pub fn find(&self, name: &str) -> Option<&Self> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }

    /// Its name
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The solid, unless the node is only a group
    pub fn shape(&self) -> Option<&Arc<Solid>> {
        self.shape.as_ref()
    }

    /// Where the node sits in its parent
    pub fn placement(&self) -> Placement {
        self.placement
    }

    /// Whether everything under it keeps its place in it
    pub fn is_rigid(&self) -> bool {
        self.is_rigid
    }

    /// Where the part lies while it prints
    pub fn print_placement(&self) -> Placement {
        self.on_plate
    }

    /// The nodes right under this one, in the order they were added
    pub fn children(&self) -> &[Self] {
        &self.children
    }

    /// One note about the node
    pub fn note(&self, key: &str) -> Option<&str> {
        self.notes().find_map(|(k, v)| (k == key).then_some(v))
    }

    /// The notes with their keys, in the order they were added
    pub fn notes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.notes.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Every node with its depth and its place, parents first
    pub fn walk(&self) -> impl Iterator<Item = Visited<'_>> {
        let mut ahead = vec![Visited {
            node: self,
            depth: 0,
            world: self.placement,
            rigid: self.rigid_name(),
        }];
        std::iter::from_fn(move || {
            let here = ahead.pop()?;
            ahead.extend(here.node.children.iter().rev().map(|node| Visited {
                node,
                depth: here.depth + 1,
                world: node.placement.then(here.world),
                rigid: here.rigid.or(node.rigid_name()),
            }));
            Some(here)
        })
    }

    /// Every solid where it sits in the finished object, parents first
    pub fn placed_parts(&self) -> Result<Vec<PlacedPart>, ShapeError> {
        self.walk()
            .filter_map(|v| Some((v, v.node.shape.as_ref()?)))
            .map(|(v, shape)| {
                Ok(PlacedPart {
                    name: v.node.name.clone(),
                    solid: shape.moved(v.world.map())?,
                })
            })
            .collect()
    }

    fn rigid_name(&self) -> Option<&str> {
        self.is_rigid.then_some(&*self.name)
    }

    pub(crate) fn children_mut(&mut self) -> &mut [Self] {
        &mut self.children
    }

    pub(crate) fn place(&mut self, placement: Placement) {
        self.placement = placement;
    }
}

#[cfg(test)]
mod tests;
