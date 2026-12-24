//! The elements of the XML files in a 3MF file

use std::borrow::Cow;

use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use super::super::stl::shortened;
use super::{Result, ThreeMfError};
use crate::mesh::FARTHEST;

/// The elements of an XML file, one after another
pub(super) struct Tags<'a> {
    reader: Reader<&'a [u8]>,
    /// The names of the elements around the last one, itself included
    pub(super) open: Vec<Element>,
    /// The last element had no end of its own
    is_empty: bool,
    most: usize,
    /// The text since the last start of a `metadata`
    text: String,
}

pub(super) enum Tag<'a> {
    Open(BytesStart<'a>),
    /// The element is no longer in the list
    Close(Element),
}

/// The elements that mean something here
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Element {
    Model,
    Resources,
    Object,
    Mesh,
    Vertices,
    Vertex,
    Triangles,
    Triangle,
    Components,
    Component,
    Build,
    Item,
    Config,
    Part,
    Metadata,
    BaseMaterials,
    Base,
    Plate,
    ModelInstance,
    Other,
}

impl Element {
    fn named(name: &str) -> Self {
        match name {
            "model" => Self::Model,
            "resources" => Self::Resources,
            "object" => Self::Object,
            "mesh" => Self::Mesh,
            "vertices" => Self::Vertices,
            "vertex" => Self::Vertex,
            "triangles" => Self::Triangles,
            "triangle" => Self::Triangle,
            "components" => Self::Components,
            "component" => Self::Component,
            "build" => Self::Build,
            "item" => Self::Item,
            "config" => Self::Config,
            "part" => Self::Part,
            "metadata" => Self::Metadata,
            "basematerials" => Self::BaseMaterials,
            "base" => Self::Base,
            "plate" => Self::Plate,
            "model_instance" => Self::ModelInstance,
            _ => Self::Other,
        }
    }
}

impl<'a> Tags<'a> {
    pub(super) fn new(data: &'a [u8], most: usize) -> Self {
        // the mark of the encoding is no part of the text
        let reader = Reader::from_reader(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data));
        Self {
            reader,
            open: Vec::new(),
            is_empty: false,
            most,
            text: String::new(),
        }
    }

    /// The next start or end of an element. An element without content ends as well
    pub(super) fn next(&mut self) -> Result<Option<Tag<'a>>> {
        if self.is_empty {
            self.is_empty = false;
            return self.close().map(Some);
        }
        loop {
            match self
                .reader
                .read_event()
                .map_err(|_| ThreeMfError::BrokenXml)?
            {
                Event::Start(element) => return self.enter(element).map(Some),
                Event::Empty(element) => {
                    self.is_empty = true;
                    return self.enter(element).map(Some);
                }
                Event::End(_) => return self.close().map(Some),
                Event::Eof if self.open.is_empty() => return Ok(None),
                Event::Eof => return Err(ThreeMfError::CutXml),
                // the text of all other elements is only blanks
                Event::Text(t) if self.open.last() == Some(&Element::Metadata) => {
                    self.text.push_str(&t.xml10_content());
                }
                Event::CData(t) if self.open.last() == Some(&Element::Metadata) => {
                    self.text.push_str(&t.xml10_content());
                }
                Event::GeneralRef(r) if self.open.last() == Some(&Element::Metadata) => {
                    match r.resolve_char_ref().map_err(|_| ThreeMfError::BrokenXml)? {
                        Some(c) => self.text.push(c),
                        None => {
                            let known = resolve_predefined_entity(&r.xml10_content());
                            self.text.push_str(known.ok_or(ThreeMfError::BrokenXml)?);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn enter(&mut self, element: BytesStart<'a>) -> Result<Tag<'a>> {
        if self.open.len() == self.most {
            return Err(ThreeMfError::TooNested(self.most));
        }
        let name = Element::named(element.local_name().as_ref());
        if name == Element::Metadata {
            self.text.clear();
        }
        self.open.push(name);
        Ok(Tag::Open(element))
    }

    fn close(&mut self) -> Result<Tag<'a>> {
        self.open
            .pop()
            .map(Tag::Close)
            .ok_or(ThreeMfError::BrokenXml)
    }

    /// The text of the last `metadata`, once it has ended
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// Whether the last element is this one, right inside of the other
    pub(super) fn within(&self, outer: Element, name: Element) -> bool {
        matches!(self.open.as_slice(), [.., o, n] if *o == outer && *n == name)
    }
}

/// What an element says under a name in full, such as `xmlns:p`
pub(super) fn text_of(element: &BytesStart<'_>, name: &str) -> Result<Option<String>> {
    find_text(element, |key| key == name)
}

/// The most attributes of an element. Each is compared with all before it, so many of them would take for ever
const MOST_ATTRIBUTES: usize = 256;

pub(super) fn attributes<'a>(
    element: &'a BytesStart<'_>,
) -> impl Iterator<Item = Result<Attribute<'a>>> {
    let all = element.attributes().enumerate();
    all.map(|(k, a)| {
        a.ok()
            .filter(|_| k < MOST_ATTRIBUTES)
            .ok_or(ThreeMfError::BrokenXml)
    })
}

pub(super) fn find_text(
    element: &BytesStart<'_>,
    is_wanted: impl Fn(&str) -> bool,
) -> Result<Option<String>> {
    for attribute in attributes(element) {
        let attribute = attribute?;
        if is_wanted(attribute.key.as_ref()) {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|_| ThreeMfError::BrokenXml)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

/// The text of an attribute with its escapes undone. Most have none
pub(super) fn value_of<'a>(attribute: &'a Attribute<'_>) -> Result<Cow<'a, str>> {
    if !attribute.value.contains('&') {
        return Ok(Cow::Borrowed(&attribute.value));
    }
    attribute
        .normalized_value(XmlVersion::Implicit1_0)
        .map_err(|_| ThreeMfError::BrokenXml)
}

pub(super) fn no_attribute(element: &BytesStart<'_>, attribute: &'static str) -> ThreeMfError {
    ThreeMfError::NoAttribute {
        element: shortened(element.local_name().as_ref()),
        attribute,
    }
}

pub(super) fn number(text: &str) -> Result<f64> {
    let x: f64 = text
        .trim()
        .parse()
        .map_err(|_| ThreeMfError::NoNumber(shortened(text)))?;
    if x.abs() <= FARTHEST {
        Ok(x)
    } else {
        Err(ThreeMfError::NotFinite)
    }
}

pub(super) fn whole(text: &str) -> Result<u32> {
    // most of them are plain digits
    if let Ok(n) = text.parse() {
        return Ok(n);
    }
    let x = number(text)?;
    if x >= 0.0 && x <= f64::from(u32::MAX) && x == x.floor() {
        Ok(x as u32)
    } else {
        Err(ThreeMfError::NotWhole(shortened(text)))
    }
}

pub(super) fn whole_of(element: &BytesStart<'_>, name: &'static str) -> Result<u32> {
    whole(&text_of(element, name)?.ok_or_else(|| no_attribute(element, name))?)
}
