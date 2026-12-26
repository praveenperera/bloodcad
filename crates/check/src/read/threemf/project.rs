//! A 3MF file as a slicer opens it: parts with their settings, filaments and plates

use std::collections::BTreeMap;
use std::rc::Rc;

use super::{Limits, Loaded, MaterialNumber, OwnMaterial, Placed, Result, ThreeMfError, Which};
use crate::mesh::Mesh;
use crate::point::Point;
use crate::read::ReadError;

/// Settings by their names in the file. The values stay as they are written
pub type Settings = BTreeMap<String, String>;

/// All that a slicer reads from a 3MF file
#[derive(Clone, Debug)]
pub struct Project {
    /// What the model says about itself, such as the marks by which OrcaSlicer knows a project
    pub metadata: Settings,
    /// The parts, in the order of the build
    pub items: Vec<Item>,
    /// The plates that the file describes. A file for a single plate may have none
    pub plates: Vec<Plate>,
}

/// A part on the bed
#[derive(Clone, Debug)]
pub struct Item {
    /// Its name, or nothing
    pub name: String,
    /// What the slicer is told about it, such as its filament and its supports
    pub settings: Settings,
    /// Its meshes at their places, at least one
    pub bodies: Vec<Body>,
}

/// One mesh of a part
#[derive(Clone, Debug)]
pub struct Body {
    /// Its name, or nothing
    pub name: String,
    /// Whether it is material, or `support` and the like
    pub kind: String,
    /// What the slicer is told about it alone
    pub settings: Settings,
    /// The material that the 3MF standard gives it
    pub material: Option<Material>,
    /// Where it lies, in mm
    pub mesh: Mesh,
    /// The area in mm2 that is painted with each filament of OrcaSlicer, by the text of the brush strokes
    pub painted: BTreeMap<String, f64>,
    /// The area in mm2 of the faces with a material of their own
    pub colored: BTreeMap<Material, f64>,
}

/// A material with the color that programs show it in
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Material {
    /// Its name
    pub name: String,
    /// Its color, as `#RRGGBB`
    pub color: String,
}

/// A plate of a project
#[derive(Clone, Debug)]
pub struct Plate {
    /// Its number, its name and what else the slicer is told about it
    pub settings: Settings,
    /// The parts on it, by their places in [`Project::items`]
    pub items: Vec<usize>,
    /// How many more parts it names that the build does not have
    pub missing: usize,
}

pub(in crate::read) fn read_project(
    data: &[u8],
    limits: &Limits,
) -> std::result::Result<Project, ReadError> {
    let all = Loaded::read(data, limits)?;
    let mut bodies: BTreeMap<usize, Vec<Body>> = BTreeMap::new();
    for p in all.placed(Which::All, limits)? {
        let item = p.item;
        bodies.entry(item).or_default().push(all.body(p)?);
    }
    // an item of the build without any mesh is none that anybody can see
    let mut items = Vec::new();
    let mut places = BTreeMap::new();
    for (item, bodies) in bodies {
        let id = all.items[item].id;
        places.insert(item, items.len());
        items.push(Item {
            name: all.name_of(item).to_owned(),
            settings: all
                .settings
                .object(id)
                .map(|o| o.own.clone())
                .unwrap_or_default(),
            bodies,
        });
    }
    let plates = all.settings.plates.iter().map(|p| {
        let found = |&i: &(u32, u32)| places.get(&all.instance(i)?).copied();
        let items: Vec<usize> = p.instances.iter().filter_map(found).collect();
        Plate {
            settings: p.own.clone(),
            missing: p.instances.len() - items.len(),
            items,
        }
    });
    let plates = plates.collect();
    Ok(Project {
        metadata: all.metadata,
        items,
        plates,
    })
}

impl Loaded {
    /// The name of an item of the build
    fn name_of(&self, item: usize) -> &str {
        let r = &self.items[item];
        let object = self.objects.get(&(Rc::clone(&r.file), r.id));
        match self.settings.name(r.id) {
            "" => object.map_or("", |o| &o.name),
            name => name,
        }
    }

    /// The item of the build that is one of the places of an object
    fn instance(&self, (object, place): (u32, u32)) -> Option<usize> {
        let own = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.id == object);
        own.map(|(at, _)| at).nth(place as usize)
    }

    /// The material that something in a file of the archive names
    fn material(&self, file: &Rc<str>, [list, place]: MaterialNumber) -> Result<Material> {
        let found = self
            .materials
            .get(&(Rc::clone(file), list))
            .and_then(|l| l.get(place as usize));
        found
            .cloned()
            .ok_or(ThreeMfError::NoMaterial { list, place })
    }

    fn body(&self, p: Placed<'_>) -> std::result::Result<Body, ReadError> {
        let settings = self.settings.mesh(p.ids);
        let (mut painted, mut colored) = (BTreeMap::new(), BTreeMap::new());
        let mut by_number: BTreeMap<MaterialNumber, f64> = BTreeMap::new();
        for (face, mark) in &p.object.marks {
            let area = area(p.corners[*face as usize]);
            if let Some(paint) = &mark.paint {
                *painted.entry(paint.to_string()).or_default() += area;
            }
            if let Some(own) = mark.material {
                let m = match (own, p.object.material) {
                    (OwnMaterial::Listed(m), _) => m,
                    (OwnMaterial::InTheListOfTheObject(place), Some([list, _])) => [list, place],
                    (OwnMaterial::InTheListOfTheObject(place), None) => {
                        return Err(ThreeMfError::NoList(place).into());
                    }
                    (OwnMaterial::Mixed, _) => return Err(ThreeMfError::Mixed.into()),
                };
                *by_number.entry(m).or_default() += area;
            }
        }
        for (m, area) in by_number {
            *colored
                .entry(self.material(&p.object.file, m)?)
                .or_default() += area;
        }
        let said = settings.map_or("", |s| s.kind.as_str());
        Ok(Body {
            // the standard has a word for what is no material, and the slicer has more of them
            kind: if said.is_empty() || p.object.kind != super::SOLID {
                p.object.kind.clone()
            } else {
                said.to_owned()
            },
            settings: settings.map(|s| s.own.clone()).unwrap_or_default(),
            material: p
                .object
                .material
                .map(|m| self.material(&p.object.file, m))
                .transpose()?,
            mesh: Mesh::new(&p.corners).ok_or_else(|| ReadError::NoArea(p.name.clone()))?,
            name: p.name,
            painted,
            colored,
        })
    }
}

fn area([a, b, c]: [Point; 3]) -> f64 {
    (b - a).cross(c - a).len() / 2.0
}
