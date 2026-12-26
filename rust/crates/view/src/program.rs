//! What the program does with its command line

use std::fmt::Write as _;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::{fs, process};

use feruscad_files::{FileUnit, ImportError, mesh_of, read_stl_facets};
use feruscad_kernel::{Bounds, Color, V3};
use feruscad_view::{
    Bed, Look, Mesh, MeshError, Part, Sheet, SheetError, View, Viewer, ViewerPart, usual_cut,
};
use thiserror::Error;

use crate::args::{Args, CutPlace, Side};
use crate::folder::{FolderError, PartSet};

/// Why there is no picture
#[derive(Debug, Error)]
pub(crate) enum ProgramError {
    #[error("--features needs one STL file")]
    ManyFeatures,
    #[error("--plate needs one folder with a parts.json")]
    PlateOfFiles,
    #[error("HTML viewer output supports only --title")]
    HtmlOptions,
    #[error(
        "--flawed is only supported for PNG output, where open edges and faults are highlighted"
    )]
    HtmlFlawed,
    #[error("no part is named {0}")]
    NoSuchPart(String),
    #[error("two files are named {0}")]
    SameName(String),
    #[error("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[error("{name}: {source}")]
    NotStl { name: String, source: ImportError },
    #[error("{name}: {source}{}", help(source))]
    Mesh { name: String, source: MeshError },
    #[error("the cut does not go through the parts")]
    NoCut,
    #[error("the features of {0} cannot be told")]
    UntoldFeatures(String),
    #[error(transparent)]
    Folder(#[from] FolderError),
    #[error(transparent)]
    Sheet(#[from] SheetError),
}

/// How to see what is wrong with a surface
fn help(why: &MeshError) -> &'static str {
    match why {
        MeshError::Open { .. } | MeshError::InsideOut { .. } => ". Use --flawed to see it",
        _ => "",
    }
}

impl ProgramError {
    pub fn file(path: &Path, source: io::Error) -> Self {
        let path = path.to_owned();
        Self::File { path, source }
    }

    /// 2 for a wrong command line, and 1 for input that cannot be drawn
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::ManyFeatures
            | Self::PlateOfFiles
            | Self::HtmlOptions
            | Self::HtmlFlawed
            | Self::NoSuchPart(_)
            | Self::SameName(_)
            | Self::Sheet(SheetError::TooManyViews) => 2,
            _ => 1,
        }
    }
}

/// Triangles of a file next to each other, in a color of their own
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FaceColor {
    pub of: Range<usize>,
    pub color: Color,
}

/// A named mesh before it is known to be a sound part
#[derive(Clone, Debug)]
pub(crate) struct Loaded {
    pub name: String,
    /// The part that this is a body of
    pub owner: Option<String>,
    /// All triangles of the file, also those that a mesh leaves out
    pub facets: Vec<[V3; 3]>,
    pub color: Option<Color>,
    pub faces: Vec<FaceColor>,
}

impl Loaded {
    /// The mesh, and its triangles that have a color of their own
    pub fn mesh(&self) -> Result<(Mesh, Vec<FaceColor>), ProgramError> {
        let mesh = Mesh::of_facets(&self.facets).map_err(|source| ProgramError::Mesh {
            name: self.name.clone(),
            source,
        })?;
        // the mesh leaves out triangles without a size, so the numbers behind them move up
        let is_kept = |[a, b, c]: &[V3; 3]| a != b && b != c && c != a;
        let kept = |list: &[[V3; 3]]| list.iter().filter(|t| is_kept(t)).count();
        let faces = self.faces.iter().map(|f| {
            let first = kept(&self.facets[..f.of.start]);
            FaceColor {
                of: first..first + kept(&self.facets[f.of.clone()]),
                color: f.color,
            }
        });
        Ok((mesh, faces.collect()))
    }
}

/// The triangles of an STL file in the order of the file
pub(crate) fn facets_of(name: &str, bytes: &[u8]) -> Result<Vec<[V3; 3]>, ProgramError> {
    read_stl_facets(bytes, FileUnit::Millimeter).map_err(|source| ProgramError::NotStl {
        name: name.to_owned(),
        source,
    })
}

/// What a command line shows
struct Shown {
    list: Vec<Loaded>,
    title: String,
    bed: Option<Bed>,
}

