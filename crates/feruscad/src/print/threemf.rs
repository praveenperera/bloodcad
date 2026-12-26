//! 3MF files, which slicers open with every part named, placed and in its filament

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use feruscad_kernel::{Bounds, V3, in_parallel};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

use super::file::File;
use super::material::Material;
use super::mesh::box_of;
use super::pose::Pose;
use super::project::{Body, Part, PartId, Plate, Project, Reference};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::Color;
use crate::text::trimmed;

/// Materials and objects share their numbers, so the list of materials takes the first one if it is
/// there
const PALETTE: u32 = 1;

/// OrcaSlicer 2.5 reads plates only from its own projects and from files with this mark, which it
/// opens as a new project under the user's own printer, filament and process. It wants one setting
/// to be there, and the empty list says that none is applied
const PLATES_MARK: &str = r#" <metadata name="orca_published">1</metadata>
 <metadata name="orca_published_keys">[]</metadata>
"#;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
 <Default Extension="config" ContentType="application/xml"/>
</Types>
"#;

const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="model" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/>
</Relationships>
"#;

/// Adds formatted text to a string, which cannot fail
macro_rules! push {
    ($out:expr, $($text:tt)*) => {
        write!($out, $($text)*).expect("a string takes all text")
    };
}

/// Who a file is for
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    /// OrcaSlicer, which has marks of its own for painted faces
    Orca,
    /// Any slicer, which finds what the 3MF standard gives
    Any,
}

/// The 3MF files of a project
enum Package3mf {
    /// All plates, for OrcaSlicer
    Project,
    /// The plate with this place in the list
    Plate(usize),
    /// The finished object
    Assembly,
}

impl Project {
    /// Writes all plates in one file named by the project, each plate in a file, and the finished
    /// object
    ///
    /// `<name>.3mf` is for OrcaSlicer, which opens it as a new project with all plates.
    /// `plate-1.3mf` and so on have one plate each for any slicer. `assembly.3mf` is for looking at
    /// the fit. Each part is an object named by its id, and the middle of a plate is the middle of
    /// the bed. The same project gives the same bytes. Parts that nobody prints are only in the
    /// assembly
    ///
    /// Filament slots go where OrcaSlicer reads them, for each body. Colors and names go into the
    /// list of materials that the 3MF standard gives, for other programs. Faces with a filament of
    /// their own have it in both ways in `<name>.3mf`, and only in the standard one in the other
    /// files
    pub fn threemf_files(&self) -> Result<Vec<File>> {
        let plates = (0..self.plates().len()).map(Package3mf::Plate);
        let all: Vec<Package3mf> = [Package3mf::Project]
            .into_iter()
            .chain(plates)
            .chain([Package3mf::Assembly])
            .collect();
        // packing takes most of the time of an export
        in_parallel(&all, |which| match *which {
            Package3mf::Project => self.project_file(),
            Package3mf::Plate(i) => {
                let mut package = Package::new(self, "", &[]);
                package.push_plate(&self.plates()[i], self.middle(0, 0)?, Reader::Any)?;
                package.finish(&format!("plate-{}.3mf", i + 1))
            }
            Package3mf::Assembly => self.assembly_file(),
        })
        .into_iter()
        .collect()
    }

    /// The middle of the bed at a place in the grid of plates that OrcaSlicer shows, with a gap of
    /// a fifth
    fn middle(&self, column: usize, row: usize) -> Result<Pose> {
        Pose::moved(
            (0.5 + 1.2 * column as f64) * self.bed.width,
            (0.5 - 1.2 * row as f64) * self.bed.depth,
            0.0,
        )
    }

