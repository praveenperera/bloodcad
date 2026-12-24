//! 3MF files: a zip archive with XML files, whose objects are placed on a bed

use std::collections::VecDeque;
use std::io::{Cursor, Read as _};
use std::rc::Rc;

use quick_xml::XmlVersion;
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use rustc_hash::{FxHashMap, FxHashSet};
use zip::ZipArchive;

use super::Limits;
use super::stl::shortened;
use crate::mesh::FARTHEST;
use crate::place::Place;
use crate::point::Point;

/// Why a 3MF file does not hold placed meshes
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ThreeMfError {
    /// Not a zip archive
    #[error("this is no 3MF file, or it is cut short")]
    NoArchive,
    /// A file in the archive cannot be unpacked
    #[error("{0} in the 3MF file is damaged")]
    Damaged(String),
    /// The archive unpacks to more than the limit
    #[error("the 3MF file unpacks to more than {0} bytes, the most that is read")]
    TooLarge(u64),
    /// The file places more triangles than the limit
    #[error("the 3MF file has more than {0} triangles, the most that is read")]
    TooMany(usize),
    /// A file that another one names is not there
    #[error("the 3MF file has no {0} inside, which it names")]
    Missing(String),
    /// Broken XML
    #[error("the XML inside of the 3MF file is broken")]
    BrokenXml,
    /// XML that ends inside of an element
    #[error("the XML inside of the 3MF file is cut short")]
    CutXml,
    /// Elements inside each other beyond the limit
    #[error("the XML inside of the 3MF file has more than {0} elements inside each other")]
    TooNested(usize),
    /// Another root than `model`
    #[error("{0} in the 3MF file is no model")]
    NoModel(String),
    /// No element at all
    #[error("{0} in the 3MF file is empty")]
    EmptyModel(String),
    /// An extension that is not read, so its shapes would be lost
    #[error("the 3MF file needs `{0}`, which would lose part of its shape here")]
    Extension(String),
    /// A unit that the format does not have
    #[error("the 3MF file has the unknown unit {0}")]
    Unit(String),
    /// An element without something it has to have
    #[error("the 3MF file has a `{element}` without `{attribute}`")]
    NoAttribute {
        /// The element
        element: String,
        /// What it lacks
        attribute: &'static str,
    },
    /// Text in place of a number
    #[error("the 3MF file has `{0}` where a number should be")]
    NoNumber(String),
    /// A number that is infinite, or larger than a file of 32-bit numbers can hold
    #[error("the 3MF file has a number that is not finite")]
    NotFinite,
    /// A number that is not a count
    #[error("the 3MF file has `{0}` where a whole number should be")]
    NotWhole(String),
    /// A transform with another count of numbers
    #[error("the 3MF file has a transform without 12 numbers")]
    Transform,
    /// A triangle that names a corner that does not exist
    #[error("the 3MF file has a triangle with a corner that is not there")]
    NoCorner,
    /// Two objects with the same number, so that nobody can tell which one is meant
    #[error("the 3MF file has two objects with the number {0}")]
    Twice(u32),
    /// An item or a component without its object
    #[error("the 3MF file places an object {0} that is not there")]
    NoObject(u32),
    /// More objects, items and components than any plate has
    #[error("the 3MF file has or places more than {MOST_OBJECTS} objects, the most that is read")]
    TooManyObjects,
    /// Objects nested beyond the limit
    #[error("the 3MF file has objects that contain themselves")]
    Circle,
    /// Nothing to measure
    #[error("the 3MF file places no mesh")]
    NoMesh,
}

type Result<T> = std::result::Result<T, ThreeMfError>;

/// A mesh of a 3MF file at its place on the bed
pub(crate) struct Placement {
    pub name: String,
    /// The number of the item of the build that it belongs to
    pub item: usize,
    pub corners: Vec<[Point; 3]>,
}

/// Extensions that a file may require, as the first two carry no shape and the last is read
const KNOWN: [&str; 3] = [
    "http://schemas.microsoft.com/3dmanufacturing/core/2015/02",
    "http://schemas.microsoft.com/3dmanufacturing/material/2015/02",
    "http://schemas.microsoft.com/3dmanufacturing/production/2015/06",
];

/// The model that a package without a list of relationships has
const USUAL_MODEL: &str = "3D/3dmodel.model";

