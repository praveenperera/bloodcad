//! What slicers keep beside the model: names, filaments and supports of parts, and the plates

use rustc_hash::FxHashMap;

use super::project::Settings;
use super::xml::{Element, Tag, Tags, text_of, whole, whole_of};
use super::{Limits, Result};

/// The file `Metadata/model_settings.config`, by the numbers of the objects
#[derive(Default)]
pub(super) struct SlicerSettings {
    objects: FxHashMap<u32, OfObject>,
    pub plates: Vec<OfPlate>,
}

#[derive(Default)]
pub(super) struct OfObject {
    pub own: Settings,
    meshes: FxHashMap<u32, OfMesh>,
}

/// What is said about a mesh of an object
#[derive(Default)]
pub(super) struct OfMesh {
    /// `normal_part` for material, and other words for modifiers and places of supports. Empty when nothing is said
    pub kind: String,
    pub own: Settings,
}

#[derive(Default)]
pub(super) struct OfPlate {
    pub own: Settings,
    /// Objects of the build by their number, and which of the places of that object is meant, from 0
    pub instances: Vec<(u32, u32)>,
}

const NAME: &str = "name";
const NORMAL: &str = "normal_part";

impl SlicerSettings {
    pub(super) fn object(&self, id: u32) -> Option<&OfObject> {
        self.objects.get(&id)
    }

    pub(super) fn mesh(&self, (top, own): (u32, u32)) -> Option<&OfMesh> {
        self.objects.get(&top)?.meshes.get(&own)
    }

    /// The name of an object, or nothing
    pub(super) fn name(&self, id: u32) -> &str {
        self.object(id)
            .and_then(|o| o.own.get(NAME))
            .map_or("", |n| n.trim())
    }

    /// The name of a mesh in an object, or nothing
    pub(super) fn name_of_mesh(&self, top: u32, own: u32) -> &str {
        self.mesh((top, own))
            .and_then(|m| m.own.get(NAME))
            .map_or("", |n| n.trim())
    }

    /// Whether a mesh is material as far as the slicer is concerned
    pub(super) fn is_normal(&self, top: u32, own: u32) -> bool {
        self.mesh((top, own))
            .is_none_or(|m| m.kind.is_empty() || m.kind == NORMAL)
    }
}

pub(super) fn read_settings(data: &[u8], limits: &Limits) -> Result<SlicerSettings> {
    let mut out = SlicerSettings::default();
    let mut tags = Tags::new(data, limits.nesting);
    let (mut object, mut mesh) = (0, 0);
    let mut instance: [Option<u32>; 2] = [None; 2];
    while let Some(tag) = tags.next()? {
        let element = match tag {
            Tag::Close(Element::ModelInstance) => {
                if let ([Some(object), place], Some(plate)) = (instance, out.plates.last_mut()) {
                    plate.instances.push((object, place.unwrap_or(0)));
                }
                continue;
            }
            Tag::Close(_) => continue,
            Tag::Open(element) => element,
        };
        if tags.within(Element::Config, Element::Object) {
            object = whole_of(&element, "id")?;
            out.objects.entry(object).or_default();
        } else if tags.within(Element::Object, Element::Part) {
            mesh = whole_of(&element, "id")?;
            let kind = text_of(&element, "subtype")?.unwrap_or_default();
            out.objects
                .entry(object)
                .or_default()
                .meshes
                .entry(mesh)
                .or_default()
                .kind = kind;
        } else if tags.within(Element::Config, Element::Plate) {
            out.plates.push(OfPlate::default());
        } else if tags.within(Element::Plate, Element::ModelInstance) {
            instance = [None; 2];
        } else if tags.open.last() == Some(&Element::Metadata)
            && let Some(key) = text_of(&element, "key")?
            && let Some(value) = text_of(&element, "value")?
        {
            if tags.within(Element::Object, Element::Metadata) {
                let own = out.objects.entry(object).or_default();
                own.own.insert(key, value);
            } else if tags.within(Element::Part, Element::Metadata) {
                let own = out.objects.entry(object).or_default();
                own.meshes.entry(mesh).or_default().own.insert(key, value);
            } else if tags.within(Element::ModelInstance, Element::Metadata) {
                match key.as_str() {
                    "object_id" => instance[0] = Some(whole(&value)?),
                    "instance_id" => instance[1] = Some(whole(&value)?),
                    _ => {}
                }
            } else if tags.within(Element::Plate, Element::Metadata)
                && let Some(plate) = out.plates.last_mut()
            {
                plate.own.insert(key, value);
            }
        }
    }
    Ok(out)
}