    /// The marks of the project file
    ///
    /// OrcaSlicer moves a body to the first filament when its slot has none. An entry that says
    /// nothing about a slot makes it add filaments up to there, and leaves those that the user has
    /// as they are. It counts no further than the list of colors, whose values it does not use
    fn marks(&self) -> String {
        let last = self.filaments().last().map_or(1, |m| m.slot);
        let mut out = String::from(PLATES_MARK);
        if last > 1 {
            let before = last - 1;
            push!(
                out,
                " <metadata name=\"orca_published_material_keys\">[{{&quot;slot&quot;:{before}}}]</metadata>\n"
            );
        }
        out += " <metadata name=\"orca_published_config\">wipe_tower_rotation_angle = 0\n";
        if last > 1 {
            let more = ";#FFFFFF".repeat(last as usize - 1);
            push!(out, "filament_colour = #FFFFFF{more}\n");
        }
        out + "</metadata>\n"
    }

    fn project_file(&self) -> Result<File> {
        let mut package = Package::new(self, &self.marks(), &[]);
        let mut plates = String::new();
        let count = self.plates().len();
        let columns = (1..=count).find(|c| c * c >= count).unwrap_or(1);
        for (i, plate) in self.plates().iter().enumerate() {
            let middle = self.middle(i % columns, i / columns)?;
            let objects = package.push_plate(plate, middle, Reader::Orca)?;
            let (number, name) = (i + 1, escaped(&plate.name));
            push!(
                plates,
                " <plate>\n  <metadata key=\"plater_id\" value=\"{number}\"/>\n  <metadata key=\"plater_name\" value=\"{name}\"/>\n"
            );
            for object in objects {
                push!(
                    plates,
                    "  <model_instance>\n   <metadata key=\"object_id\" value=\"{object}\"/>\n   <metadata key=\"instance_id\" value=\"0\"/>\n  </model_instance>\n"
                );
            }
            plates += " </plate>\n";
        }
        package.names += &plates;
        package.finish(&format!("{}.3mf", self.name()))
    }

    /// One object made of all parts, since a slicer drops separate objects onto the bed one by one
    fn assembly_file(&self) -> Result<File> {
        let mut looks: Vec<Color> = Vec::new();
        for part in self.references() {
            if !looks.contains(&part.color) {
                looks.push(part.color);
            }
        }
        let mut package = Package::new(self, "", &looks);
        let (mut components, mut part_names) = (String::new(), String::new());
        for part in self.parts() {
            for body in part.bodies() {
                let name = name_in_assembly(&part.id, part.bodies(), body);
                let number = package.push_mesh(&name, body, None, Reader::Any);
                push_component(&mut components, number, part.in_assembly);
                push_body_name(&mut part_names, number, &name, &slot_mark("   ", body));
            }
        }
        for part in self.references() {
            // their colors follow those of the filaments
            let place = looks.iter().position(|c| *c == part.color);
            let mark = palette_mark(place.map(|i| self.colored().count() + i));
            for body in part.bodies() {
                let name = name_in_assembly(&part.id, part.bodies(), body);
                let number = package.push_marked(&name, body, &mark, None, Reader::Any);
                push_component(&mut components, number, Pose::STILL);
                push_body_name(&mut part_names, number, &name, "");
            }
        }
        let whole = package.push_group("assembly", &components);
        let printed = self.parts().flat_map(|p| p.placed_corners(p.in_assembly));
        let bought = self.references().iter().flat_map(Reference::corners);
        let there = box_of(printed.chain(bought));
        let middle = (there.low + there.high) * 0.5;
        let to_bed = Pose::moved(
            self.bed.width / 2.0 - middle.x,
            self.bed.depth / 2.0 - middle.y,
            -there.low.z,
        )?;
        package.push_item(whole, to_bed);
        push!(
            package.names,
            " <object id=\"{whole}\">\n  <metadata key=\"name\" value=\"assembly\"/>\n{part_names} </object>\n"
        );
        package.finish("assembly.3mf")
    }

    /// The filaments with a color, which the 3MF standard asks for
    fn colored(&self) -> impl Iterator<Item = &Material> {
        self.filaments().iter().filter(|m| m.color.is_some())
    }

