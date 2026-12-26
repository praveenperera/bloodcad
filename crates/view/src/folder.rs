//! Folders with a `parts.json`, which says where each mesh belongs

use std::fs;
use std::path::{Component, Path};

use feruscad_kernel::{Affine, Color, V3, v3};
use feruscad_view::{Bed, PlateSpot, ViewerRole};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::program::{FaceColor, Loaded, ProgramError, facets_of};

/// Why a folder with a `parts.json` cannot be shown
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub(crate) enum FolderError {
    #[error("parts.json cannot be read: {0}")]
    Unfit(String),
    #[error("parts.json is not a version 1 list of printable parts in mm")]
    NotParts,
    #[error("{0} has neither one mesh with its sha256 nor bodies in parts.json")]
    NoBodies(String),
    #[error("{0} has a color in parts.json that is not like #1E90FF")]
    BadColor(String),
    #[error("{0} is not a file inside of the folder")]
    Outside(String),
    #[error("the mesh of {0} is not the one that parts.json describes")]
    ChangedMesh(String),
    #[error("there is no plate {0}")]
    NoSuchPlate(u64),
    #[error("a plate names {0}, which is not a part")]
    MissingPart(String),
    #[error("{0} has a transform that is not a plain move and turn")]
    BadPlace(String),
    #[error("{0} prints, and it has no print_transform in parts.json")]
    NoPrint(String),
    #[error("{0} is a reference part, which has no print_transform")]
    NeverPrints(String),
    #[error("{0} is a reference part, which has a color of its own and no filament")]
    HasFilament(String),
    #[error("{0} prints, so its color belongs to its material")]
    HasColor(String),
    #[error("{0} is on a plate, and a reference part is not printed")]
    OnPlate(String),
    #[error("the faces that parts.json lists for {0} are not in its mesh")]
    BadFaces(String),
}

/// The fields of `parts.json` that a picture needs
#[derive(Deserialize)]
struct PartList {
    format: String,
    version: u64,
    unit: String,
    model: Option<String>,
    bed_mm: BedFile,
    parts: Vec<PartFile>,
    plates: Vec<PlateFile>,
}

#[derive(Deserialize)]
struct BedFile {
    width: f64,
    depth: f64,
}

/// A list that says nothing about it only has parts that print
#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    #[default]
    Printed,
    Reference,
}

/// A part has either a mesh of its own, or bodies. One that nobody prints has no `print_transform`, and a
/// color for all of it
#[derive(Deserialize)]
struct PartFile {
    id: String,
    #[serde(default)]
    role: Role,
    color: Option<String>,
    mesh: Option<String>,
    sha256: Option<String>,
    material: Option<MaterialFile>,
    #[serde(default)]
    faces: Vec<FacesFile>,
    bodies: Option<Vec<BodyFile>>,
    print_transform: Option<Vec<f64>>,
    assembly_transform: Vec<f64>,
}

impl PartFile {
    fn has_filament(&self) -> bool {
        let bodies = self.bodies.iter().flatten();
        self.material.is_some()
            || !self.faces.is_empty()
            || bodies
                .into_iter()
                .any(|b| b.material.is_some() || !b.faces.is_empty())
    }
}

#[derive(Deserialize)]
struct BodyFile {
    id: String,
    mesh: String,
    sha256: String,
    material: Option<MaterialFile>,
    #[serde(default)]
    faces: Vec<FacesFile>,
}

#[derive(Deserialize)]
struct FacesFile {
    material: MaterialFile,
    first: usize,
    count: usize,
}

#[derive(Deserialize)]
struct MaterialFile {
    color: Option<String>,
}

impl MaterialFile {
    fn shown(&self, name: &str) -> Result<Option<Color>, FolderError> {
        let color = self.color.as_ref().map(|c| c.parse()).transpose();
        color.map_err(|_| FolderError::BadColor(name.to_owned()))
    }
}

#[derive(Deserialize)]
struct PlateFile {
    number: u64,
    parts: Vec<String>,
}

/// A turn and a move that keep the shape of a part: where the x, y and z directions go, and the move
#[derive(Clone, Copy)]
struct Place([V3; 4]);

