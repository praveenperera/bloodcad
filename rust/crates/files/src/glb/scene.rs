//! What the text of a GLB file describes

mod node;

use bloodcad_kernel::{Affine, Color, trig};
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::error::{FilePlace, GlbList, ImportError, ImportErrorKind};

use super::chunks::Chunks;
use super::json::{Anything, Entries, Object, Whole, given};
use super::rows::{IndexRows, NumberKind, PlaceRows, Rows};

/// Most bytes of a name that are kept
const LONGEST_NAME: usize = 1000;
/// Extensions that a file may require although the reader leaves them out, since they change no
/// shape
const LOOKS: [&str; 6] = [
    "KHR_materials_",
    "KHR_texture_",
    "EXT_texture_",
    "MSFT_texture_",
    "KHR_lights_",
    "KHR_xmp",
];

/// A scene whose numbers all lead somewhere
pub(super) struct Scene {
    pub(super) roots: Vec<usize>,
    pub(super) nodes: Vec<Node>,
    pub(super) meshes: Vec<Mesh>,
    runs: Vec<Run>,
}

pub(super) struct Node {
    pub(super) name: String,
    pub(super) mesh: Option<usize>,
    pub(super) children: Vec<usize>,
    pub(super) place: Affine,
    pub(super) is_hidden: bool,
    pub(super) form: Form,
}

/// Whether the triangles in the file have the form that the scene shows
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    AsStored,
    /// A skeleton or a blend into other shapes changes it
    Posed,
    /// It stands in many places that an extension lists
    Repeated,
}

pub(super) struct Mesh {
    pub(super) name: String,
    pub(super) groups: Vec<Group>,
    /// It blends into other shapes, unless a node says otherwise
    is_mixed: bool,
}

/// Triangles with one material
pub(super) struct Group {
    /// The accessor with the places
    pub(super) places: usize,
    /// The accessor with the numbers of the places, if they do not follow each other
    pub(super) order: Option<usize>,
    pub(super) way: Way,
    pub(super) color: Option<Color>,
    is_packed: bool,
}

/// How corners make triangles
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Threes,
    Strip,
    Fan,
}

impl Way {
    /// The corners of a triangle
    pub(super) fn corners(self, t: usize) -> [usize; 3] {
        match self {
            Self::Threes => [3 * t, 3 * t + 1, 3 * t + 2],
            // every second triangle of a strip has its corners the other way around
            Self::Strip => [t, t + 1 + t % 2, t + 2 - t % 2],
            Self::Fan => [0, t + 1, t + 2],
        }
    }
}

/// A stretch of the binary part, or why there is none
#[derive(Clone, Copy)]
enum View {
    Bytes {
        start: usize,
        len: usize,
        /// The way from one row to the next, unless they follow each other closely
        stride: Option<usize>,
    },
    Packed,
    /// In another file, or as text in the description
    OtherFile,
}

/// What an accessor leads to
#[derive(Clone, Copy)]
enum Run {
    Numbers(Rows),
    Places(Rows),
    /// Rows of another width
    Other,
    /// No numbers at all. They are packed in some extension, or all zero
    Nothing,
    /// Numbers of which some are replaced by others
    Patched,
    Packed,
    OtherFile,
}

impl Scene {
    /// The rows with the places of a group
    pub(super) fn places(&self, group: &Group) -> Result<PlaceRows, ImportError> {
        let rows = match self.runs[group.places] {
            Run::Places(rows) => PlaceRows::new(rows),
            _ => None,
        };
        rows.ok_or_else(|| self.why_no_rows(group.places, group.is_packed))
    }

    /// The accessor with the numbers of the places of a group, and its rows
    pub(super) fn order(&self, group: &Group) -> Result<Option<(usize, IndexRows)>, ImportError> {
        let Some(i) = group.order else {
            return Ok(None);
        };
        let rows = match self.runs[i] {
            Run::Numbers(rows) => IndexRows::new(rows),
            _ => None,
        };
        let rows = rows.ok_or_else(|| self.why_no_rows(i, group.is_packed))?;
        Ok(Some((i, rows)))
    }