    fn palette_place(&self, material: &Material) -> Option<usize> {
        self.colored().position(|m| m.slot == material.slot)
    }

    /// Names the material of a body in the list, if it is there
    fn material_mark(&self, body: &Body) -> String {
        palette_mark(body.material.as_ref().and_then(|m| self.palette_place(m)))
    }

    /// What marks a triangle whose filament is not that of its body
    ///
    /// The standard has no place for slots, so OrcaSlicer looks for its brush strokes in an
    /// attribute of its own
    fn face_mark(&self, material: &Material, reader: Reader) -> String {
        let place = self.palette_place(material);
        let place = place.map_or_else(String::new, |i| format!(" pid=\"{PALETTE}\" p1=\"{i}\""));
        match reader {
            Reader::Orca => format!("{place} paint_color=\"{}\"", brush(material.slot)),
            Reader::Any => place,
        }
    }
}

/// Names the material at a place in the list, if there is one
fn palette_mark(place: Option<usize>) -> String {
    place.map_or_else(String::new, |i| {
        format!(" pid=\"{PALETTE}\" pindex=\"{i}\"")
    })
}

/// What a body of a part is called in the finished object. No id has a dot, so this is never the name
/// of another part
fn name_in_assembly(part: &PartId, bodies: &[Body], body: &Body) -> String {
    match bodies {
        [_] => part.as_str().into(),
        _ => format!("{}.{}", part.as_str(), body.id.as_str()),
    }
}

/// A 3MF file that is being written: the objects, where they go and what they are called
struct Package<'a> {
    project: &'a Project,
    model: String,
    items: String,
    /// OrcaSlicer names the only object of a file after the file, unless this list says otherwise
    names: String,
    /// The number of the last object
    count: u32,
}

