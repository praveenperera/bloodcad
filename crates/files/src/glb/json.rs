//! Values of the text that describes a scene, read strictly
//!
//! The parser fills lists into structs and nothing into missing places, which would turn a damaged
//! file into another scene. The types here take exactly what the format allows

use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Deserialize, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;

use crate::error::ImportErrorKind;

/// Most entries in one list of the file
const MOST_ENTRIES: usize = 1_000_000;

/// The entries of a list at the top of the file, each still as text, so that a wrong one can be
/// named
#[derive(Debug, Default)]
pub(super) struct Entries<'a> {
    list: Vec<&'a RawValue>,
    has_more: bool,
}

impl<'a> Entries<'a> {
    /// Fails when the list is longer than [`MOST_ENTRIES`]
    pub(super) fn all(&self) -> Result<&[&'a RawValue], ImportErrorKind> {
        if self.has_more {
            return Err(ImportErrorKind::TooMany { most: MOST_ENTRIES });
        }
        Ok(&self.list)
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Entries<'a> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct List;
        impl<'de> Visitor<'de> for List {
            type Value = Entries<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut out = Entries::default();
                while out.list.len() < MOST_ENTRIES {
                    match seq.next_element()? {
                        Some(entry) => out.list.push(entry),
                        None => return Ok(out),
                    }
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {
                    out.has_more = true;
                }
                Ok(out)
            }
        }
        d.deserialize_seq(List)
    }
}

/// An object with names. The parser would take a list for one too
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Object<T>(pub(super) T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Named<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
            type Value = Object<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Object)
            }
        }
        d.deserialize_map(Named(PhantomData))
    }
}

/// A count or place in a list. The format has only one kind of number, so 3.0 and 3e0 are whole too
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Whole(pub(super) usize);

impl<'de> Deserialize<'de> for Whole {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // above this, neighbors of a whole number are lost, and no list or file is as long
        const MOST: f64 = 9_007_199_254_740_991.0;
        let n = f64::deserialize(d)?;
        if (0.0..=MOST).contains(&n) && n == n.floor() {
            Ok(Self(n as usize))
        } else {
            Err(D::Error::custom("no whole number"))
        }
    }
}

/// Something that only has to be there
#[derive(Clone, Copy, Debug)]
pub(super) struct Anything;

impl<'de> Deserialize<'de> for Anything {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        IgnoredAny::deserialize(d).map(|_| Self)
    }
}

/// A member that may be missing or `null`, which some programs write for nothing
pub(super) fn or_missing<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Option::deserialize(d).map(Option::unwrap_or_default)
}