fn is_stl(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("stl"))
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn load(args: &Args) -> Result<Shown, ProgramError> {
    if let [folder] = &args.files[..]
        && !is_stl(folder)
    {
        let set = PartSet::read(folder)?;
        let model = &set.model;
        return Ok(match args.plate {
            None => Shown {
                list: set.assembled(),
                title: format!("{model}, assembled"),
                bed: None,
            },
            Some(number) => Shown {
                list: set.on_plate(number)?,
                title: format!("{model}, plate {number} of {}", set.plate_count()),
                bed: Some(set.bed),
            },
        });
    }
    if args.plate.is_some() {
        return Err(ProgramError::PlateOfFiles);
    }
    let mut list: Vec<Loaded> = Vec::with_capacity(args.files.len());
    for path in &args.files {
        let name = path.file_stem().unwrap_or(path.as_os_str());
        let name = name.to_string_lossy().into_owned();
        if list.iter().any(|l| l.name == name) {
            return Err(ProgramError::SameName(name));
        }
        let bytes = fs::read(path).map_err(|e| ProgramError::file(path, e))?;
        list.push(Loaded {
            facets: facets_of(&name, &bytes)?,
            name,
            owner: None,
            color: None,
            faces: Vec::new(),
        });
    }
    let names: Vec<String> = args.files.iter().map(|p| file_name(p)).collect();
    Ok(Shown {
        list,
        title: names.join(", "),
        bed: None,
    })
}

/// The parts as the command line wants to see them
fn parts_of(args: &Args, loaded: &[Loaded]) -> Result<Vec<Part>, ProgramError> {
    let is_all = |name: &String| name == "all";
    let glass = &args.see_through;
    let mut asked = glass.iter().filter(|n| !is_all(n));
    if let Some(name) = asked.find(|n| !loaded.iter().any(|l| l.name == **n)) {
        return Err(ProgramError::NoSuchPart(name.clone()));
    }
    let mut parts = Vec::with_capacity(loaded.len());
    for l in loaded {
        let (mesh, faces) = l.mesh()?;
        let mut part = if args.flawed {
            Part::flawed(&l.name, mesh)
        } else {
            Part::new(&l.name, mesh).map_err(|source| ProgramError::Mesh {
                name: l.name.clone(),
                source,
            })?
        };
        if let Some(owner) = &l.owner {
            part = part.with_owner(owner);
        }
        if let Some(color) = l.color {
            part = part.with_color(color);
        }
        for f in faces {
            part = part.with_face_color(f.of.start, f.of.len(), f.color);
        }
        if let Some(limit) = args.overhangs {
            part = part.with_overhangs(limit)?;
        }
        if glass.iter().any(|n| is_all(n) || *n == l.name) {
            part = part.with_look(Look::SeeThrough);
        }
        parts.push(part);
    }
    for &place in &args.face {
        // the part that is nearest to the place owns the face
        let away = parts.iter().map(|p| p.distance_to(place)).enumerate();
        if let Some((nearest, _)) = away.min_by(|a, b| a.1.total_cmp(&b.1)) {
            parts[nearest] = parts[nearest].clone().with_face(place);
        }
    }
    Ok(parts)
}

/// The views that the command line asks for, or none for the usual ones
fn views_of(args: &Args, parts: &[Part]) -> Result<Option<Vec<View>>, ProgramError> {
    let sides = match (&args.sides, args.cut) {
        (None, None) => return Ok(None),
        // the view from below makes room for the opened part
        (None, Some(_)) => vec![
            Side::Top,
            Side::Corner,
            Side::Open,
            Side::Front,
            Side::Right,
            Side::Cut,
        ],
        (Some(sides), cut) => {
            // a cut that was asked for is always shown
            let shows_cut = sides.iter().any(|s| matches!(s, Side::Cut | Side::Open));
            let more = (cut.is_some() && !shows_cut).then_some(Side::Cut);
            sides.iter().copied().chain(more).collect()
        }
    };
    let cut = match args.cut {
        None => usual_cut(parts),
        Some(CutPlace::Plane(cut)) => Some(cut),
        Some(CutPlace::Middle { across, flipped }) => {
            let around = parts.iter().map(Part::bounds);
            let cut = across.through(around.fold(Bounds::NONE, Bounds::join).center());
            Some(if flipped { cut.flipped() } else { cut })
        }
    };
    let views = sides
        .into_iter()
        .map(|s| s.view(cut).ok_or(ProgramError::NoCut));
    views.collect::<Result<_, _>>().map(Some)
}