impl<'a> Package<'a> {
    /// Opens a file with marks for a reader, and the list of materials: the filaments, and then the
    /// looks of parts that nobody prints
    fn new(project: &'a Project, marks: &str, looks: &[Color]) -> Self {
        let mut model = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n",
        );
        push!(
            model,
            " <metadata name=\"Application\">FerusCAD</metadata>\n{marks} <resources>\n"
        );
        let mut colors = String::new();
        for m in project.colored() {
            let slot = format!("slot {}", m.slot);
            let name = escaped(m.name.as_deref().unwrap_or(&slot));
            let color = m.color.map_or_else(String::new, |c| c.to_string());
            push!(
                colors,
                "   <base name=\"{name}\" displaycolor=\"{color}\"/>\n"
            );
        }
        for color in looks {
            push!(
                colors,
                "   <base name=\"reference {color}\" displaycolor=\"{color}\"/>\n"
            );
        }
        let has_colors = !colors.is_empty();
        if has_colors {
            push!(
                model,
                "  <basematerials id=\"{PALETTE}\">\n{colors}  </basematerials>\n"
            );
        }
        Self {
            project,
            model,
            items: String::new(),
            names: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n".into(),
            count: if has_colors { PALETTE } else { 0 },
        }
    }

    fn next_number(&mut self) -> u32 {
        self.count += 1;
        self.count
    }

    /// Adds the parts of a plate as separate objects and gives their numbers
    fn push_plate(&mut self, plate: &Plate, middle: Pose, reader: Reader) -> Result<Vec<u32>> {
        let parts = plate.parts().iter();
        parts
            .map(|part| self.push_part(part, middle, reader))
            .collect()
    }

    fn push_part(&mut self, part: &Part, middle: Pose, reader: Reader) -> Result<u32> {
        let id = part.id.as_str();
        let mut body_names = String::new();
        let (object, alone_slot) = if let [body] = part.bodies() {
            let object = self.push_mesh(id, body, None, reader);
            push_body_name(
                &mut body_names,
                object,
                body.id.as_str(),
                &tuned_marks(part, body),
            );
            // OrcaSlicer drops the slot of a body that is alone, and keeps the one of its object
            (object, slot_mark("  ", body))
        } else {
            let around = box_of(part.placed_corners(Pose::STILL));
            let mut components = String::new();
            for body in part.bodies() {
                let name = body.id.as_str();
                let number = self.push_mesh(name, body, Some(around), reader);
                push_component(&mut components, number, Pose::STILL);
                let marks = slot_mark("   ", body) + &tuned_marks(part, body);
                push_body_name(&mut body_names, number, name, &marks);
            }
            (self.push_group(id, &components), String::new())
        };
        self.push_item(object, part.on_plate.then(middle)?);
        push!(
            self.names,
            " <object id=\"{object}\">\n  <metadata key=\"name\" value=\"{id}\"/>\n"
        );
        let asked = part.extras.orca_settings();
        for (key, value) in &asked {
            push!(
                self.names,
                "  <metadata key=\"{key}\" value=\"{value}\"/>\n"
            );
        }
        // what the design asks for wins over what somebody chose
        let is_free = |(key, _): &(&String, &String)| asked.iter().all(|(own, _)| own != key);
        self.names += &setting_marks("  ", part.tuned.part.iter().filter(is_free));
        push!(self.names, "{alone_slot}{body_names} </object>\n");
        Ok(object)
    }

    /// Adds an object with the triangles of a body
    ///
    /// OrcaSlicer keeps the middle of each body in place when it reloads a changed file. `around`
    /// is the box of all bodies of the part. Its corners go in as points without a triangle, so
    /// that the bodies have one middle and stay together
    fn push_mesh(&mut self, id: &str, body: &Body, around: Option<Bounds>, reader: Reader) -> u32 {
        let mark = self.project.material_mark(body);
        self.push_marked(id, body, &mark, around, reader)
    }

    /// The same with the mark for its material
    fn push_marked(
        &mut self,
        id: &str,
        body: &Body,
        mark: &str,
        around: Option<Bounds>,
        reader: Reader,
    ) -> u32 {
        let number = self.next_number();
        let out = &mut self.model;
        // ids have no characters that XML would need to escape
        push!(
            out,
            "  <object id=\"{number}\" type=\"model\" name=\"{id}\"{mark}>\n   <mesh>\n    <vertices>\n"
        );
        let corners = around.into_iter().flat_map(|b| [b.low, b.high]);
        for V3 { x, y, z } in body.mesh.points.iter().copied().chain(corners) {
            // the points have single precision already, and this is its shortest text
            let [x, y, z] = [x, y, z].map(|x| x as f32);
            push!(out, "     <vertex x=\"{x:?}\" y=\"{y:?}\" z=\"{z:?}\"/>\n");
        }
        *out += "    </vertices>\n    <triangles>\n";
        let mut faces = body
            .faces
            .iter()
            .map(|f| {
                (
                    f.first..f.first + f.count,
                    self.project.face_mark(&f.material, reader),
                )
            })
            .peekable();
        for (i, [a, b, c]) in body.mesh.triangles.iter().enumerate() {
            while faces.next_if(|(range, _)| range.end <= i).is_some() {}
            let mark = match faces.peek() {
                Some((range, mark)) if range.contains(&i) => mark,
                _ => "",
            };
            push!(
                out,
                "     <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"{mark}/>\n"
            );
        }
        *out += "    </triangles>\n   </mesh>\n  </object>\n";
        number
    }

    /// Adds an object made of others
    fn push_group(&mut self, id: &str, components: &str) -> u32 {
        let number = self.next_number();
        push!(
            self.model,
            "  <object id=\"{number}\" type=\"model\" name=\"{id}\">\n   <components>\n{components}   </components>\n  </object>\n"
        );
        number
    }

    /// Puts an object on the bed
    fn push_item(&mut self, object: u32, pose: Pose) {
        let place = transform(pose);
        push!(
            self.items,
            "  <item objectid=\"{object}\" transform=\"{place}\"/>\n"
        );
    }

    fn finish(self, path: &str) -> Result<File> {
        let Self {
            mut model,
            items,
            mut names,
            ..
        } = self;
        push!(
            model,
            " </resources>\n <build>\n{items} </build>\n</model>\n"
        );
        names += "</config>\n";
        let entries = [
            ("[Content_Types].xml", CONTENT_TYPES),
            ("_rels/.rels", RELATIONSHIPS),
            ("3D/3dmodel.model", &model),
            ("Metadata/model_settings.config", &names),
        ];
        let bytes = zipped(&entries).map_err(|e| {
            let reason = format!("the meshes do not fit into a 3MF file ({e})");
            Fault::new(FaultCode::TooLarge, path, reason)
        })?;
        File::new(path, bytes)
    }
}

