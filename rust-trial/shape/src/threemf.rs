//! `print/threemf.blood` for parts of one body without a filament, and the ZIP container around it

use crate::mesh::Mesh;
use crate::project::{Plate, Pose, Project, STILL};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use kernel::{Bounds, FileError, V3};
use std::io::Write;

const PLATES_MARK: &str = " <metadata name=\"orca_published\">1</metadata>\n <metadata name=\"orca_published_keys\">[]</metadata>\n <metadata name=\"orca_published_config\">wipe_tower_rotation_angle = 0\n</metadata>\n";
const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\n <Default Extension=\"config\" ContentType=\"application/xml\"/>\n</Types>\n";
const RELATIONSHIPS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n <Relationship Id=\"model\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\" Target=\"/3D/3dmodel.model\"/>\n</Relationships>\n";

/// A file to save, by its path inside the output folder
pub type File = (String, Vec<u8>);

/// The three texts of a file while they grow
struct Sheets {
    count: usize,
    model: String,
    items: String,
    names: String,
}

impl Sheets {
    fn open(marks: &str) -> Sheets {
        let model = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n <metadata name=\"Application\">BloodCAD</metadata>\n{marks} <resources>\n"
        );
        let names = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n".into();
        Sheets { count: 0, model, items: String::new(), names }
    }
    /// Adds the parts of a plate as separate objects and gives their numbers
    fn push_plate(&mut self, plate: &Plate, middle: &Pose) -> Result<Vec<usize>, FileError> {
        let mut objects = vec![];
        for part in &plate.parts {
            self.count += 1;
            let (count, id) = (self.count, &part.id);
            push_mesh(&mut self.model, count, id, &part.mesh);
            push_item(&mut self.items, count, &part.on_plate.then(middle)?);
            self.names.push_str(&format!(" <object id=\"{count}\">\n  <metadata key=\"name\" value=\"{id}\"/>\n"));
            push_body_name(&mut self.names, count, id);
            self.names.push_str(" </object>\n");
            objects.push(count);
        }
        Ok(objects)
    }
    fn package(mut self, path: String) -> Result<File, FileError> {
        self.model.push_str(" </resources>\n <build>\n");
        self.model.push_str(&self.items);
        self.model.push_str(" </build>\n</model>\n");
        self.names.push_str("</config>\n");
        let archive = packed(&[
            ("[Content_Types].xml", CONTENT_TYPES),
            ("_rels/.rels", RELATIONSHIPS),
            ("3D/3dmodel.model", &self.model),
            ("Metadata/model_settings.config", &self.names),
        ])?;
        Ok((path, archive))
    }
}