/// An object of the file. It has a mesh, other objects, or both
struct Object {
    name: String,
    /// Not a support or a surface, which are no material
    is_solid: bool,
    points: Vec<Point>,
    faces: Vec<[u32; 3]>,
    inside: Vec<Reference>,
}

/// An object that is placed, by the file of the archive that it is in and its number there
struct Reference {
    file: Rc<str>,
    id: u32,
    place: Place,
}

type Objects = FxHashMap<(Rc<str>, u32), Object>;

/// The names that slicers keep beside the model, and the meshes that are no material, such as supports. A mesh is
/// known by its object and its own number
#[derive(Default)]
struct Labels {
    objects: FxHashMap<u32, String>,
    meshes: FxHashMap<(u32, u32), String>,
    others: FxHashSet<(u32, u32)>,
}

/// Reads the placed meshes of a 3MF file
pub(super) fn read(data: &[u8], limits: &Limits) -> Result<Vec<Placement>> {
    let mut archive = Archive::open(data, limits)?;
    let start = archive.start()?;
    let mut objects = Objects::default();
    let mut items = Vec::new();
    let mut seen = FxHashSet::default();
    let mut waiting = VecDeque::from([Rc::clone(&start)]);
    while let Some(path) = waiting.pop_back() {
        if !seen.insert(Rc::clone(&path)) {
            continue;
        }
        let text = archive
            .file(&path)?
            .ok_or_else(|| ThreeMfError::Missing(shortened(&path)))?;
        let model = read_model(&text, &path, limits, &mut objects)?;
        waiting.extend(model.files);
        waiting.extend(model.items.iter().map(|i| Rc::clone(&i.file)));
        if path == start {
            items = model.items;
        }
    }
    let labels = match archive.file("Metadata/model_settings.config")? {
        Some(text) => read_labels(&text, limits)?,
        None => Labels::default(),
    };
    let mut placer = Placer {
        objects: &objects,
        labels: &labels,
        limits,
        left: limits.triangles,
        points_left: limits.triangles.saturating_mul(3),
        visits: 0,
        out: Vec::new(),
    };
    for (number, item) in items.iter().enumerate() {
        placer.place(item, Place::AS_IT_IS, item.id, number, None, 0)?;
    }
    if placer.out.is_empty() {
        Err(ThreeMfError::NoMesh)
    } else {
        Ok(placer.out)
    }
}

/// The zip archive, with what is left of the bytes that it may unpack to
struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    /// The number of each file by its name in small letters, as a package does not tell capitals from them
    names: FxHashMap<String, usize>,
    left: u64,
    most: u64,
}

impl<'a> Archive<'a> {
    fn open(data: &'a [u8], limits: &Limits) -> Result<Self> {
        let zip = ZipArchive::new(Cursor::new(data)).map_err(|_| ThreeMfError::NoArchive)?;
        let mut names = FxHashMap::default();
        for i in 0..zip.len() {
            if let Some(Ok(name)) = zip.name_for_index(i) {
                names.entry(name.to_ascii_lowercase()).or_insert(i);
            }
        }
        Ok(Self {
            zip,
            names,
            left: limits.bytes,
            most: limits.bytes,
        })
    }

    /// A file in the archive, unpacked
    fn file(&mut self, path: &str) -> Result<Option<Vec<u8>>> {
        let Some(&index) = self.names.get(&path.to_ascii_lowercase()) else {
            return Ok(None);
        };
        let damaged = || ThreeMfError::Damaged(shortened(path));
        let entry = self.zip.by_index(index).map_err(|_| damaged())?;
        let mut out = Vec::new();
        // the size that the archive tells is a claim, so only what comes out counts
        entry
            .take(self.left + 1)
            .read_to_end(&mut out)
            .map_err(|_| damaged())?;
        self.left = self
            .left
            .checked_sub(out.len() as u64)
            .ok_or(ThreeMfError::TooLarge(self.most))?;
        Ok(Some(out))
    }

    /// The path of the main model, which the list of relationships names
    fn start(&mut self) -> Result<Rc<str>> {
        if let Some(text) = self.file("_rels/.rels")? {
            let mut tags = Tags::new(&text, 256);
            while let Some(tag) = tags.next()? {
                if let Tag::Open(element) = tag
                    && text_of(&element, "Type")?.is_some_and(|t| t.ends_with("/3dmodel"))
                    && let Some(path) = text_of(&element, "Target")?
                {
                    return Ok(inner_path(&path));
                }
            }
        }
        Ok(USUAL_MODEL.into())
    }
}