impl Place {
    fn new(numbers: &[f64]) -> Option<Self> {
        let columns = numbers
            .as_chunks::<3>()
            .0
            .iter()
            .map(|[x, y, z]| v3(*x, *y, *z));
        let columns: Vec<V3> = columns.collect();
        let columns: [V3; 4] = columns.try_into().ok()?;
        let [a, b, c, by] = columns;
        let is_place = numbers.len() == 12 && columns.iter().all(|p| p.is_in_reach());
        let off =
            (a.cross(b) - c).len() + (a.len() - 1.0).abs() + (b.len() - 1.0).abs() + a.dot(b).abs();
        (is_place && off < 1e-6).then_some(Self([a, b, c, by]))
    }

    fn apply(self, p: V3) -> V3 {
        let Self([a, b, c, by]) = self;
        a * p.x + b * p.y + c * p.z + by
    }

    fn to_affine(self) -> Affine {
        let Self([x, y, z, origin]) = self;
        Affine { x, y, z, origin }
    }
}

/// One loaded body together with its assembled and build-plate transforms
pub(crate) struct Placed {
    pub loaded: Loaded,
    pub assembled: Affine,
    pub role: ViewerRole,
}

/// A part of a folder with its two places
struct Item {
    id: String,
    bodies: Vec<Loaded>,
    /// None for a part that nobody prints
    on_bed: Option<Place>,
    assembled: Place,
}

impl Item {
    fn placed(&self, at: Place) -> impl Iterator<Item = Loaded> {
        self.bodies.iter().map(move |b| {
            let facets = b.facets.iter().map(|t| t.map(|p| at.apply(p)));
            Loaded {
                facets: facets.collect(),
                ..b.clone()
            }
        })
    }
}

/// The parts of a folder, read and checked
pub(crate) struct PartSet {
    pub model: String,
    pub bed: Bed,
    items: Vec<Item>,
    plates: Vec<PlateFile>,
}

impl PartSet {
    /// Reads `parts.json` and the meshes that it names. What a part that nobody prints has of a print is
    /// refused, whatever is to be shown
    pub fn read(folder: &Path) -> Result<Self, ProgramError> {
        let text = read(&folder.join("parts.json"))?;
        let list: PartList =
            serde_json::from_slice(&text).map_err(|e| FolderError::Unfit(e.to_string()))?;
        if list.format != "printable-parts" || list.version != 1 || list.unit != "mm" {
            return Err(FolderError::NotParts.into());
        }
        if list.parts.is_empty() {
            return Err(FolderError::NotParts.into());
        }
        let bed = Bed::new(list.bed_mm.width, list.bed_mm.depth);
        let bed = bed.map_err(|_| FolderError::NotParts)?;
        let mut items = Vec::with_capacity(list.parts.len());
        for part in list.parts {
            let place = |numbers: &[f64]| {
                Place::new(numbers).ok_or_else(|| FolderError::BadPlace(part.id.clone()))
            };
            let on_bed = match (part.role, &part.print_transform) {
                (Role::Reference, None) => None,
                (Role::Reference, Some(_)) => return Err(FolderError::NeverPrints(part.id).into()),
                (Role::Printed, Some(numbers)) => Some(place(numbers)?),
                (Role::Printed, None) => return Err(FolderError::NoPrint(part.id).into()),
            };
            let assembled = place(&part.assembly_transform)?;
            items.push(Item {
                id: part.id.clone(),
                bodies: read_bodies(folder, part)?,
                on_bed,
                assembled,
            });
        }
        let is_bought = |id: &&String| items.iter().any(|i| i.id == **id && i.on_bed.is_none());
        let mut laid = list.plates.iter().flat_map(|p| &p.parts);
        if let Some(id) = laid.find(is_bought) {
            return Err(FolderError::OnPlate(id.clone()).into());
        }
        Ok(Self {
            model: list.model.unwrap_or_else(|| "project".to_owned()),
            bed,
            items,
            plates: list.plates,
        })
    }

    /// How many plates there are
    pub fn plate_count(&self) -> usize {
        self.plates.len()
    }

    /// How many logical parts there are (each multi-body part counts once)
    pub fn part_count(&self) -> usize {
        self.items.len()
    }

    /// All parts where they belong in the finished object
    pub fn assembled(&self) -> Vec<Loaded> {
        self.items
            .iter()
            .flat_map(|i| i.placed(i.assembled))
            .collect()
    }