    fn why_no_rows(&self, i: usize, is_packed: bool) -> ImportError {
        let kind = match self.runs[i] {
            Run::Packed => ImportErrorKind::Compressed,
            Run::Nothing if is_packed => ImportErrorKind::Compressed,
            Run::OtherFile => ImportErrorKind::OtherFile,
            Run::Patched => ImportErrorKind::Unsupported,
            Run::Numbers(_) | Run::Places(_) | Run::Other | Run::Nothing => {
                ImportErrorKind::BadEntry
            }
        };
        kind.at(FilePlace::Entry(GlbList::Accessor, i))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Top<'a> {
    asset: Object<Asset>,
    #[serde(default)]
    extensions_required: Vec<String>,
    #[serde(borrow, default)]
    buffers: Entries<'a>,
    #[serde(borrow, default)]
    buffer_views: Entries<'a>,
    #[serde(borrow, default)]
    accessors: Entries<'a>,
    #[serde(borrow, default)]
    materials: Entries<'a>,
    #[serde(borrow, default)]
    meshes: Entries<'a>,
    #[serde(borrow, default)]
    nodes: Entries<'a>,
    #[serde(borrow, default)]
    scenes: Entries<'a>,
    #[serde(default, deserialize_with = "given")]
    scene: Option<Whole>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asset {
    version: String,
    #[serde(default = "first_version")]
    min_version: String,
}

fn first_version() -> String {
    "2.0".into()
}

/// Parses the text once into entries whose numbers all lead somewhere
pub(super) fn read(file: &Chunks<'_>) -> Result<Scene, ImportError> {
    let top: Object<Top<'_>> = serde_json::from_str(file.text)
        .map_err(|e| ImportErrorKind::BadSyntax.on_line(e.line().max(1)))?;
    let top = top.0;
    let asset = &top.asset.0;
    // the number at the start of the file is only the version of its chunks. A later 2.x only adds
    // what an older reader may leave out, unless the file says otherwise
    if !asset.version.starts_with("2.") || asset.min_version != first_version() {
        return Err(ImportErrorKind::Unsupported.into());
    }
    check_required(&top.extensions_required)?;

    let buffers = entries(&top.buffers, GlbList::Buffer, |c: Buffer| {
        Some((
            c.byte_length.0,
            c.uri.is_none() && !c.extensions.0.is_packed(),
        ))
    })?;
    // the binary part, if the first buffer is that part, has to be all there
    if let Some(&(len, true)) = buffers.first()
        && !file.body.is_empty()
        && len > file.body.len()
    {
        return Err(ImportErrorKind::BadEntry.at(FilePlace::Entry(GlbList::Buffer, 0)));
    }
    let views = entries(&top.buffer_views, GlbList::View, |c: BufferView| {
        c.checked(&buffers, file.body)
    })?;
    let runs = entries(&top.accessors, GlbList::Accessor, |c: Accessor| {
        c.checked(&views)
    })?;
    let colors = entries(&top.materials, GlbList::Material, Material::color)?;
    let meshes = entries(&top.meshes, GlbList::Mesh, |c: MeshEntry| {
        c.checked(&runs, &colors)
    })?;
    let count = top.nodes.all()?.len();
    let nodes = entries(&top.nodes, GlbList::Node, |c: node::NodeEntry| {
        c.checked(&meshes, count)
    })?;
    let roots = roots(&top, &nodes)?;
    Ok(Scene {
        roots,
        nodes,
        meshes,
        runs,
    })
}

/// Reads each entry of a list. `checked` gives nothing for one whose numbers do not fit each other
/// or the rest of the file
fn entries<'a, C: Deserialize<'a>, T>(
    list: &Entries<'a>,
    kind: GlbList,
    checked: impl Fn(C) -> Option<T>,
) -> Result<Vec<T>, ImportError> {
    let all = list.all()?.iter().enumerate();
    all.map(|(i, raw)| {
        entry(raw)
            .and_then(&checked)
            .ok_or(ImportErrorKind::BadEntry.at(FilePlace::Entry(kind, i)))
    })
    .collect()
}

fn entry<'a, C: Deserialize<'a>>(raw: &'a RawValue) -> Option<C> {
    let read: Object<C> = serde_json::from_str(raw.get()).ok()?;
    Some(read.0)
}

/// Fails when the file requires an extension that changes shapes in a way that the reader does not
/// know
fn check_required(names: &[String]) -> Result<(), ImportError> {
    for name in names {
        if name.contains("draco") || name.contains("meshopt") {
            return Err(ImportErrorKind::Compressed.into());
        }
        // smaller numbers for places, and hidden nodes, which the reader knows
        let is_known = matches!(
            name.as_str(),
            "KHR_mesh_quantization" | "KHR_node_visibility"
        );
        if !is_known && !LOOKS.iter().any(|look| name.starts_with(look)) {
            return Err(ImportErrorKind::Unsupported.into());
        }
    }
    Ok(())
}

/// The places that nothing else holds: those of the scene, or of the first one if the file names
/// none
fn roots(top: &Top<'_>, nodes: &[Node]) -> Result<Vec<usize>, ImportError> {
    #[derive(Deserialize)]
    struct SceneEntry {
        #[serde(default)]
        nodes: Vec<Whole>,
    }

    let scenes = top.scenes.all()?;
    if scenes.is_empty() && top.scene.is_none() {
        let mut is_held = vec![false; nodes.len()];
        for &child in nodes.iter().flat_map(|n| &n.children) {
            is_held[child] = true;
        }
        return Ok((0..nodes.len()).filter(|&i| !is_held[i]).collect());
    }
    let chosen = top.scene.map_or(0, |s| s.0);
    let bad = || ImportErrorKind::BadEntry.at(FilePlace::Entry(GlbList::Scene, chosen));
    let scene: Option<SceneEntry> = scenes.get(chosen).and_then(|raw| entry(raw));
    let scene = scene.ok_or_else(bad)?;
    existing(&scene.nodes, nodes.len()).ok_or_else(bad)
}

/// Numbers of entries, if there are as many
fn existing(numbers: &[Whole], count: usize) -> Option<Vec<usize>> {
    let checked = numbers.iter().map(|n| (n.0 < count).then_some(n.0));
    checked.collect()
}

/// The start of a name, which may be as long as the file
fn name_of(text: &str) -> String {
    let text = text.trim();
    text[..text.floor_char_boundary(LONGEST_NAME)].to_owned()
}

/// The extensions that change what the reader does
#[derive(Default, Deserialize)]
struct Extensions {
    #[serde(rename = "EXT_meshopt_compression")]
    meshopt: Option<Anything>,
    #[serde(rename = "KHR_meshopt_compression")]
    meshopt_of_khronos: Option<Anything>,
    #[serde(rename = "KHR_draco_mesh_compression")]
    draco: Option<Anything>,
    #[serde(rename = "KHR_materials_pbrSpecularGlossiness")]
    gloss: Option<Anything>,
    #[serde(rename = "EXT_mesh_gpu_instancing")]
    instances: Option<Anything>,
    #[serde(rename = "KHR_node_visibility")]
    visibility: Option<Object<Visibility>>,
}

#[derive(Clone, Copy, Deserialize)]
struct Visibility {
    #[serde(default = "is_shown")]
    visible: bool,
}

fn is_shown() -> bool {
    true
}

impl Extensions {
    /// Whether a view or a buffer belongs to meshopt
    fn is_packed(&self) -> bool {
        self.meshopt.is_some() || self.meshopt_of_khronos.is_some()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Buffer {
    byte_length: Whole,
    uri: Option<Anything>,
    #[serde(default)]
    extensions: Object<Extensions>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BufferView {
    buffer: Whole,
    #[serde(default, deserialize_with = "given")]
    byte_offset: Option<Whole>,
    #[serde(default, deserialize_with = "given")]
    byte_length: Option<Whole>,
    #[serde(default, deserialize_with = "given")]
    byte_stride: Option<Whole>,
    #[serde(default)]
    extensions: Object<Extensions>,
}

impl BufferView {
    /// `buffers` has the length of each, and whether its data is in this file
    fn checked(self, buffers: &[(usize, bool)], body: &[u8]) -> Option<View> {
        let &(most, is_own) = buffers.get(self.buffer.0)?;
        if self.buffer.0 > 0 || !is_own || body.is_empty() {
            // a packed view may have plain data too, but its buffer stands empty when the file has
            // none
            return Some(if self.extensions.0.is_packed() {
                View::Packed
            } else {
                View::OtherFile
            });
        }
        let start = self.byte_offset.map_or(0, |n| n.0);
        let len = self.byte_length?.0;
        if start > most || len > most - start {
            return None;
        }
        Some(View::Bytes {
            start,
            len,
            stride: self.byte_stride.map(|n| n.0),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    #[serde(default, deserialize_with = "given")]
    buffer_view: Option<Whole>,
    #[serde(default, deserialize_with = "given")]
    byte_offset: Option<Whole>,
    component_type: Option<Whole>,
    count: Option<Whole>,
    #[serde(rename = "type")]
    width: Option<String>,
    #[serde(default)]
    normalized: bool,
    sparse: Option<Anything>,
}

impl Accessor {
    fn checked(self, views: &[View]) -> Option<Run> {
        if self.sparse.is_some() {
            return Some(Run::Patched);
        }
        let Some(view) = self.buffer_view else {
            return Some(Run::Nothing);
        };
        let view = views.get(view.0)?;
        let (width, run): (_, fn(Rows) -> Run) = match self.width?.as_str() {
            "SCALAR" => (1, Run::Numbers),
            "VEC3" => (3, Run::Places),
            _ => return Some(Run::Other),
        };
        let kind = NumberKind::from_code(self.component_type?.0)?;
        // these have no largest number to be a share of
        if self.normalized && matches!(kind, NumberKind::Unsigned32 | NumberKind::Float32) {
            return None;
        }
        let count = self.count?.0;
        let skip = self.byte_offset.map_or(0, |n| n.0);
        let (start, len, stride) = match *view {
            View::Packed => return Some(Run::Packed),
            View::OtherFile => return Some(Run::OtherFile),
            View::Bytes { start, len, stride } => (start, len, stride),
        };
        let size = width * kind.bytes();
        let stride = stride.unwrap_or(size);
        // the first check keeps the product small, whatever the file says
        if count == 0 || count > len || !(size..=252).contains(&stride) || skip > len {
            return None;
        }
        if (count - 1) * stride + size > len - skip {
            return None;
        }
        Some(run(Rows {
            start: start + skip,
            stride,
            count,
            kind,
            are_shares: self.normalized,
        }))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Material {
    #[serde(default)]
    extensions: Object<Extensions>,
    #[serde(default, deserialize_with = "given")]
    pbr_metallic_roughness: Option<Object<Roughness>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Roughness {
    base_color_texture: Option<Anything>,
    #[serde(default, deserialize_with = "given")]
    base_color_factor: Option<[f64; 4]>,
}

impl Material {
    /// The plain color, or nothing inside if a picture or an older way of mixing colors gives it
    fn color(self) -> Option<Option<Color>> {
        if self.extensions.0.gloss.is_some() {
            return Some(None);
        }
        let look = self.pbr_metallic_roughness.unwrap_or_default().0;
        if look.base_color_texture.is_some() {
            return Some(None);
        }
        let [red, green, blue, _] = look.base_color_factor.unwrap_or([1.0; 4]);
        // apps round, so a number may lie a little outside
        let part = |x: f64| (-0.001..=1.001).contains(&x).then(|| on_screen(x));
        Some(Some(Color {
            red: part(red)?,
            green: part(green)?,
            blue: part(blue)?,
        }))
    }
}

/// A part of a color as screens take it. The file counts light, while screens follow the eye
fn on_screen(light: f64) -> u8 {
    let x = light.clamp(0.0, 1.0);
    let seen = if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * trig::pow(x, 1.0 / 2.4) - 0.055
    };
    (seen * 255.0).round() as u8
}

#[derive(Deserialize)]
struct MeshEntry {
    #[serde(default)]
    name: String,
    #[serde(default)]
    weights: Vec<f64>,
    primitives: Vec<Object<Primitive>>,
}

#[derive(Deserialize)]
struct Primitive {
    #[serde(default, deserialize_with = "given")]
    mode: Option<Whole>,
    #[serde(default)]
    attributes: Option<Object<Attributes>>,
    #[serde(default, deserialize_with = "given")]
    indices: Option<Whole>,
    #[serde(default, deserialize_with = "given")]
    material: Option<Whole>,
    #[serde(default)]
    extensions: Object<Extensions>,
}

#[derive(Deserialize)]
struct Attributes {
    #[serde(rename = "POSITION")]
    places: Option<Whole>,
    #[serde(rename = "COLOR_0")]
    colors: Option<Anything>,
}

impl MeshEntry {
    fn checked(self, runs: &[Run], colors: &[Option<Color>]) -> Option<Mesh> {
        let groups = self.primitives.into_iter();
        let groups: Option<Vec<_>> = groups.map(|p| p.0.checked(runs, colors)).collect();
        Some(Mesh {
            name: name_of(&self.name),
            is_mixed: is_mixed(&self.weights),
            groups: groups?.into_iter().flatten().collect(),
        })
    }
}

/// Whether one of the shapes that a mesh can blend into has a share
fn is_mixed(weights: &[f64]) -> bool {
    weights.iter().any(|&w| w != 0.0)
}

impl Primitive {
    /// The triangles of the group, or nothing inside for points and lines
    fn checked(self, runs: &[Run], colors: &[Option<Color>]) -> Option<Option<Group>> {
        let way = match self.mode.map_or(4, |m| m.0) {
            0..=3 => return Some(None),
            4 => Way::Threes,
            5 => Way::Strip,
            6 => Way::Fan,
            _ => return None,
        };
        let attributes = self.attributes?.0;
        let places = attributes.places?.0;
        runs.get(places)?;
        let order = self.indices.map(|n| n.0);
        // rows that cannot be read are refused where the scene uses them
        if let Run::Numbers(rows) | Run::Places(rows) = runs.get(order.unwrap_or(places))?
            && (way == Way::Threes && rows.count % 3 != 0 || rows.count < 3)
        {
            return None;
        }
        let material = match self.material {
            Some(m) => *colors.get(m.0)?,
            None => None,
        };
        // colors of single corners tint the material
        let color = material.filter(|_| attributes.colors.is_none());
        Some(Some(Group {
            places,
            order,
            way,
            color,
            is_packed: self.extensions.0.draco.is_some(),
        }))
    }
}
