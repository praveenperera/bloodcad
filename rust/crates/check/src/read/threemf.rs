//! 3MF files: a zip archive with XML files, whose objects are placed on a bed

mod project;
mod settings;
mod xml;

use std::collections::VecDeque;
use std::io::{Cursor, Read as _};
use std::rc::Rc;

use quick_xml::events::BytesStart;
use rustc_hash::{FxHashMap, FxHashSet};
use zip::ZipArchive;

pub(super) use self::project::read_project;
pub use self::project::{Body, Item, Material, Plate, Project, Settings};
use self::settings::{SlicerSettings, read_settings};
use self::xml::{
    Element, Tag, Tags, attributes, find_text, no_attribute, number, text_of, value_of, whole,
    whole_of,
};
use super::Limits;
use super::stl::shortened;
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
    /// A color or filament that no list in the file has
    #[error(
        "the 3MF file names the material {list}, {place}, which none of its lists of base materials has"
    )]
    NoMaterial {
        /// The number of the list
        list: u32,
        /// The place in it, from 0
        place: u32,
    },
    /// A triangle names a place in a list of materials, and neither it nor its object says in which one
    #[error(
        "a triangle of the 3MF file names the material {0}, and neither it nor its object names a list"
    )]
    NoList(u32),
    /// The corners of a triangle name different materials, which only other lists than those of base materials allow
    #[error("the corners of a triangle of the 3MF file do not all name one material")]
    Mixed,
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

/// The type of an object that is material. All others are supports or surfaces
const SOLID: &str = "model";

/// An object of the file. It has a mesh, other objects, or both
struct Object {
    /// The file of the archive that it is in, whose lists of materials it names
    file: Rc<str>,
    name: String,
    kind: String,
    /// The material of all triangles without one of their own
    material: Option<MaterialNumber>,
    points: Vec<Point>,
    faces: Vec<[u32; 3]>,
    /// The triangles with a mark, in their order
    marks: Vec<(u32, Mark)>,
    inside: Vec<Reference>,
}

/// A list of base materials by its number, and a place in it
type MaterialNumber = [u32; 2];

/// What a triangle says about its color
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Mark {
    /// The brush strokes of OrcaSlicer, as the file has them
    paint: Option<Rc<str>>,
    material: Option<OwnMaterial>,
}

/// The material that a triangle names for itself
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OwnMaterial {
    Listed(MaterialNumber),
    /// A place in the list that its object names
    InTheListOfTheObject(u32),
    /// Its corners name different ones, or only the second or third one names any
    Mixed,
}

/// An object that is placed, by the file of the archive that it is in and its number there
struct Reference {
    file: Rc<str>,
    id: u32,
    place: Place,
}

type Objects = FxHashMap<(Rc<str>, u32), Object>;

/// Lists of base materials by the file of the archive and their number there
type Materials = FxHashMap<(Rc<str>, u32), Vec<Material>>;

/// All that a 3MF file says, with its numbers still in place of what they name
struct Loaded {
    objects: Objects,
    items: Vec<Reference>,
    settings: SlicerSettings,
    metadata: Settings,
    materials: Materials,
}

impl Loaded {
    fn read(data: &[u8], limits: &Limits) -> Result<Self> {
        let mut archive = Archive::open(data, limits)?;
        let start = archive.start()?;
        let (mut objects, mut materials) = (Objects::default(), Materials::default());
        let mut main = None;
        let mut seen = FxHashSet::default();
        let mut waiting = VecDeque::from([Rc::clone(&start)]);
        while let Some(path) = waiting.pop_back() {
            if !seen.insert(Rc::clone(&path)) {
                continue;
            }
            let text = archive
                .file(&path)?
                .ok_or_else(|| ThreeMfError::Missing(shortened(&path)))?;
            let mut model = read_model(&text, &path, limits, &mut objects, &mut materials)?;
            waiting.extend(model.files.drain(..));
            waiting.extend(model.items.iter().map(|i| Rc::clone(&i.file)));
            // the main model is the first one that is read
            main.get_or_insert(model);
        }
        let settings = match archive.file("Metadata/model_settings.config")? {
            Some(text) => read_settings(&text, limits)?,
            None => SlicerSettings::default(),
        };
        let Some(ModelFile {
            items, metadata, ..
        }) = main
        else {
            return Err(ThreeMfError::NoMesh);
        };
        Ok(Self {
            objects,
            items,
            settings,
            metadata,
            materials,
        })
    }

