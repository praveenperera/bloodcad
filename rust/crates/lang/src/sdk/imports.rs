//! Shapes from files of other programs

use std::rc::Rc;

use bloodcad::{
    DrawingFile, DxfOptions, FileOutline, FileUnit, HeightMap, HeightPicture, Length, Loop,
    MeshFile, Path, PictureChannel, ScaleSource, ScannedPart, StepBody, StepFile,
};

use super::{Color, Describe};
use crate::host::{List, Registry};

/// The bytes of a file that an input names. The call that takes them says which format they have
#[derive(Clone)]
pub struct File(Rc<[u8]>);

impl Describe for File {
    fn describe(&self) -> String {
        format!("File({} bytes)", self.0.len())
    }
}

impl Describe for MeshFile {
    fn describe(&self) -> String {
        format!("MeshFile({} parts)", self.parts().len())
    }
}

impl Describe for ScannedPart {
    fn describe(&self) -> String {
        format!(
            "ScannedPart({:?}, {} triangles)",
            self.name(),
            self.triangle_count()
        )
    }
}

impl Describe for DrawingFile {
    fn describe(&self) -> String {
        format!("DrawingFile({} outlines)", self.outlines().len())
    }
}

impl Describe for FileOutline {
    fn describe(&self) -> String {
        format!("FileOutline({:?})", self.name())
    }
}

impl Describe for StepFile {
    fn describe(&self) -> String {
        format!("StepFile({} bodies)", self.bodies().len())
    }
}

impl Describe for StepBody {
    fn describe(&self) -> String {
        format!("StepBody({:?})", self.name())
    }
}

pub(super) fn register(all: &mut Registry) {
    all.file(|bytes| Ok(File(bytes.into())));
    units(all);
    meshes(all);
    drawings(all);
    pictures(all);
    bought(all);
}

fn bought(all: &mut Registry) {
    all.function(
        "read_step",
        "a STEP file, such as a maker offers for a motor or a bearing. `bloodcad listing motor.step` says what is in one. It knows its unit",
        ["file"],
        |file: File| StepFile::read(&file.0),
    );
    all.function(
        "bodies",
        "its bodies, each of them once, also those that cannot be read",
        ["file"],
        |file: StepFile| List(file.bodies().collect()),
    );
    all.function(
        "body",
        "the body with this name, as `bloodcad listing` shows it, or with a part of a name that no other body has",
        ["file", "name"],
        |file: StepFile, name: String| file.body(&name),
    );
    all.function(
        "solids",
        "every body at each of its places. Fails when one of them cannot be read",
        ["file"],
        |file: StepFile| file.solids().map(List),
    );
    all.function(
        "listing",
        "what is in it, in words: bodies with their sizes, holes, shafts and flats, or more about the body with this name",
        ["file", "body"],
        |file: StepFile, body: Option<String>| match body {
            Some(body) => file.listing_of("the file", &body),
            None => Ok(file.listing("the file")),
        },
    );
    all.function(
        "unit",
        "how long one unit of the file is. All that comes out of it is in millimeters already",
        ["file"],
        |file: StepFile| file.unit(),
    );
    all.function(
        "name",
        "the name that the file gives it",
        ["body"],
        |body: StepBody| body.name().to_string(),
    );
    all.function(
        "solid",
        "the solid where it was drawn, with its exact surfaces. `placed` has it where the assembly puts it",
        ["body"],
        |body: StepBody| body.solid(),
    );
    all.function(
        "placed",
        "the solid at each of its places in the assembly",
        ["body"],
        |body: StepBody| body.placed().map(List),
    );
    all.function(
        "places",
        "where the assembly puts it, once for each copy",
        ["body"],
        |body: StepBody| List(body.places()),
    );
    all.function(
        "off",
        "how far its edges miss the surfaces beside them at most",
        ["body"],
        |body: StepBody| body.off(),
    );
    all.function(
        "span",
        "the box around its edges where it was drawn, also for a body that cannot be read, so that a part can leave room for it",
        ["body"],
        |body: StepBody| body.span(),
    );
}

fn units(all: &mut Registry) {
    all.case::<FileUnit, _, _>("Micron", "0.001 mm", [], || FileUnit::Micron);
    all.case::<FileUnit, _, _>("Millimeter", "1 mm", [], || FileUnit::Millimeter);
    all.case::<FileUnit, _, _>("Centimeter", "10 mm", [], || FileUnit::Centimeter);
    all.case::<FileUnit, _, _>("Inch", "25.4 mm", [], || FileUnit::Inch);
    all.case::<FileUnit, _, _>("Foot", "304.8 mm", [], || FileUnit::Foot);
    all.case::<FileUnit, _, _>("Meter", "1000 mm", [], || FileUnit::Meter);
    all.case::<ScaleSource, _, _>("File", "the file names a unit or a real size", [], || {
        ScaleSource::File
    });
    all.case::<ScaleSource, _, _>("Caller", "the model, whatever the file says", [], || {
        ScaleSource::Caller
    });
    all.case::<ScaleSource, _, _>(
        "Assumed",
        "nobody, so the numbers were taken as millimeters",
        [],
        || ScaleSource::Assumed,
    );
}