    /// All parts with both their assembled and build-plate placements, for the 3D HTML viewer
    pub fn placed(&self) -> Vec<Placed> {
        let mut list = Vec::new();
        for item in &self.items {
            let role = item.on_bed.map_or(ViewerRole::Reference, |on_bed| {
                let mut plates = self.plates.iter();
                let own = plates.find(|p| p.parts.contains(&item.id));
                let number = own.and_then(|p| usize::try_from(p.number).ok());
                ViewerRole::Printed(number.map(|plate| PlateSpot {
                    plate,
                    place: on_bed.to_affine(),
                }))
            });
            let assembled = item.assembled.to_affine();
            for body in &item.bodies {
                list.push(Placed {
                    loaded: body.clone(),
                    assembled,
                    role,
                });
            }
        }
        list
    }

    /// The parts of a plate where they are printed
    pub fn on_plate(&self, number: u64) -> Result<Vec<Loaded>, FolderError> {
        let mut list = Vec::new();
        for plate in self.plates.iter().filter(|p| p.number == number) {
            for id in &plate.parts {
                let before = list.len();
                for item in self.items.iter().filter(|i| i.id == *id) {
                    let on_bed = item.on_bed;
                    let on_bed = on_bed.ok_or_else(|| FolderError::OnPlate(id.clone()))?;
                    list.extend(item.placed(on_bed));
                }
                if list.len() == before {
                    return Err(FolderError::MissingPart(id.clone()));
                }
            }
        }
        if list.is_empty() {
            return Err(FolderError::NoSuchPlate(number));
        }
        Ok(list)
    }
}

fn read(path: &Path) -> Result<Vec<u8>, ProgramError> {
    fs::read(path).map_err(|e| ProgramError::file(path, e))
}

/// The bodies of a part. One that prints has the colors of its materials, and any other one the color of the
/// part
fn read_bodies(folder: &Path, part: PartFile) -> Result<Vec<Loaded>, ProgramError> {
    let id = part.id.clone();
    let look = match (part.role, part.color.as_deref()) {
        (Role::Printed, Some(_)) => return Err(FolderError::HasColor(id).into()),
        (Role::Printed, None) => return read_meshes(folder, id, part),
        (Role::Reference, _) if part.has_filament() => {
            return Err(FolderError::HasFilament(id).into());
        }
        (Role::Reference, look) => look.map(str::parse).transpose(),
    };
    let look: Option<Color> = look.map_err(|_| FolderError::BadColor(id.clone()))?;
    let bodies = read_meshes(folder, id, part)?.into_iter();
    Ok(bodies.map(|b| Loaded { color: look, ..b }).collect())
}

fn read_meshes(folder: &Path, id: String, part: PartFile) -> Result<Vec<Loaded>, ProgramError> {
    match (part.mesh, part.sha256, part.bodies) {
        (Some(mesh), Some(sha256), None) => {
            let body = BodyFile {
                id: id.clone(),
                mesh,
                sha256,
                material: part.material,
                faces: part.faces,
            };
            Ok(vec![read_body(folder, body, id, None)?])
        }
        (None, None, Some(bodies)) if !bodies.is_empty() => {
            let bodies = bodies.into_iter().map(|b| {
                let name = format!("{id}.{}", b.id);
                read_body(folder, b, name, Some(id.clone()))
            });
            bodies.collect()
        }
        _ => Err(FolderError::NoBodies(id).into()),
    }
}