    /// All meshes of the build at their places, or only those that are material
    fn placed<'a>(&'a self, which: Which, limits: &'a Limits) -> Result<Vec<Placed<'a>>> {
        let mut placer = Placer {
            objects: &self.objects,
            settings: &self.settings,
            which,
            limits,
            left: limits.triangles,
            points_left: limits.triangles.saturating_mul(3),
            visits: 0,
            out: Vec::new(),
        };
        for (number, item) in self.items.iter().enumerate() {
            placer.place(item, Place::AS_IT_IS, item.id, number, 0)?;
        }
        if placer.out.is_empty() {
            Err(ThreeMfError::NoMesh)
        } else {
            Ok(placer.out)
        }
    }
}

/// Reads the placed meshes of a 3MF file
pub(super) fn read(data: &[u8], limits: &Limits) -> Result<Vec<Placement>> {
    let all = Loaded::read(data, limits)?;
    let placed = all.placed(Which::Material, limits)?;
    Ok(placed
        .into_iter()
        .map(|p| Placement {
            name: p.name,
            item: p.item,
            corners: p.corners,
        })
        .collect())
}

/// The zip archive, with what is left of the bytes that it may unpack to
struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    /// The number of each file by its name in small letters, as a package does not tell capitals from them
    names: FxHashMap<String, usize>,
    left: u64,
    most: u64,
    nesting: usize,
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
            nesting: limits.nesting,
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
            .take(self.left.saturating_add(1))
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
            let mut tags = Tags::new(&text, self.nesting);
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
#[derive(Default)]
struct ModelFile {
    items: Vec<Reference>,
    files: Vec<Rc<str>>,
    metadata: Settings,
}