/// An archive without times and with one system named as its writer, whichever wrote it, so that
/// the same entries give the same bytes
fn zipped(entries: &[(&str, &str)]) -> zip::result::ZipResult<Vec<u8>> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .system(System::Unix);
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in entries {
        archive.start_file(*name, options)?;
        archive.write_all(text.as_bytes())?;
    }
    Ok(archive.finish()?.into_inner())
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A triangle painted all over with one filament, as OrcaSlicer writes it: two bits for "not
/// divided", and the slot in the other two or, from 3 on, in further digits ahead of them
fn brush(slot: u32) -> String {
    match slot {
        0..3 => format!("{:X}", 4 * slot),
        3..18 => format!("{:X}C", slot - 3),
        _ => format!("{:X}FC", slot - 18),
    }
}

/// The line for the filament slot of a body, which OrcaSlicer calls its extruder
fn slot_mark(indent: &str, body: &Body) -> String {
    let line = |m: &Material| {
        let slot = m.slot;
        format!("{indent}<metadata key=\"extruder\" value=\"{slot}\"/>\n")
    };
    body.material.as_ref().map_or_else(String::new, line)
}

/// The lines for what somebody chose for a body in the slicer
fn tuned_marks(part: &Part, body: &Body) -> String {
    let own = part.tuned.bodies.get(body.id.as_str());
    setting_marks("   ", own.into_iter().flatten())
}

fn setting_marks<'s>(
    indent: &str,
    settings: impl Iterator<Item = (&'s String, &'s String)>,
) -> String {
    let mut out = String::new();
    for (key, value) in settings {
        // a reader takes a plain line break in an attribute for a space
        let value = escaped(value)
            .replace('\n', "&#10;")
            .replace('\r', "&#13;")
            .replace('\t', "&#9;");
        push!(out, "{indent}<metadata key=\"{key}\" value=\"{value}\"/>\n");
    }
    out
}

fn push_component(out: &mut String, object: u32, pose: Pose) {
    let place = transform(pose);
    push!(
        out,
        "    <component objectid=\"{object}\" transform=\"{place}\"/>\n"
    );
}

fn push_body_name(out: &mut String, object: u32, id: &str, marks: &str) {
    push!(
        out,
        "  <part id=\"{object}\" subtype=\"normal_part\">\n   <metadata key=\"name\" value=\"{id}\"/>\n{marks}  </part>\n"
    );
}

fn transform(pose: Pose) -> String {
    pose.numbers().map(|n| trimmed(n, 12)).join(" ")
}

#[cfg(test)]
mod tests {
    use super::zipped;

    /// Where the list at the end of an archive begins an entry
    const LISTED: &[u8] = b"PK\x01\x02";

    #[test]
    fn an_archive_does_not_tell_which_system_wrote_it() {
        let bytes = zipped(&[("a.txt", "one"), ("b/c.txt", "two")]).unwrap();
        let writers: Vec<u8> = bytes
            .windows(6)
            .filter(|window| window.starts_with(LISTED))
            .map(|window| window[5])
            .collect();

        // 3 stands for Unix, and Windows would write 0
        assert_eq!(writers, [3, 3]);
    }
}
