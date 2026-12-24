//! Answers as STL and 3MF, the way a program writes them that does not look whether a file can hold them

use crate::error::Error;
use crate::solid_file::Reader;
use flate2::Crc;
use kernel::{Solid, V3};
use std::collections::HashMap;
use std::fmt::Write;
use std::fs;

const TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>\n";
const LINKS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"model\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\" Target=\"/3D/3dmodel.model\"/></Relationships>\n";

/// Writes the answers that a list names. Each line has the number of the pair in the file, 0 to 2 for the Boolean, and
/// the name of the files to write. An answer without a solid gives none
pub fn chosen(results: &str, list: &str, folder: &str) -> Result<(), Error> {
    let mut names: HashMap<(usize, usize), String> = HashMap::new();
    for line in fs::read_to_string(list)?.lines() {
        let mut words = line.split_whitespace();
        let mut number = || words.next().and_then(|w| w.parse::<usize>().ok()).ok_or(Error::Usage);
        let key = (number()?, number()?);
        names.insert(key, words.next().ok_or(Error::Usage)?.to_owned());
    }
    let bytes = fs::read(results)?;
    let mut r = Reader::new(&bytes);
    let mut pair = 0;
    while !r.is_done() {
        let is_built = r.whole()?;
        for op in 0..3 * is_built as usize {
            if r.whole()? != 0 {
                continue;
            }
            let s = r.solid()?;
            if let Some(name) = names.get(&(pair, op)) {
                fs::write(format!("{folder}/{name}.stl"), stl(&s))?;
                fs::write(format!("{folder}/{name}.3mf"), threemf(&s))?;
            }
        }
        pair += 1;
    }
    Ok(())
}

/// The places around the middle of the solid, where 32-bit numbers are finest
fn placed(s: &Solid) -> Vec<[f32; 3]> {
    let b = s.bounds();
    let middle = b.low.plus(b.high).times(0.5);
    let near = |p: &V3| p.minus(middle);
    s.points().iter().map(near).map(|p| [p.x, p.y, p.z].map(|c| c as f32 + 0.0)).collect()
}

fn stl(s: &Solid) -> Vec<u8> {
    let places = placed(s);
    let mut out = vec![0; 80];
    out.extend((s.triangle_count() as u32).to_le_bytes());
    for t in s.corners().as_chunks::<3>().0 {
        out.extend([0; 12]);
        for c in t {
            for x in places[*c] {
                out.extend(x.to_le_bytes());
            }
        }
        out.extend([0; 2]);
    }
    out
}

fn threemf(s: &Solid) -> Vec<u8> {
    let mut model = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources><object id=\"1\" type=\"model\"><mesh><vertices>\n",
    );
    // writing into a string cannot fail
    for [x, y, z] in placed(s) {
        let _ = writeln!(model, "<vertex x=\"{x:?}\" y=\"{y:?}\" z=\"{z:?}\"/>");
    }
    model.push_str("</vertices><triangles>\n");
    for [a, b, c] in s.corners().as_chunks::<3>().0 {
        let _ = writeln!(model, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
    }
    model.push_str("</triangles></mesh></object></resources><build><item objectid=\"1\"/></build></model>\n");
    zip(&[("[Content_Types].xml", TYPES), ("_rels/.rels", LINKS), ("3D/3dmodel.model", &model)])
}

/// A ZIP file that keeps its texts as they are
fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut out, mut index) = (vec![], vec![]);
    for (name, text) in files {
        let mut crc = Crc::new();
        crc.update(text.as_bytes());
        let mut head = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        head.extend(crc.sum().to_le_bytes());
        head.extend((text.len() as u32).to_le_bytes());
        head.extend((text.len() as u32).to_le_bytes());
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        index.extend(b"PK\x01\x02\x14\x00");
        index.extend(&head);
        index.extend([0; 10]);
        index.extend((out.len() as u32).to_le_bytes());
        index.extend(name.as_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(head);
        out.extend(name.as_bytes());
        out.extend(text.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&index);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend((files.len() as u16).to_le_bytes());
    }
    out.extend((index.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}