fn read_body(
    folder: &Path,
    body: BodyFile,
    name: String,
    owner: Option<String>,
) -> Result<Loaded, ProgramError> {
    let path = Path::new(&body.mesh);
    // a list has no business to name files elsewhere
    let is_inside =
        !body.mesh.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)));
    if !is_inside {
        return Err(FolderError::Outside(body.mesh).into());
    }
    let bytes = read(&folder.join(path))?;
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest != body.sha256 {
        return Err(FolderError::ChangedMesh(name).into());
    }
    let color = match &body.material {
        Some(m) => m.shown(&name)?,
        None => None,
    };
    let facets = facets_of(&name, &bytes)?;
    // the ranges go up and do not meet, so none has a triangle twice
    let mut end = 0;
    let mut faces = Vec::new();
    for f in &body.faces {
        let bad = || FolderError::BadFaces(name.clone());
        let after = f.first.checked_add(f.count).ok_or_else(bad)?;
        if f.first < end || after > facets.len() {
            return Err(bad().into());
        }
        end = after;
        if let Some(color) = f.material.shown(&name)? {
            faces.push(FaceColor {
                of: f.first..after,
                color,
            });
        }
    }
    Ok(Loaded {
        name,
        owner,
        facets,
        color,
        faces,
    })
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{BoxPosition, FileMesh, block};
    use serde_json::{Value, json};
    use tempfile::TempDir;

    use super::*;

    const STILL: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

    fn cube(size: f64) -> Vec<u8> {
        let corner = BoxPosition::Corner(v3(0.0, 0.0, 0.0));
        let solid = block(v3(size, size, size), corner).unwrap();
        FileMesh::new(&[solid]).unwrap().to_stl()
    }

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Two cubes, on two plates and side by side in the finished object
    struct Set {
        folder: TempDir,
        list: Value,
    }

    impl Set {
        fn new(one: &[u8], two: &[u8]) -> Self {
            let folder = tempfile::tempdir().unwrap();
            fs::write(folder.path().join("one.stl"), one).unwrap();
            fs::write(folder.path().join("two.stl"), two).unwrap();
            // a quarter turn, and a move of 30 mm
            let turned = [0, 1, 0, -1, 0, 0, 0, 0, 1, 30, 0, 0];
            let list = json!({
                "format": "printable-parts",
                "version": 1,
                "unit": "mm",
                "model": "pair",
                "bed_mm": { "width": 200, "depth": 100 },
                "parts": [
                    {
                        "id": "one", "mesh": "one.stl", "sha256": sha256(one),
                        "print_transform": STILL, "assembly_transform": STILL,
                    },
                    {
                        "id": "two", "mesh": "two.stl", "sha256": sha256(two),
                        "print_transform": STILL, "assembly_transform": turned,
                    },
                ],
                "plates": [
                    { "number": 1, "name": "a", "parts": ["one"] },
                    { "number": 2, "name": "b", "parts": ["two"] },
                ],
            });
            Self { folder, list }
        }

        /// The same set with the first part in two bodies, one of them in a color
        fn with_bodies(mut self) -> Self {
            let parts = self.list["parts"].as_array().unwrap();
            let [one, two] = [0, 1].map(|i| parts[i]["sha256"].clone());
            let part = self.list["parts"][0].as_object_mut().unwrap();
            part.remove("mesh");
            part.remove("sha256");
            let blue = json!({ "slot": 2, "color": "#1e90FF" });
            let left = json!({ "id": "left", "mesh": "one.stl", "sha256": one, "material": blue });
            let right = json!({ "id": "right", "mesh": "two.stl", "sha256": two });
            part.insert("bodies".to_owned(), json!([left, right]));
            self
        }

        fn read(&self) -> Result<PartSet, ProgramError> {
            let path = self.folder.path().join("parts.json");
            fs::write(path, self.list.to_string()).unwrap();
            PartSet::read(self.folder.path())
        }

        /// Why the list is refused after a change at a place in it
        fn refused(mut self, place: &str, value: Value) -> FolderError {
            *self.list.pointer_mut(place).unwrap() = value;
            self.reason()
        }

        fn reason(&self) -> FolderError {
            match self.read().map(|_| ()) {
                Err(ProgramError::Folder(why)) => why,
                other => panic!("{other:?}"),
            }
        }
    }

    fn pair() -> Set {
        Set::new(&cube(10.0), &cube(20.0))
    }

    fn names(list: &[Loaded]) -> Vec<&str> {
        list.iter().map(|l| l.name.as_str()).collect()
    }

    /// The lowest and the highest corner of a mesh
    fn ends(l: &Loaded) -> [V3; 2] {
        let points = l.facets.as_flattened().iter().copied();
        let low = points.clone().reduce(V3::low).unwrap();
        [low, points.reduce(V3::high).unwrap()]
    }

    #[test]
    fn a_folder_is_shown_assembled_or_by_plate() {
        let set = pair().read().unwrap();
        assert_eq!((set.model.as_str(), set.plate_count()), ("pair", 2));
        assert_eq!(set.bed, Bed::new(200.0, 100.0).unwrap());
        let whole = set.assembled();
        assert_eq!(names(&whole), ["one", "two"]);
        // a quarter turn puts the cube of 20 to the left of x = 30
        assert_eq!(ends(&whole[1]), [v3(10.0, 0.0, 0.0), v3(30.0, 20.0, 20.0)]);
        let plate = set.on_plate(2).unwrap();
        assert_eq!(names(&plate), ["two"]);
        assert_eq!(ends(&plate[0]), [v3(0.0, 0.0, 0.0), v3(20.0, 20.0, 20.0)]);
        assert_eq!(set.on_plate(3).unwrap_err(), FolderError::NoSuchPlate(3));
    }

    #[test]
    fn a_list_that_does_not_fit_its_files_is_refused_by_name() {
        let two = || "two".to_owned();
        let set = pair();
        fs::write(set.folder.path().join("two.stl"), cube(10.0)).unwrap();
        assert_eq!(set.reason(), FolderError::ChangedMesh(two()));
        for (place, value) in [
            ("/format", json!("other")),
            ("/version", json!(2)),
            ("/unit", json!("in")),
            ("/parts", json!([])),
            ("/bed_mm/width", json!(0)),
            ("/bed_mm/depth", json!(1.1e6)),
        ] {
            assert_eq!(
                pair().refused(place, value),
                FolderError::NotParts,
                "{place}"
            );
        }
        let unfit = pair().refused("/plates", json!("one"));
        assert!(matches!(unfit, FolderError::Unfit(_)));
        // a mirror, another size, and a number too few
        for (i, x) in [(8, -1.0), (0, 1.1), (9, 1.1e6)] {
            let place = format!("/parts/1/print_transform/{i}");
            assert_eq!(
                pair().refused(&place, json!(x)),
                FolderError::BadPlace(two())
            );
        }
        // the bed comes before any mesh is read
        let mut both = pair();
        both.list["bed_mm"]["width"] = json!(0);
        both.list["parts"][0]["mesh"] = json!("missing.stl");
        assert_eq!(both.reason(), FolderError::NotParts);
        let few = pair().refused("/parts/1/assembly_transform", json!(STILL[..11]));
        assert_eq!(few, FolderError::BadPlace(two()));
        let more = STILL.iter().chain(&[0.0]).copied().collect::<Vec<f64>>();
        let many = pair().refused("/parts/1/assembly_transform", json!(more));
        assert_eq!(many, FolderError::BadPlace(two()));
        for path in ["../two.stl", "/two.stl", "", "."] {
            let elsewhere = pair().refused("/parts/1/mesh", json!(path));
            assert_eq!(elsewhere, FolderError::Outside(path.to_owned()));
        }
        let mut both = pair();
        both.list["parts"][1]["bodies"] = json!([]);
        assert_eq!(both.reason(), FolderError::NoBodies(two()));
        // a name is looked up when its plate is asked for
        let mut strange = pair();
        strange.list["plates"][1]["parts"] = json!(["three"]);
        let missing = strange.read().unwrap().on_plate(2).unwrap_err();
        assert_eq!(missing, FolderError::MissingPart("three".to_owned()));
    }

    #[test]
    fn bodies_of_one_part_are_read_apart_each_in_the_color_of_its_filament() {
        let blue = "#1E90FF".parse().ok();
        let all = pair().with_bodies().read().unwrap().assembled();
        assert_eq!(names(&all), ["one.left", "one.right", "two"]);
        let colors: Vec<Option<Color>> = all.iter().map(|l| l.color).collect();
        assert_eq!(colors, [blue, None, None]);
        assert_eq!(ends(&all[1])[1].x, 20.0);
        let owners: Vec<Option<&str>> = all.iter().map(|l| l.owner.as_deref()).collect();
        assert_eq!(owners, [Some("one"), Some("one"), None]);

        // the last two triangles of the first cube have a filament of their own
        let red = json!({ "slot": 3, "color": "#C01020" });
        let faces =
            |first: u64, count: u64| json!([{ "material": red, "first": first, "count": count }]);
        let mut striped = pair().with_bodies();
        striped.list["parts"][0]["bodies"][0]["faces"] = faces(10, 2);
        let all = striped.read().unwrap().assembled();
        let color = "#C01020".parse().unwrap();
        assert_eq!(all[0].faces, [FaceColor { of: 10..12, color }]);
        assert!(all[1].faces.is_empty());
        let left = || "one.left".to_owned();
        for (first, count) in [(10, 3), (13, 0), (1, u64::MAX)] {
            striped.list["parts"][0]["bodies"][0]["faces"] = faces(first, count);
            assert_eq!(striped.reason(), FolderError::BadFaces(left()));
        }
        let twice = json!([faces(10, 2)[0], faces(10, 2)[0]]);
        striped.list["parts"][0]["bodies"][0]["faces"] = twice;
        assert_eq!(striped.reason(), FolderError::BadFaces(left()));
        let place = "/parts/0/bodies/0/material/color";
        let named = pair().with_bodies().refused(place, json!("blue"));
        assert_eq!(named, FolderError::BadColor(left()));
        let none = pair().with_bodies().refused("/parts/0/bodies", json!([]));
        assert_eq!(none, FolderError::NoBodies("one".to_owned()));
    }

    /// The pair, whose second part is bought
    fn with_motor() -> Set {
        let mut set = pair();
        let part = set.list["parts"][1].as_object_mut().unwrap();
        part.insert("role".to_owned(), json!("reference"));
        part.insert("color".to_owned(), json!("#D4AF37"));
        part.remove("print_transform");
        set.list["plates"].as_array_mut().unwrap().pop();
        set
    }

    #[test]
    fn a_reference_part_has_its_color_and_nothing_of_a_print() {
        let two = || "two".to_owned();
        let read = with_motor().read().unwrap();
        assert_eq!(read.assembled()[1].color, "#D4AF37".parse().ok());
        let roles: Vec<ViewerRole> = read.placed().iter().map(|p| p.role).collect();
        assert!(
            matches!(
                roles[..],
                [ViewerRole::Printed(Some(_)), ViewerRole::Reference]
            ),
            "{roles:?}"
        );

        // also one that bends the part
        for numbers in [json!(STILL), json!([1.0])] {
            let mut turned = with_motor();
            turned.list["parts"][1]["print_transform"] = numbers;
            assert_eq!(turned.reason(), FolderError::NeverPrints(two()));
        }
        // whoever reads the list hears of it, and not only who asks for that plate
        let mut laid = with_motor();
        laid.list["plates"][0]["parts"] = json!(["one", "two"]);
        assert_eq!(laid.reason(), FolderError::OnPlate(two()));

        let blue = json!({ "slot": 2, "color": "#1E90FF" });
        let mut inked = with_motor();
        inked.list["parts"][1]["material"] = blue.clone();
        assert_eq!(inked.reason(), FolderError::HasFilament(two()));
        let mut striped = with_motor();
        striped.list["parts"][1]["faces"] = json!([{ "material": blue, "first": 0, "count": 2 }]);
        assert_eq!(striped.reason(), FolderError::HasFilament(two()));
        let mut body = with_motor();
        let part = body.list["parts"][1].as_object_mut().unwrap();
        let (mesh, sum) = (part.remove("mesh"), part.remove("sha256"));
        let rotor = json!({ "id": "rotor", "mesh": mesh, "sha256": sum, "material": blue });
        part.insert("bodies".to_owned(), json!([rotor]));
        assert_eq!(body.reason(), FolderError::HasFilament(two()));

        // the color of a part that prints is in its material, whether it is one or not
        for color in ["#1E90FF", "blue"] {
            let mut painted = pair();
            painted.list["parts"][0]["color"] = json!(color);
            assert_eq!(painted.reason(), FolderError::HasColor("one".to_owned()));
        }
        let bad = with_motor().refused("/parts/1/color", json!("gold"));
        assert_eq!(bad, FolderError::BadColor(two()));
    }

    #[test]
    fn faces_keep_their_triangles_when_the_mesh_leaves_some_out() {
        // a triangle whose corners are all one, before the others
        let whole = cube(10.0);
        let mut one = whole[..84].to_vec();
        one[80] += 1;
        one.extend([0; 50]);
        one.extend(&whole[84..]);
        let mut set = Set::new(&one, &cube(20.0));
        let material = json!({ "slot": 3, "color": "#C01020" });
        let faces = json!([{ "material": material, "first": 11, "count": 2 }]);
        set.list["parts"][0]["faces"] = faces;
        let (mesh, faces) = set.read().unwrap().assembled()[0].mesh().unwrap();
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(faces[0].of, 10..12);
    }
}
