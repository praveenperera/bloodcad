//! OBJ files

use std::collections::HashMap;
use std::fmt::Write;
use std::mem::take;
use std::str::from_utf8;

use feruscad_kernel::{FileError, FileMesh, ShapeErrorKind, Solid, V3, triangles_of_face};

use crate::error::{ImportError, ImportErrorKind};
use crate::mesh::{MOST_TRIANGLES, MeshPart, mesh_of};
use crate::part_name::PartName;
use crate::stl::{in_file, push_numbers};
use crate::text::{Words, check_length, lines, name, without_mark};
use crate::unit::FileUnit;

/// Most corners of one face
const MOST_CORNERS: usize = 10_000;
/// Most points of a file
const MOST_POINTS: usize = 3 * MOST_TRIANGLES;

/// Lines that say nothing about where the surface is
const IGNORED: [&[u8]; 12] = [
    b"vn", b"vt", b"vp", b"g", b"s", b"l", b"p", b"usemtl", b"mtllib", b"lod", b"bevel", b"mg",
];
/// Lines that belong to curved surfaces
const CURVED: [&[u8]; 12] = [
    b"cstype", b"deg", b"bmat", b"step", b"curv", b"curv2", b"surf", b"parm", b"trim", b"hole",
    b"scrv", b"end",
];

/// Several named solids in one OBJ file in millimeters, each an object of its own, with a normal for
/// every facet
///
/// Objects share no points, so solids that touch each other stay apart. Fails in the same cases as
/// [`FileMesh::new`]
pub fn write_obj(parts: &[(PartName, Solid)]) -> Result<String, FileError> {
    if parts.is_empty() {
        return Err(FileError::Empty);
    }
    let mut out = String::from("# FerusCAD, millimeters\n");
    // points and normals are numbered from 1 through the whole file
    let (mut first_point, mut first_normal) = (1, 1);
    for (name, solid) in parts {
        let m = FileMesh::new([solid])?;
        writeln!(out, "o {name}").expect("a string takes everything");
        let mut line = |start: &str, numbers| {
            out.push_str(start);
            push_numbers(&mut out, numbers);
            out.push('\n');
        };
        for &p in m.points() {
            line("v", p);
        }
        let mut seen: HashMap<[u32; 3], usize> = HashMap::new();
        let mut used = Vec::with_capacity(m.normals().len());
        for &n in m.normals() {
            let n = in_file(n);
            let next = seen.len();
            let id = *seen.entry(n.map(f32::to_bits)).or_insert(next);
            if id == next {
                line("vn", n);
            }
            used.push(first_normal + id);
        }
        for (t, normal) in m.triangles().iter().zip(used) {
            out.push('f');
            for &corner in t {
                let point = first_point + corner as usize;
                write!(out, " {point}//{normal}").expect("a string takes everything");
            }
            out.push('\n');
        }
        first_point += m.points().len();
        first_normal += seen.len();
    }
    Ok(out)
}

/// Reads the surfaces of an OBJ file, one part for each `o` line that has faces
///
/// OBJ has no unit, so `unit` says what its numbers mean. A face with more than three corners has to
/// be flat, and may have dents. Points at the same place become one. Groups, normals, texture places
/// and materials are not read, and neither are free-form curves and surfaces, which are refused
pub fn read_obj(data: &[u8], unit: FileUnit) -> Result<Vec<MeshPart>, ImportError> {
    check_length(data)?;
    let data = without_mark(data);
    let mut file = Reader {
        scale: unit.millimeters(),
        ..Reader::default()
    };
    // the lines so far that end in a backslash, which carries on in the next one
    let mut joined: Vec<u8> = Vec::new();
    let mut open = None;
    for (i, line) in lines(data).enumerate() {
        let number = i + 1;
        // a comment may end in a path of Windows, which does not carry on
        let is_note = open.is_none() && line.trim_ascii_start().starts_with(b"#");
        let start = line.strip_suffix(b"\\").filter(|_| !is_note);
        if start.is_some() || open.is_some() {
            joined.extend_from_slice(start.unwrap_or(line));
            joined.push(b' ');
        }
        if start.is_some() {
            open = Some(number);
            continue;
        }
        let text = if open.is_some() { &joined } else { line };
        file.line(Words::new(text, number))?;
        joined.clear();
        open = None;
    }
    if let Some(number) = open {
        return Err(ImportErrorKind::Truncated.on_line(number));
    }
    file.finish_part()?;
    if file.parts.is_empty() {
        return Err(ImportErrorKind::Empty.into());
    }
    Ok(file.parts)
}