impl Project {
    /// All plates in one file named by the project, each plate in a file, and the finished object
    pub fn threemf_files(&self) -> Result<Vec<File>, FileError> {
        let mut files = vec![self.project_file()?];
        for (i, plate) in self.plates.iter().enumerate() {
            let mut sheets = Sheets::open("");
            sheets.push_plate(plate, &self.middle(0, 0)?)?;
            files.push(sheets.package(format!("plate-{}.3mf", i + 1))?);
        }
        files.push(self.assembly_file()?);
        Ok(files)
    }
    /// The middle of the bed at a place in the grid of plates that OrcaSlicer shows, with a gap of a fifth
    fn middle(&self, column: usize, row: usize) -> Result<Pose, FileError> {
        Pose::moved((0.5 + 1.2 * column as f64) * self.bed.width, (0.5 - 1.2 * row as f64) * self.bed.depth, 0.0)
    }
    fn project_file(&self) -> Result<File, FileError> {
        let mut sheets = Sheets::open(PLATES_MARK);
        let mut plates = String::new();
        let mut columns = 1;
        while columns * columns < self.plates.len() {
            columns += 1;
        }
        for (i, plate) in self.plates.iter().enumerate() {
            let objects = sheets.push_plate(plate, &self.middle(i % columns, i / columns)?)?;
            let (number, name) = (i + 1, escaped(&plate.name));
            plates.push_str(&format!(" <plate>\n  <metadata key=\"plater_id\" value=\"{number}\"/>\n  <metadata key=\"plater_name\" value=\"{name}\"/>\n"));
            for object in objects {
                plates.push_str(&format!("  <model_instance>\n   <metadata key=\"object_id\" value=\"{object}\"/>\n   <metadata key=\"instance_id\" value=\"0\"/>\n  </model_instance>\n"));
            }
            plates.push_str(" </plate>\n");
        }
        sheets.names.push_str(&plates);
        sheets.package(format!("{}.3mf", self.id))
    }
    /// One object made of all parts, since a slicer drops separate objects onto the bed one by one
    fn assembly_file(&self) -> Result<File, FileError> {
        let mut sheets = Sheets::open("");
        let mut components = String::new();
        let mut part_names = String::new();
        let mut corners: Vec<V3> = vec![];
        for part in self.plates.iter().flat_map(|p| &p.parts) {
            sheets.count += 1;
            push_mesh(&mut sheets.model, sheets.count, &part.id, &part.mesh);
            push_component(&mut components, sheets.count, &part.in_assembly);
            push_body_name(&mut part_names, sheets.count, &part.id);
            corners.extend(part.placed_corners(&part.in_assembly));
        }
        let whole = sheets.count + 1;
        sheets.model.push_str(&format!("  <object id=\"{whole}\" type=\"model\" name=\"assembly\">\n   <components>\n{components}   </components>\n  </object>\n"));
        let room = Bounds::of(&corners);
        let middle = room.low.plus(room.high).times(0.5);
        let place = Pose::moved(self.bed.width / 2.0 - middle.x, self.bed.depth / 2.0 - middle.y, -room.low.z)?;
        push_item(&mut sheets.items, whole, &STILL.then(&place)?);
        sheets.names.push_str(&format!(
            " <object id=\"{whole}\">\n  <metadata key=\"name\" value=\"assembly\"/>\n{part_names} </object>\n"
        ));
        sheets.package("assembly.3mf".into())
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn push_mesh(out: &mut String, number: usize, id: &str, mesh: &Mesh) {
    use std::fmt::Write as _;
    // ids have no characters that XML would need to escape
    out.push_str(&format!("  <object id=\"{number}\" type=\"model\" name=\"{id}\">\n   <mesh>\n    <vertices>\n"));
    for p in &mesh.points {
        let (x, y, z) = (p.x as f32, p.y as f32, p.z as f32);
        // writing into a string cannot fail
        let _ = writeln!(out, "     <vertex x=\"{x:?}\" y=\"{y:?}\" z=\"{z:?}\"/>");
    }
    out.push_str("    </vertices>\n    <triangles>\n");
    for [a, b, c] in &mesh.triangles {
        let _ = writeln!(out, "     <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
    }
    out.push_str("    </triangles>\n   </mesh>\n  </object>\n");
}

fn push_item(out: &mut String, object: usize, pose: &Pose) {
    out.push_str(&format!("  <item objectid=\"{object}\" transform=\"{}\"/>\n", transform(pose)));
}
fn push_component(out: &mut String, object: usize, pose: &Pose) {
    out.push_str(&format!("    <component objectid=\"{object}\" transform=\"{}\"/>\n", transform(pose)));
}
fn push_body_name(out: &mut String, object: usize, id: &str) {
    out.push_str(&format!(
        "  <part id=\"{object}\" subtype=\"normal_part\">\n   <metadata key=\"name\" value=\"{id}\"/>\n  </part>\n"
    ));
}

fn transform(p: &Pose) -> String {
    let trimmed = |n: f64| format!("{n:.12}").trim_end_matches('0').trim_end_matches('.').to_string();
    p.numbers().map(trimmed).join(" ")
}

/// A ZIP archive without dates. The texts are small enough for its 32-bit sizes, which is checked
fn packed(files: &[(&str, &str)]) -> Result<Vec<u8>, FileError> {
    let mut out = vec![];
    let mut list = vec![];
    let small = |n: usize| u32::try_from(n).map_err(|_| FileError::TooLarge);
    for (path, text) in files {
        let mut encoder = DeflateEncoder::new(Vec::with_capacity(text.len() / 8), Compression::default());
        encoder.write_all(text.as_bytes()).map_err(|_| FileError::TooLarge)?;
        let raw = encoder.finish().map_err(|_| FileError::TooLarge)?;
        let mut sum = flate2::Crc::new();
        sum.update(text.as_bytes());
        let mut head = vec![];
        // version 2.0, names in UTF-8, deflated, midnight of 1980-01-01
        for word in [20u16, 0x0800, 8, 0, 33] {
            head.extend_from_slice(&word.to_le_bytes());
        }
        for number in [sum.sum(), small(raw.len())?, small(text.len())?, path.len() as u32] {
            head.extend_from_slice(&number.to_le_bytes());
        }
        list.extend_from_slice(b"PK\x01\x02\x14\x00");
        list.extend_from_slice(&head);
        list.extend_from_slice(&[0; 10]);
        list.extend_from_slice(&small(out.len())?.to_le_bytes());
        list.extend_from_slice(path.as_bytes());
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&head);
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(&raw);
    }
    let start = small(out.len())?;
    out.extend_from_slice(&list);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    }
    for number in [small(list.len())?, start] {
        out.extend_from_slice(&number.to_le_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    Ok(out)
}
