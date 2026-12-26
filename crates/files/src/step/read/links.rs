//! The lists of shapes in a file, and how they belong together

use std::collections::HashMap;

use super::book::{Book, Id};
use crate::error::ImportError;

/// Two lists of shapes that belong together
#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    pub(super) id: Id,
    pub(super) from: Id,
    pub(super) to: Id,
    /// What puts the first, a part, at a place inside of the second. Without it both are lists of
    /// the same part
    pub(super) way: Option<Id>,
}

/// The records with several words, by each of these words
pub(super) struct Joined<'b>(HashMap<&'b str, Vec<Id>>);

impl<'b> Joined<'b> {
    pub(super) fn of(book: &'b Book<'_>) -> Result<Self, ImportError> {
        let mut out: HashMap<_, Vec<_>> = HashMap::new();
        for &id in book.joined() {
            for r in book.records(id)? {
                out.entry(r.word()).or_default().push(id);
            }
        }
        Ok(Self(out))
    }

    fn all(&self, word: &str) -> &[Id] {
        self.0.get(word).map_or(&[], Vec::as_slice)
    }
}

/// The records that are solid bodies
pub(super) const BODIES: [&str; 3] = ["MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS", "FACETED_BREP"];

/// A model of nothing but surfaces, where each closed one stands for a body
pub(super) const SURFACES: &str = "SHELL_BASED_SURFACE_MODEL";

pub(super) fn is_body(word: &str) -> bool {
    BODIES.contains(&word)
}

/// Whether a word means a list of shapes
fn is_list(word: &str) -> bool {
    word.ends_with("SHAPE_REPRESENTATION") && !word.starts_with("CONTEXT")
}

impl Book<'_> {
    /// All lists of shapes, by their numbers in the file
    pub(super) fn lists(&self, joined: &Joined<'_>) -> Result<Vec<Id>, ImportError> {
        let mut lists: Vec<Id> = self
            .words()
            .filter(|w| is_list(w))
            .flat_map(|w| self.all(w))
            .copied()
            .collect();
        let several = joined.0.iter().filter(|(w, _)| is_list(w));
        lists.extend(several.flat_map(|(_, ids)| ids));
        // most of these hold a volume or a note
        let holds_body = |id: &&Id| {
            let items = self.record(**id).and_then(|r| r.ids(1));
            items.is_ok_and(|items| items.iter().any(|&i| is_body(self.word(i))))
        };
        lists.extend(self.all("REPRESENTATION").iter().filter(holds_body));
        for &map in self.all("REPRESENTATION_MAP") {
            lists.push(self.record(map)?.id(1)?);
        }
        lists.sort_unstable();
        lists.dedup();
        Ok(lists)
    }

    /// The links between lists of shapes, which a program may write as one word or as several in
    /// brackets
    pub(super) fn links(&self, joined: &Joined<'_>) -> Result<Vec<Link>, ImportError> {
        const PLAIN: &str = "REPRESENTATION_RELATIONSHIP";
        const PLACED: &str = "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION";
        let mut out = Vec::new();
        for word in ["SHAPE_REPRESENTATION_RELATIONSHIP", PLAIN, PLACED] {
            for &id in self.all(word) {
                let r = self.record(id)?;
                let way = (word == PLACED).then(|| r.id(4)).transpose()?;
                let (from, to) = (r.id(2)?, r.id(3)?);
                out.push(Link { id, from, to, way });
            }
        }
        for &id in joined.all(PLAIN) {
            let words = self.records(id)?;
            let mut placed = words.iter().rev().filter(|r| r.word() == PLACED);
            let way = placed.next().map(|r| r.id(0)).transpose()?;
            let r = self.part(id, PLAIN)?;
            let (from, to) = (r.id(2)?, r.id(3)?);
            out.push(Link { id, from, to, way });
        }
        Ok(out)
    }
}