/// Draws and writes the picture or interactive 3D HTML viewer, and says what is in it
pub(crate) fn run(args: Args) -> Result<String, ProgramError> {
    if args.out.extension().is_some_and(|e| e == "html") {
        return run_html(args);
    }
    let one_file = match &args.files[..] {
        [file] if is_stl(file) => Some(file),
        _ => None,
    };
    if args.features && one_file.is_none() {
        return Err(ProgramError::ManyFeatures);
    }
    let shown = load(&args)?;
    let parts = parts_of(&args, &shown.list)?;
    let views = views_of(&args, &parts)?;
    let title = args.title.as_ref().unwrap_or(&shown.title);
    let mut sheet = Sheet::new(title, parts).with_width(args.size.unwrap_or(1500));
    if let Some(views) = views {
        sheet = sheet.with_views(views);
    }
    let mut listed = String::new();
    if let Some(path) = one_file.filter(|_| args.features) {
        let found = shown.list.first().and_then(|l| features_in(&l.facets));
        let found = found.ok_or_else(|| ProgramError::UntoldFeatures(file_name(path)))?;
        for (i, (at, words)) in found.iter().enumerate() {
            let number = i + 1;
            sheet = sheet.with_note(*at, &number.to_string(), words);
            writeln!(listed, "{number}: {words}").expect(TAKES_ALL);
        }
        if found.is_empty() {
            listed.push_str("no features\n");
        }
    }
    for &place in &args.point {
        sheet = sheet.with_point(place);
    }
    if let Some(around) = args.zoom {
        sheet = sheet.zoomed(around.place, around.size);
    }
    if let Some(bed) = shown.bed {
        sheet = sheet.on_bed(bed);
    }
    let drawing = sheet.draw()?;
    write_whole(&args.out, &drawing.picture.to_png())
        .map_err(|e| ProgramError::file(&args.out, e))?;

    let (width, height) = (drawing.picture.width(), drawing.picture.height());
    let (out, views) = (args.out.display(), drawing.panes.len());
    let mut text = format!("{out}: {width} x {height} pixels, {views} views\n{listed}");
    for p in &drawing.problems {
        writeln!(text, "problem: {p}").expect(TAKES_ALL);
    }
    Ok(text)
}

/// Builds and writes a self-contained interactive 3D HTML viewer
fn run_html(args: Args) -> Result<String, ProgramError> {
    if args.flawed {
        return Err(ProgramError::HtmlFlawed);
    }
    let has_png_only = args.plate.is_some()
        || args.sides.is_some()
        || args.cut.is_some()
        || args.size.is_some()
        || !args.see_through.is_empty()
        || args.overhangs.is_some()
        || args.zoom.is_some()
        || !args.point.is_empty()
        || !args.face.is_empty()
        || args.features;
    if has_png_only {
        return Err(ProgramError::HtmlOptions);
    }
    let (viewer_parts, part_count, default_title, bed) = if let [folder] = &args.files[..]
        && !is_stl(folder)
    {
        let set = PartSet::read(folder)?;
        let part_count = set.part_count();
        let placed = set.placed();
        let mut parts = Vec::with_capacity(placed.len());
        for item in placed {
            let part = build_part(&item.loaded)?;
            let mut vp = ViewerPart::assembled(part).with_assembled(item.assembled);
            if let Some(spot) = item.plate {
                vp = vp.with_plate(spot.plate, spot.place);
            }
            if item.is_reference {
                vp = vp.as_reference();
            }
            parts.push(vp);
        }
        (parts, part_count, set.model, Some(set.bed))
    } else {
        let shown = load(&args)?;
        let mut parts = Vec::with_capacity(shown.list.len());
        for l in &shown.list {
            parts.push(ViewerPart::assembled(build_part(l)?));
        }
        let count = parts.len();
        (parts, count, shown.title, None)
    };
    let title = args.title.unwrap_or(default_title);
    let mut viewer = Viewer::new(title, viewer_parts);
    if let Some(bed) = bed {
        viewer = viewer.with_bed(bed);
    }
    let html = viewer.render()?;
    write_whole(&args.out, html.as_bytes()).map_err(|e| ProgramError::file(&args.out, e))?;
    let unit = if part_count == 1 { "part" } else { "parts" };
    Ok(format!(
        "{}: {part_count} {unit}, {} bytes\n",
        args.out.display(),
        html.len()
    ))
}

fn build_part(l: &Loaded) -> Result<Part, ProgramError> {
    let (mesh, faces) = l.mesh()?;
    let mut part = Part::new(&l.name, mesh).map_err(|source| ProgramError::Mesh {
        name: l.name.clone(),
        source,
    })?;
    if let Some(owner) = &l.owner {
        part = part.with_owner(owner);
    }
    if let Some(color) = l.color {
        part = part.with_color(color);
    }
    for f in faces {
        part = part.with_face_color(f.of.start, f.of.len(), f.color);
    }
    Ok(part)
}

const TAKES_ALL: &str = "a string takes everything";

/// The features that the kernel finds in the triangles of a file, with their places. Nothing if they cannot be
/// told
fn features_in(facets: &[[V3; 3]]) -> Option<Vec<(V3, String)>> {
    let solid = mesh_of(facets.to_vec()).ok()?.to_solid().ok()?;
    let topology = solid.topology().ok()?;
    let found = topology.features();
    Some(found.iter().map(|f| (f.at(), f.to_string())).collect())
}

/// Writes a file so that nobody ever sees a part of it
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut new = path.as_os_str().to_owned();
    new.push(format!(".{}.new", process::id()));
    let written = fs::write(&new, bytes).and_then(|()| fs::rename(&new, path));
    if written.is_err() {
        // the first error says what is wrong
        let _ = fs::remove_file(&new);
    }
    written
}
