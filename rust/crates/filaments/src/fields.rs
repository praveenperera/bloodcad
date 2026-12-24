//! JSON that somebody wrote by hand, read so strictly that no slip of the pen becomes a number
//!
//! A field that is missing, unknown or there twice is an error that names its place. What a source does not say is
//! written as `"not said"`, so nobody can leave it out by accident

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;

use bloodcad_strength::Known;
use serde::Deserialize;
use serde::de::{Deserializer, Error, MapAccess, SeqAccess, Visitor};

use crate::catalog::DataError;

/// How a file says that its source says nothing
pub(crate) const NOT_SAID: &str = "not said";

/// A value of JSON. Unlike `serde_json::Value` it refuses a name that is there twice
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    Number(f64),
    Text(String),
    List(Vec<Self>),
    Fields(Vec<(String, Self)>),
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Node;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number, a text, a list or fields")
            }

            fn visit_f64<E: Error>(self, number: f64) -> Result<Node, E> {
                Ok(Node::Number(number))
            }

            fn visit_u64<E: Error>(self, number: u64) -> Result<Node, E> {
                // counts of cycles are far below what an f64 holds exactly
                Ok(Node::Number(number as f64))
            }

            fn visit_i64<E: Error>(self, number: i64) -> Result<Node, E> {
                Ok(Node::Number(number as f64))
            }

            fn visit_str<E: Error>(self, text: &str) -> Result<Node, E> {
                Ok(Node::Text(text.into()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Node, A::Error> {
                let mut all = Vec::new();
                while let Some(node) = list.next_element()? {
                    all.push(node);
                }
                Ok(Node::List(all))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
                let mut all: Vec<(String, Node)> = Vec::new();
                while let Some((name, node)) = map.next_entry::<String, _>()? {
                    if all.iter().any(|(other, _)| *other == name) {
                        return Err(A::Error::custom(format!("\"{name}\" is there twice")));
                    }
                    all.push((name, node));
                }
                Ok(Node::Fields(all))
            }
        }
        from.deserialize_any(Any)
    }
}

/// Fields of one thing, each of which has to be asked for
pub(crate) struct Fields<'a> {
    /// The file, the record and the field that holds these
    place: String,
    all: Vec<(&'a str, &'a Node)>,
    asked: RefCell<BTreeSet<String>>,
}

impl<'a> Fields<'a> {
    pub(crate) fn of(place: String, node: &'a Node) -> Result<Self, DataError> {
        let Node::Fields(all) = node else {
            return Err(DataError::at(place, &"it has to be fields in { }"));
        };
        Ok(Self {
            place,
            all: all
                .iter()
                .map(|(name, node)| (name.as_str(), node))
                .collect(),
            asked: RefCell::default(),
        })
    }

    pub(crate) fn place(&self) -> &str {
        &self.place
    }

    /// Together with fields that several things share. One that is in both is an error
    pub(crate) fn with(mut self, shared: &Fields<'a>) -> Result<Self, DataError> {
        for (name, node) in &shared.all {
            if self.all.iter().any(|(own, _)| own == name) {
                return Err(self.bad(name, "it is in \"shared\" too"));
            }
            self.all.push((name, node));
        }
        Ok(self)
    }

    pub(crate) fn bad(&self, field: &str, what: impl fmt::Display) -> DataError {
        DataError::at(format!("{}, {field}", self.place), &what)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.all.iter().any(|(own, _)| *own == name)
    }

    pub(crate) fn node(&self, name: &str) -> Result<&'a Node, DataError> {
        self.asked.borrow_mut().insert(name.into());
        let found = self.all.iter().find(|(own, _)| *own == name);
        found.map(|(_, node)| *node).ok_or_else(|| {
            self.bad(
                name,
                format!("it is missing. Write \"{NOT_SAID}\" if the source does not say it"),
            )
        })
    }

    pub(crate) fn fields(&self, name: &str) -> Result<Self, DataError> {
        Self::of(format!("{}, {name}", self.place), self.node(name)?)
    }

    /// A text that says something
    pub(crate) fn text(&self, name: &str) -> Result<&'a str, DataError> {
        match self.node(name)? {
            Node::Text(text) if text == NOT_SAID => Err(self.bad(name, "it has to be known")),
            Node::Text(text) if !text.trim().is_empty() => Ok(text),
            Node::Text(_) => Err(self.bad(name, "it is empty")),
            _ => Err(self.bad(name, "it has to be a text")),
        }
    }

    /// A finite number
    pub(crate) fn number(&self, name: &str) -> Result<f64, DataError> {
        match self.node(name)? {
            Node::Number(number) if number.is_finite() => Ok(*number),
            _ => Err(self.bad(name, "it has to be a number")),
        }
    }

    pub(crate) fn above_zero(&self, name: &str) -> Result<f64, DataError> {
        let number = self.number(name)?;
        match number > 0.0 {
            true => Ok(number),
            false => Err(self.bad(name, format!("{number} is not above zero"))),
        }
    }

    pub(crate) fn whole(&self, name: &str) -> Result<u64, DataError> {
        let number = self.number(name)?;
        let is_whole = number >= 0.0 && number.fract() == 0.0 && number < 1e15;
        match is_whole {
            true => Ok(number as u64),
            false => Err(self.bad(name, format!("{number} is no count"))),
        }
    }

    /// What `read` makes of the field, unless the source does not say it
    pub(crate) fn known<T>(
        &self,
        name: &str,
        read: impl FnOnce(&Self, &str) -> Result<T, DataError>,
    ) -> Result<Known<T>, DataError> {
        match self.node(name)? {
            Node::Text(text) if text == NOT_SAID => Ok(Known::NotSaid),
            _ => read(self, name).map(Known::Is),
        }
    }

    pub(crate) fn known_text(&self, name: &str) -> Result<Known<String>, DataError> {
        self.known(name, |f, name| f.text(name).map(str::to_string))
    }

    /// One of these words
    pub(crate) fn word<T: Clone>(&self, name: &str, words: &[(&str, T)]) -> Result<T, DataError> {
        let text = match self.node(name)? {
            Node::Text(text) => text.as_str(),
            _ => "",
        };
        let found = words.iter().find(|(word, _)| *word == text);
        found.map(|(_, meaning)| meaning.clone()).ok_or_else(|| {
            let words: Vec<_> = words
                .iter()
                .map(|(word, _)| format!("\"{word}\""))
                .collect();
            self.bad(name, format!("\"{text}\" is none of {}", words.join(", ")))
        })
    }

    /// Ends the reading. A field that nobody asked for is an error, since it may be a misspelled one
    pub(crate) fn done(self) -> Result<(), DataError> {
        let asked = self.asked.borrow();
        match self.all.iter().find(|(name, _)| !asked.contains(*name)) {
            Some((name, _)) => Err(self.bad(name, "there is no such field here")),
            None => Ok(()),
        }
    }
}

impl Fields<'_> {
    /// That there are no others than these
    pub(crate) fn only(&self, names: &[&str]) -> Result<(), DataError> {
        match self.all.iter().find(|(name, _)| !names.contains(name)) {
            Some((name, _)) => Err(self.bad(name, "there is no such field here")),
            None => Ok(()),
        }
    }
}
