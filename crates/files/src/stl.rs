//! STL files, binary and text

use std::fmt::Write;

use feruscad_kernel::{
    FileError, FileMesh, Mesh, ORIGIN, ShapeErrorKind::OutOfReach, Solid, V3, point_in_file, v3,
};

use crate::error::{FilePlace, ImportError, ImportErrorKind};
use crate::mesh::{MOST_TRIANGLES, mesh_of};
use crate::part_name::PartName;
use crate::text::{Words, check_length, lines, without_mark};
use crate::unit::FileUnit;

/// Bytes before the first triangle of a binary file: a title and the number of triangles
const HEAD: usize = 84;
/// Bytes of a triangle: a normal, three corners and two spare bytes
const FACET: usize = 50;

/// Reads a binary or text STL file
///
/// STL has no unit, so `unit` says what its numbers mean. Corners at the same 32-bit place become
/// one point, and triangles with two corners in one place are left out. The normals in the file are
/// not used, as the order of the corners already says which side is out. A size that does not match
/// the number of triangles is refused. The result may hold several bodies, see
/// [`Mesh::to_solids`]
pub fn read_stl(data: &[u8], unit: FileUnit) -> Result<Mesh, ImportError> {
    mesh_of(read_stl_facets(data, unit)?)
}

/// The corners of each triangle that an STL file lists, in mm and in the order of the file
///
/// For numbers of triangles that another file gives. [`read_stl`] leaves some triangles out, and here
/// all of them are in
pub fn read_stl_facets(data: &[u8], unit: FileUnit) -> Result<Vec<[V3; 3]>, ImportError> {
    check_length(data)?;
    let scale = unit.millimeters();
    let wrong = |wanted: u64| ImportErrorKind::WrongLength {
        wanted,
        found: data.len() as u64,
    };
    // binary headers may start with the word solid too, so the size decides
    let binary = data.split_at_checked(HEAD).map(|(head, facets)| {
        let count = u32::from_le_bytes([head[80], head[81], head[82], head[83]]);
        (u64::from(count) * FACET as u64, facets)
    });
    if let Some((wanted, facets)) = binary
        && facets.len() as u64 == wanted
    {
        return read_binary(facets, scale);
    }
    let text = without_mark(data);
    if is_text(text) {
        return read_text(text, scale);
    }
    let wanted = binary.map_or(0, |(facets, _)| facets);
    Err(wrong(HEAD as u64 + wanted).into())
}

fn is_text(data: &[u8]) -> bool {
    let start = data.trim_ascii_start().get(..5);
    // a damaged binary file has zeros in its header or its numbers
    start.is_some_and(|word| word.eq_ignore_ascii_case(b"solid")) && !data.contains(&0)
}

fn read_binary(facets: &[u8], scale: f64) -> Result<Vec<[V3; 3]>, ImportError> {
    let (facets, _) = facets.as_chunks::<FACET>();
    if facets.len() > MOST_TRIANGLES {
        return Err(ImportErrorKind::TooMany {
            most: MOST_TRIANGLES,
        }
        .into());
    }
    let corner = |bytes: &[[u8; 4]]| {
        let at = |i: usize| f64::from(f32::from_le_bytes(bytes[i])) * scale;
        let p = v3(at(0), at(1), at(2));
        p.is_in_reach().then_some(p)
    };
    let places = facets.iter().enumerate().map(|(t, facet)| {
        let (numbers, _) = facet.as_chunks::<4>();
        // the first three are the normal
        let corners = [3, 6, 9].map(|k| corner(&numbers[k..k + 3]));
        let [Some(a), Some(b), Some(c)] = corners else {
            let kind = ImportErrorKind::Shape(OutOfReach.into());
            return Err(kind.at(FilePlace::Triangle(t)));
        };
        Ok([a, b, c])
    });
    places.collect()
}

/// The line that a text STL needs next
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Solid,
    FacetOrEnd,
    Loop,
    Corner(usize),
    LoopEnd,
    FacetEnd,
}

fn read_text(data: &[u8], scale: f64) -> Result<Vec<[V3; 3]>, ImportError> {
    let mut out = Vec::new();
    let mut next = Next::Solid;
    let mut corners = [ORIGIN; 3];
    let mut last = 0;
    for (i, line) in lines(data).enumerate() {
        last = i + 1;
        let mut words = Words::new(line, last);
        let word = words.next();
        if word.is_empty() {
            continue;
        }
        let is = |wanted: &str| word.eq_ignore_ascii_case(wanted.as_bytes());
        next = match next {
            Next::Solid if is("solid") => Next::FacetOrEnd,
            Next::FacetOrEnd if is("facet") => Next::Loop,
            Next::FacetOrEnd if is("endsolid") => Next::Solid,
            Next::Loop if is("outer") => Next::Corner(0),
            Next::Corner(k) if is("vertex") => {
                // as in a binary file, so that two ways to write one place meet
                let p = point_in_file(words.numbers()?) * scale;
                if !p.is_in_reach() {
                    return Err(words.fault(ImportErrorKind::Shape(OutOfReach.into())));
                }
                corners[k] = p;
                if k == 2 {
                    Next::LoopEnd
                } else {
                    Next::Corner(k + 1)
                }
            }
            Next::LoopEnd if is("endloop") => Next::FacetEnd,
            Next::FacetEnd if is("endfacet") => {
                if out.len() == MOST_TRIANGLES {
                    let most = MOST_TRIANGLES;
                    return Err(words.fault(ImportErrorKind::TooMany { most }));
                }
                out.push(corners);
                Next::FacetOrEnd
            }
            _ => return Err(words.fault(ImportErrorKind::BadSyntax)),
        };
    }
    if next != Next::Solid {
        return Err(ImportErrorKind::Truncated.on_line(last));
    }
    Ok(out)
}

/// Several solids in one text STL, in millimeters, for tools that do not read the binary form. It
/// is about five times as large
///
/// Holds the same numbers as [`FileMesh::to_stl`] and fails in the same cases as [`FileMesh::new`]
pub fn write_stl_text(solids: &[Solid], name: &PartName) -> Result<String, FileError> {
    let m = FileMesh::new(solids)?;
    let mut out = format!("solid {name}\n");
    for (t, n) in m.triangles().iter().zip(m.normals()) {
        out.push_str("facet normal");
        push_numbers(&mut out, in_file(*n));
        out.push_str("\nouter loop\n");
        for &corner in t {
            out.push_str("vertex");
            push_numbers(&mut out, m.points()[corner as usize]);
            out.push('\n');
        }
        out.push_str("endloop\nendfacet\n");
    }
    out.push_str("endsolid ");
    out.push_str(&name.to_string());
    out.push('\n');
    Ok(out)
}

/// The numbers of a direction as a file holds them
pub(crate) fn in_file(v: V3) -> [f32; 3] {
    let p = point_in_file(v);
    [p.x as f32, p.y as f32, p.z as f32]
}

/// The shortest digits that read back as the same 32-bit numbers
pub(crate) fn push_numbers(out: &mut String, numbers: [f32; 3]) {
    for x in numbers {
        write!(out, " {x:?}").expect("a string takes everything");
    }
}

#[cfg(kani)]
mod proofs;