/// Reads one model file into `objects` and `materials`
fn read_model(
    data: &[u8],
    path: &Rc<str>,
    limits: &Limits,
    objects: &mut Objects,
    materials: &mut Materials,
) -> Result<ModelFile> {
    let mut tags = Tags::new(data, limits.nesting);
    let mut out = ModelFile::default();
    let mut scale = None;
    let mut current: Option<(u32, Object)> = None;
    let mut list = 0;
    let mut about = None;
    let mut strokes = FxHashSet::default();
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
            Tag::Close(Element::Metadata) if tags.open == [Element::Model] => {
                if let Some(name) = about.take() {
                    out.metadata.insert(name, tags.text().trim().to_owned());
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
                let (corners, mark) = triangle(&element, &mut strokes)?;
                if let Some(mark) = mark {
                    object.marks.push((object.faces.len() as u32, mark));
                }
                object.faces.push(corners);
            }
        } else if tags.within(Element::Vertices, Element::Vertex) {
            if let Some((_, object)) = &mut current {
                let [x, y, z] = vertex(&element)?;
                object
                    .points
                    .push(Point::new(scale * x, scale * y, scale * z));
            }
        } else if tags.within(Element::Resources, Element::Object) {
            let object = Object {
                file: Rc::clone(path),
                name: text_of(&element, "name")?
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                kind: text_of(&element, "type")?.unwrap_or_else(|| SOLID.to_owned()),
                material: match (whole_if(&element, "pid")?, whole_if(&element, "pindex")?) {
                    (Some(list), place) => Some([list, place.unwrap_or(0)]),
                    (None, _) => None,
                },
                points: Vec::new(),
                faces: Vec::new(),
                marks: Vec::new(),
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
        } else if tags.within(Element::Resources, Element::BaseMaterials) {
            list = whole_of(&element, "id")?;
            materials.insert((Rc::clone(path), list), Vec::new());
        } else if tags.within(Element::BaseMaterials, Element::Base) {
            let said = |name| Ok(text_of(&element, name)?.unwrap_or_default());
            let material = Material {
                name: said("name")?,
                color: said("displaycolor")?,
            };
            materials
                .entry((Rc::clone(path), list))
                .or_default()
                .push(material);
        } else if tags.within(Element::Model, Element::Metadata) {
            about = text_of(&element, "name")?;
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

fn whole_if(element: &BytesStart<'_>, name: &str) -> Result<Option<u32>> {
    text_of(element, name)?.map(|t| whole(&t)).transpose()
}

fn vertex(element: &BytesStart<'_>) -> Result<[f64; 3]> {
    let mut out = [None; 3];
    for attribute in attributes(element) {
        let attribute = attribute?;
        let k = match attribute.key.as_ref() {
            "x" => 0,
            "y" => 1,
            "z" => 2,
            _ => continue,
        };
        out[k] = Some(number(&value_of(&attribute)?)?);
    }
    all_of(element, out, ["x", "y", "z"])
}

/// The corners of a triangle, and its mark if it has one. All with the same strokes share one text, as a painted file has
/// a great many of them
fn triangle(
    element: &BytesStart<'_>,
    strokes: &mut FxHashSet<Rc<str>>,
) -> Result<([u32; 3], Option<Mark>)> {
    let mut out = [None; 3];
    let (mut paint, mut list, mut place, mut others) = (None, None, None, [None; 2]);
    for attribute in attributes(element) {
        let attribute = attribute?;
        let value = value_of(&attribute)?;
        match attribute.key.as_ref() {
            "v1" => out[0] = Some(whole(&value)?),
            "v2" => out[1] = Some(whole(&value)?),
            "v3" => out[2] = Some(whole(&value)?),
            "pid" => list = Some(whole(&value)?),
            "p1" => place = Some(whole(&value)?),
            "p2" => others[0] = Some(whole(&value)?),
            "p3" => others[1] = Some(whole(&value)?),
            "paint_color" if !value.is_empty() => {
                paint = Some(strokes.get(&*value).cloned().unwrap_or_else(|| {
                    let new: Rc<str> = value.into();
                    strokes.insert(Rc::clone(&new));
                    new
                }));
            }
            _ => {}
        }
    }
    let is_mixed = others
        .iter()
        .any(|other| other.is_some() && *other != place);
    let material = match (list, place) {
        _ if is_mixed => Some(OwnMaterial::Mixed),
        (Some(list), place) => Some(OwnMaterial::Listed([list, place.unwrap_or(0)])),
        (None, Some(place)) => Some(OwnMaterial::InTheListOfTheObject(place)),
        (None, None) => None,
    };
    let mark = (paint.is_some() || material.is_some()).then_some(Mark { paint, material });
    Ok((all_of(element, out, ["v1", "v2", "v3"])?, mark))
}

fn all_of<T: Copy + Default>(
    element: &BytesStart<'_>,
    found: [Option<T>; 3],
    names: [&'static str; 3],
) -> Result<[T; 3]> {
    let mut out = [T::default(); 3];
    for ((to, from), name) in out.iter_mut().zip(found).zip(names) {
        *to = from.ok_or_else(|| no_attribute(element, name))?;
    }
    Ok(out)
}

/// Puts objects at their places
struct Placer<'a> {
    objects: &'a Objects,
    settings: &'a SlicerSettings,
    which: Which,
    limits: &'a Limits,
    /// How many triangles may still come. A small file can place its objects a great many times
    left: usize,
    /// The same for corners, as an object may have any number that no triangle uses
    points_left: usize,
    visits: usize,
    out: Vec<Placed<'a>>,
}

/// Which meshes are placed
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    /// Those that are material
    Material,
    /// Supports, modifiers and all else too
    All,
}

/// An object of the file at its place on the bed
struct Placed<'a> {
    name: String,
    item: usize,
    /// The number of the object of the build that it belongs to, and its own
    ids: (u32, u32),
    object: &'a Object,
    corners: Vec<[Point; 3]>,
}

/// The most objects that a file may have or place, the empty ones included, which cost time too
const MOST_OBJECTS: usize = 1_000_000;

impl<'a> Placer<'a> {
    /// Puts an object and all in it at its place. `top` is the object of the build that it belongs to
    fn place(
        &mut self,
        r: &Reference,
        around: Place,
        top: u32,
        item: usize,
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
        let whole = self.settings.name(top);
        for inner in &object.inside {
            self.place(inner, at, top, item, depth + 1)?;
        }
        let is_material = object.kind == SOLID && self.settings.is_normal(top, r.id);
        if object.faces.is_empty() || self.which == Which::Material && !is_material {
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
        let own = self.settings.name_of_mesh(top, r.id);
        let name = [
            object.name.as_str(),
            own,
            if depth == 0 { whole } else { "" },
        ]
        .into_iter()
        .find(|n| !n.is_empty());
        self.out.push(Placed {
            name: name.unwrap_or("").to_owned(),
            item,
            ids: (top, r.id),
            object,
            corners,
        });
        Ok(())
    }
}