fn meshes(all: &mut Registry) {
    all.function(
        "read_stl",
        "a binary or text STL file. The format has no unit, so name it",
        ["file", "unit"],
        |file: File, unit: FileUnit| MeshFile::stl(&file.0, unit),
    );
    all.function(
        "read_obj",
        "an OBJ file. The format has no unit, so name it",
        ["file", "unit"],
        |file: File, unit: FileUnit| MeshFile::obj(&file.0, unit),
    );
    all.function(
        "read_3mf",
        "a 3MF file, which knows its unit",
        ["file"],
        |file: File| MeshFile::threemf(&file.0),
    );
    all.function(
        "read_glb",
        "a GLB file, which is in meters by the format. `unit` is for programs that wrote others",
        ["file", "unit"],
        |file: File, unit: Option<FileUnit>| match unit {
            Some(unit) => MeshFile::glb_in(&file.0, unit),
            None => MeshFile::glb(&file.0),
        },
    );
    all.function("solid", "the only body of the file as a solid. A file with more has them in `parts`. A mesh that is open or passes through itself is refused", ["mesh"], |own: MeshFile| own.solid());
    all.function(
        "parts",
        "the parts of the file, one by one",
        ["mesh"],
        |own: MeshFile| List(own.parts().to_vec()),
    );
    all.function(
        "skipped",
        "how many things were left out, such as supports and hidden meshes",
        ["mesh"],
        |own: MeshFile| own.skipped(),
    );
    all.function(
        "name",
        "the name that the file gives it",
        ["part"],
        |own: ScannedPart| own.name().to_owned(),
    );
    all.function(
        "color",
        "the color of its largest area, if the file gives it one",
        ["part"],
        |own: ScannedPart| own.color().map(Color::from),
    );
    all.function(
        "material",
        "the name of its material in a 3MF file, if it has one",
        ["part"],
        |own: ScannedPart| own.material().map(str::to_owned),
    );
    all.function(
        "triangle_count",
        "how many triangles it has",
        ["part"],
        |own: ScannedPart| own.triangle_count(),
    );
    all.function(
        "bounds",
        "the box around it",
        ["part"],
        |own: ScannedPart| own.bounds(),
    );
    all.function(
        "solid",
        "the only body of the part as a solid",
        ["part"],
        |own: ScannedPart| own.solid(),
    );
    all.function(
        "solids",
        "each body of the part as a solid",
        ["part"],
        |own: ScannedPart| own.solids().map(List),
    );
}

fn drawings(all: &mut Registry) {
    all.function(
        "read_svg",
        "an SVG file. `unit` is the length of one unit, for a file without a size in mm, cm or in",
        ["file", "unit"],
        |file: File, unit: Option<Length>| match unit {
            Some(unit) => DrawingFile::svg_in(&file.0, unit),
            None => DrawingFile::svg(&file.0),
        },
    );
    all.function(
        "read_dxf",
        "a DXF file in text form, or one layer of it. `unit` goes before what the file says",
        ["file", "!layer", "!unit"],
        |file: File, layer: Option<String>, unit: Option<FileUnit>| {
            DrawingFile::dxf(&file.0, &DxfOptions { layer, unit })
        },
    );
    all.function(
        "svg_path",
        "the `d` of a path in an SVG file, with the length of one unit",
        ["d", "unit"],
        |d: String, unit: Length| DrawingFile::svg_path(&d, unit),
    );
    all.function(
        "drawing",
        "all closed outlines of the file as one drawing",
        ["file"],
        |own: DrawingFile| own.drawing(),
    );
    all.function(
        "outlines",
        "the outlines of the file, one by one",
        ["file"],
        |own: DrawingFile| List(own.outlines().to_vec()),
    );
    all.function(
        "scale_source",
        "who said how long a unit of the file is. Check a size that you know if it is `.Assumed`",
        ["file"],
        |own: DrawingFile| own.scale_source(),
    );
    all.function(
        "skipped",
        "what was left out, such as texts, with the number of each",
        ["file"],
        |own: DrawingFile| List(own.skipped().to_vec()),
    );
    all.function(
        "name",
        "its layer, or its id",
        ["outline"],
        |own: FileOutline| own.name().to_owned(),
    );
    all.function(
        "height",
        "the height of the plane that it lies in",
        ["outline"],
        |own: FileOutline| own.height(),
    );
    all.function(
        "drawing",
        "the outline alone",
        ["outline"],
        |own: FileOutline| own.drawing(),
    );
    all.function(
        "loops",
        "its closed lines",
        ["outline"],
        |own: FileOutline| -> bloodcad::Result<List<Loop>> { own.loops().map(List) },
    );
    all.function(
        "open_paths",
        "its lines that are open. `close` joins the ends of one",
        ["outline"],
        |own: FileOutline| -> List<Path> { List(own.open_paths()) },
    );
}

fn pictures(all: &mut Registry) {
    all.case::<PictureChannel, _, _>("Gray", "the gray of a picture without colors", [], || {
        PictureChannel::Gray
    });
    all.case::<PictureChannel, _, _>("Brightness", "how bright a pixel looks", [], || {
        PictureChannel::Brightness
    });
    all.case::<PictureChannel, _, _>("Red", "the red alone", [], || PictureChannel::Red);
    all.case::<PictureChannel, _, _>("Green", "the green alone", [], || PictureChannel::Green);
    all.case::<PictureChannel, _, _>("Blue", "the blue alone", [], || PictureChannel::Blue);
    all.function("read_heights", "a PNG picture as a height map for a texture, from dark as 0 to light as 1. Without a `channel` it has to be gray", ["file", "channel"], |file: File, channel: Option<PictureChannel>| {
        let picture = HeightPicture::png(&file.0, channel.unwrap_or_default())?;
        HeightMap::new(&picture.rows().collect::<Vec<_>>())
    });
}