/// Paths in a package begin with a slash, and names in its archive do not
fn inner_path(path: &str) -> Rc<str> {
    path.strip_prefix('/').unwrap_or(path).into()
}

/// The elements of an XML file, one after another
struct Tags<'a> {
    reader: Reader<&'a [u8]>,
    /// The names of the elements around the last one, itself included
    open: Vec<Element>,
    /// The last element had no end of its own
    is_empty: bool,
    most: usize,
}

enum Tag<'a> {
    Open(BytesStart<'a>),
    /// The element is no longer in the list
    Close(Element),
}

/// The elements that mean something here
#[derive(Clone, Copy, PartialEq, Eq)]
enum Element {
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
            _ => Self::Other,
        }
    }
}

impl<'a> Tags<'a> {
    fn new(data: &'a [u8], most: usize) -> Self {
        // the mark of the encoding is no part of the text
        let reader = Reader::from_reader(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data));
        Self {
            reader,
            open: Vec::new(),
            is_empty: false,
            most,
        }
    }

    /// The next start or end of an element. An element without content ends as well
    fn next(&mut self) -> Result<Option<Tag<'a>>> {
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
                _ => {}
            }
        }
    }

    fn enter(&mut self, element: BytesStart<'a>) -> Result<Tag<'a>> {
        if self.open.len() == self.most {
            return Err(ThreeMfError::TooNested(self.most));
        }
        self.open
            .push(Element::named(element.local_name().as_ref()));
        Ok(Tag::Open(element))
    }

    fn close(&mut self) -> Result<Tag<'a>> {
        self.open
            .pop()
            .map(Tag::Close)
            .ok_or(ThreeMfError::BrokenXml)
    }

    /// Whether the last element is this one, right inside of the other
    fn within(&self, outer: Element, name: Element) -> bool {
        matches!(self.open.as_slice(), [.., o, n] if *o == outer && *n == name)
    }
}

/// What an element says under a name in full, such as `xmlns:p`
fn text_of(element: &BytesStart<'_>, name: &str) -> Result<Option<String>> {
    find_text(element, |key| key == name)
}

/// The most attributes of an element. Each is compared with all before it, so many of them would take for ever
const MOST_ATTRIBUTES: usize = 256;

fn attributes<'a>(element: &'a BytesStart<'_>) -> impl Iterator<Item = Result<Attribute<'a>>> {
    let all = element.attributes().enumerate();
    all.map(|(k, a)| {
        a.ok()
            .filter(|_| k < MOST_ATTRIBUTES)
            .ok_or(ThreeMfError::BrokenXml)
    })
}