/// What an OBJ file has said so far
#[derive(Debug, Default)]
struct Reader {
    scale: f64,
    points: Vec<V3>,
    parts: Vec<MeshPart>,
    /// The name of the part that is open
    name: String,
    /// The triangles of the part that is open
    faces: Vec<[V3; 3]>,
    /// Triangles of all parts
    count: usize,
}

impl Reader {
    fn line(&mut self, mut line: Words<'_>) -> Result<(), ImportError> {
        match line.next().trim_ascii() {
            b"v" => {
                if self.points.len() == MOST_POINTS {
                    return Err(line.fault(ImportErrorKind::TooMany { most: MOST_POINTS }));
                }
                self.points.push(line.point(self.scale)?);
            }
            b"f" => {
                let corners = self.corners(line)?;
                self.count += corners.len() - 2;
                if self.count > MOST_TRIANGLES {
                    let most = MOST_TRIANGLES;
                    return Err(line.fault(ImportErrorKind::TooMany { most }));
                }
                self.face(&corners).map_err(|kind| line.fault(kind))?;
            }
            b"o" => {
                self.finish_part()?;
                self.name = name(line.rest());
            }
            word if word.is_empty() || word.starts_with(b"#") || IGNORED.contains(&word) => {}
            word if CURVED.contains(&word) => {
                return Err(line.fault(ImportErrorKind::Unsupported));
            }
            _ => return Err(line.fault(ImportErrorKind::BadSyntax)),
        }
        Ok(())
    }

    fn finish_part(&mut self) -> Result<(), ImportError> {
        let name = take(&mut self.name);
        match mesh_of(take(&mut self.faces)) {
            Ok(mesh) => self.parts.push(MeshPart { name, mesh }),
            // an object whose faces cover nothing is no part, but it does not spoil the others
            Err(e) if e.kind == ImportErrorKind::Empty => {}
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// The places that a face names. Numbers below zero count back from the last point read
    fn corners(&self, mut line: Words<'_>) -> Result<Vec<V3>, ImportError> {
        let mut out = Vec::new();
        loop {
            let word = line.next();
            if word.is_empty() || word[0] == b'#' {
                break;
            }
            let end = word.iter().position(|&b| b == b'/').unwrap_or(word.len());
            let number = from_utf8(&word[..end]).ok().and_then(|w| w.parse().ok());
            let n: i64 = number.ok_or(line.fault(ImportErrorKind::BadNumber))?;
            let back = usize::try_from(n.unsigned_abs()).ok();
            let place = back.and_then(|back| {
                if n > 0 {
                    back.checked_sub(1)
                } else {
                    // 0 names no point, and neither does the place behind the last one
                    self.points.len().checked_sub(back)
                }
            });
            let point = place.and_then(|i| self.points.get(i));
            let point = *point.ok_or(line.fault(ImportErrorKind::Missing))?;
            if out.len() == MOST_CORNERS {
                return Err(line.fault(ImportErrorKind::TooMany { most: MOST_CORNERS }));
            }
            out.push(point);
        }
        if out.len() < 3 {
            return Err(line.fault(ImportErrorKind::BadSyntax));
        }
        Ok(out)
    }

    /// Cuts a flat face into triangles
    fn face(&mut self, all: &[V3]) -> Result<(), ImportErrorKind> {
        // programs write a triangle at a pole as a face of four corners, two of them in one place
        let pairs = all.iter().zip(all.iter().cycle().skip(1));
        let corners: Vec<V3> = pairs.filter(|(p, q)| p != q).map(|(&p, _)| p).collect();
        if corners.len() < 3 {
            return Ok(());
        }
        let triangles = triangles_of_face(&corners).map_err(|e| match e.kind {
            ShapeErrorKind::NotFlat => ImportErrorKind::Unsupported,
            _ => ImportErrorKind::Shape(e),
        })?;
        let places = triangles.into_iter().map(|t| t.map(|i| corners[i]));
        self.faces.extend(places);
        Ok(())
    }
}