fn find_text(element: &BytesStart<'_>, is_wanted: impl Fn(&str) -> bool) -> Result<Option<String>> {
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

/// Reads three numbers of an element in one go, as a file has millions of them
fn three<T: Copy + Default>(
    element: &BytesStart<'_>,
    names: [&'static str; 3],
    parse: impl Fn(&str) -> Result<T>,
) -> Result<[T; 3]> {
    let mut out: [Option<T>; 3] = [None; 3];
    for attribute in attributes(element) {
        let attribute = attribute?;
        let Some(k) = names.iter().position(|n| *n == attribute.key.as_ref()) else {
            continue;
        };
        let value = match &*attribute.value {
            plain if !plain.contains('&') => parse(plain)?,
            _ => parse(
                &attribute
                    .normalized_value(XmlVersion::Implicit1_0)
                    .map_err(|_| ThreeMfError::BrokenXml)?,
            )?,
        };
        out[k] = Some(value);
    }
    let mut all = [T::default(); 3];
    for (k, x) in out.into_iter().enumerate() {
        all[k] = x.ok_or_else(|| no_attribute(element, names[k]))?;
    }
    Ok(all)
}

fn no_attribute(element: &BytesStart<'_>, attribute: &'static str) -> ThreeMfError {
    ThreeMfError::NoAttribute {
        element: shortened(element.local_name().as_ref()),
        attribute,
    }
}

fn number(text: &str) -> Result<f64> {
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

fn whole(text: &str) -> Result<u32> {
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

fn whole_of(element: &BytesStart<'_>, name: &'static str) -> Result<u32> {
    whole(&text_of(element, name)?.ok_or_else(|| no_attribute(element, name))?)
}

fn place_of(element: &BytesStart<'_>, scale: f64) -> Result<Place> {
    let Some(text) = text_of(element, "transform")? else {
        return Ok(Place::AS_IT_IS);
    };
    let numbers = text
        .split_whitespace()
        .map(number)
        .collect::<Result<Vec<f64>>>()?;
    let n: [f64; 12] = numbers.try_into().map_err(|_| ThreeMfError::Transform)?;
    let mut place = Place::from_numbers(n);
    place.at = place.at * scale;
    Ok(place)
}

fn scale_of(unit: Option<String>) -> Result<f64> {
    match unit.as_deref().unwrap_or("millimeter") {
        "micron" => Ok(0.001),
        "millimeter" => Ok(1.0),
        "centimeter" => Ok(10.0),
        "inch" => Ok(25.4),
        "foot" => Ok(304.8),
        "meter" => Ok(1000.0),
        other => Err(ThreeMfError::Unit(shortened(other))),
    }
}

/// What one model file places, and the other files that its objects need
struct ModelFile {
    items: Vec<Reference>,
    files: Vec<Rc<str>>,
}

/// Reads one model file into `objects`
fn read_model(
    data: &[u8],
    path: &Rc<str>,
    limits: &Limits,
    objects: &mut Objects,
) -> Result<ModelFile> {
    let mut tags = Tags::new(data, limits.nesting);
    let mut out = ModelFile {
        items: Vec::new(),
        files: Vec::new(),
    };
    let mut scale = None;
    let mut current: Option<(u32, Object)> = None;
    while let Some(tag) = tags.next()? {
        let element = match tag {
            Tag::Close(Element::Object)
                if matches!(tags.open.as_slice(), [Element::Model, Element::Resources]) =>
            {
                if let Some((id, object)) = current.take() {
                    if object
                        .faces
                        .iter()
                        .flatten()
                        .any(|&c| c as usize >= object.points.len())
                    {
                        return Err(ThreeMfError::NoCorner);
                    }
                    if objects.insert((Rc::clone(path), id), object).is_some() {
                        return Err(ThreeMfError::Twice(id));
                    }
                }
                continue;
            }
            Tag::Close(_) => continue,
            Tag::Open(element) => element,
        };
        if objects.len() + out.items.len() + out.files.len() > MOST_OBJECTS {
            return Err(ThreeMfError::TooManyObjects);
        }
        let Some(scale) = scale else {
            if tags.open != [Element::Model] {
                return Err(ThreeMfError::NoModel(shortened(path)));
            }
            let needed = text_of(&element, "requiredextensions")?.unwrap_or_default();
            for prefix in needed.split_whitespace() {
                let space = text_of(&element, &format!("xmlns:{prefix}"))?.unwrap_or_default();
                if !KNOWN.contains(&space.as_str()) {
                    return Err(ThreeMfError::Extension(shortened(&space)));
                }
            }
            scale = Some(scale_of(text_of(&element, "unit")?)?);
            continue;
        };
        if tags.within(Element::Triangles, Element::Triangle) {
            if let Some((_, object)) = &mut current {
                if object.faces.len() == limits.triangles {
                    return Err(ThreeMfError::TooMany(limits.triangles));
                }
                object
                    .faces
                    .push(three(&element, ["v1", "v2", "v3"], whole)?);
            }
        } else if tags.within(Element::Vertices, Element::Vertex) {
            if let Some((_, object)) = &mut current {
                let [x, y, z] = three(&element, ["x", "y", "z"], |text| {
                    number(text).map(|x| scale * x)
                })?;
                object.points.push(Point::new(x, y, z));
            }
        } else if tags.within(Element::Resources, Element::Object) {
            let object = Object {
                name: text_of(&element, "name")?
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                is_solid: text_of(&element, "type")?.is_none_or(|t| t == "model"),
                points: Vec::new(),
                faces: Vec::new(),
                inside: Vec::new(),
            };
            current = Some((whole_of(&element, "id")?, object));
        } else if tags.within(Element::Components, Element::Component) {
            if let Some((_, object)) = &mut current {
                let r = reference(&element, path, scale)?;
                out.files.push(Rc::clone(&r.file));
                object.inside.push(r);
            }
        } else if tags.within(Element::Build, Element::Item) {
            out.items.push(reference(&element, path, scale)?);
        }
    }
    if scale.is_none() {
        Err(ThreeMfError::EmptyModel(shortened(path)))
    } else {
        Ok(out)
    }
}

fn reference(element: &BytesStart<'_>, path: &Rc<str>, scale: f64) -> Result<Reference> {
    // another file in the archive has a prefix of its own in front of the word
    let other = find_text(element, |key| key == "path" || key.ends_with(":path"))?;
    let file = other.map_or_else(|| Rc::clone(path), |p| inner_path(&p));
    Ok(Reference {
        file,
        id: whole_of(element, "objectid")?,
        place: place_of(element, scale)?,
    })
}

fn read_labels(data: &[u8], limits: &Limits) -> Result<Labels> {
    let mut out = Labels::default();
    let mut tags = Tags::new(data, limits.nesting);
    let (mut object, mut part) = (0, 0);
    while let Some(tag) = tags.next()? {
        let Tag::Open(element) = tag else { continue };
        if tags.within(Element::Config, Element::Object) {
            object = whole_of(&element, "id")?;
        } else if tags.within(Element::Object, Element::Part) {
            part = whole_of(&element, "id")?;
            if text_of(&element, "subtype")?.is_some_and(|s| s != "normal_part") {
                out.others.insert((object, part));
            }
        } else if matches!(tags.open.as_slice(), [.., Element::Metadata])
            && text_of(&element, "key")?.is_some_and(|k| k == "name")
            && let Some(name) = text_of(&element, "value")?
        {
            let name = name.trim().to_owned();
            if tags.within(Element::Object, Element::Metadata) {
                out.objects.insert(object, name);
            } else if tags.within(Element::Part, Element::Metadata) {
                out.meshes.insert((object, part), name);
            }
        }
    }
    Ok(out)
}

/// Puts objects at their places
struct Placer<'a> {
    objects: &'a Objects,
    labels: &'a Labels,
    limits: &'a Limits,
    /// How many triangles may still come. A small file can place its objects a great many times
    left: usize,
    /// The same for corners, as an object may have any number that no triangle uses
    points_left: usize,
    visits: usize,
    out: Vec<Placement>,
}

/// The most objects that a file may have or place, the empty ones included, which cost time too
const MOST_OBJECTS: usize = 1_000_000;

impl Placer<'_> {
    /// Puts an object and all in it at its place. `top` is the object of the build that it belongs to
    fn place(
        &mut self,
        r: &Reference,
        around: Place,
        top: u32,
        item: usize,
        outer: Option<&str>,
        depth: usize,
    ) -> Result<()> {
        self.visits += 1;
        if depth == self.limits.depth {
            return Err(ThreeMfError::Circle);
        }
        if self.visits > MOST_OBJECTS {
            return Err(ThreeMfError::TooManyObjects);
        }
        let object = self
            .objects
            .get(&(Rc::clone(&r.file), r.id))
            .ok_or(ThreeMfError::NoObject(r.id))?;
        let at = r.place.then(around);
        let whole = self.labels.objects.get(&top).map_or("", String::as_str);
        let group = outer.unwrap_or(if object.name.is_empty() {
            whole
        } else {
            &object.name
        });
        for inner in &object.inside {
            self.place(inner, at, top, item, Some(group), depth + 1)?;
        }
        if !object.is_solid || object.faces.is_empty() || self.labels.others.contains(&(top, r.id))
        {
            return Ok(());
        }
        self.left = self
            .left
            .checked_sub(object.faces.len())
            .ok_or(ThreeMfError::TooMany(self.limits.triangles))?;
        let too_many = ThreeMfError::TooMany(self.limits.triangles);
        self.points_left = self
            .points_left
            .checked_sub(object.points.len())
            .ok_or(too_many)?;
        let points: Vec<Point> = object.points.iter().map(|&p| at.point(p)).collect();
        if !points.iter().all(|p| p.is_near()) {
            return Err(ThreeMfError::NotFinite);
        }
        let is_mirrored = at.x.cross(at.y).dot(at.z) < 0.0;
        let corners = object
            .faces
            .iter()
            .map(|f| {
                let [a, b, c] = f.map(|i| points[i as usize]);
                if is_mirrored { [a, c, b] } else { [a, b, c] }
            })
            .collect();
        let own = self
            .labels
            .meshes
            .get(&(top, r.id))
            .map_or("", String::as_str);
        let name = [
            object.name.as_str(),
            own,
            if depth == 0 { whole } else { "" },
        ]
        .into_iter()
        .find(|n| !n.is_empty());
        self.out.push(Placement {
            name: name.unwrap_or("").to_owned(),
            item,
            corners,
        });
        Ok(())
    }
}
