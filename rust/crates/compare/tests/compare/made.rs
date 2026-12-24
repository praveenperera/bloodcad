//! Exports made by hand, and what a comparison says about them

use std::fs::{create_dir_all, write};
use std::io::{Cursor, Write as _};
use std::path::Path;

use bloodcad_check::Limits;
use bloodcad_compare::{Asked, Comparison, Finding, Held, Limit, Sameness, Subject, What, compare};
use tempfile::TempDir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub type Corners = [f64; 3];
pub type Shape = Vec<[Corners; 3]>;

/// A plate of 40 x 20 mm with a square hole through it, whose lowest corner is at `at`
pub fn plate(at: [f64; 2], size: f64, high: f64) -> Shape {
    let ring =
        |[x, y]: [f64; 2], [w, d]: [f64; 2]| [[x, y], [x + w, y], [x + w, y + d], [x, y + d]];
    let (outer, inner) = (ring([0.0, 0.0], [40.0, 20.0]), ring(at, [size, size]));
    let up = |[x, y]: [f64; 2], z: f64| [x, y, z];
    let mut out = Vec::new();
    for i in 0..4 {
        let j = (i + 1) % 4;
        let (a, b, c, d) = (outer[i], outer[j], inner[j], inner[i]);
        out.push([up(a, high), up(b, high), up(c, high)]);
        out.push([up(a, high), up(c, high), up(d, high)]);
        out.push([up(a, 0.0), up(c, 0.0), up(b, 0.0)]);
        out.push([up(a, 0.0), up(d, 0.0), up(c, 0.0)]);
        out.push([up(a, 0.0), up(b, 0.0), up(b, high)]);
        out.push([up(a, 0.0), up(b, high), up(a, high)]);
        out.push([up(d, 0.0), up(c, high), up(c, 0.0)]);
        out.push([up(d, 0.0), up(d, high), up(c, high)]);
    }
    out
}

/// A box from its lowest corner and its size
pub fn block([x, y, z]: Corners, [w, d, h]: Corners) -> Shape {
    let at = |i: usize| {
        [
            if i & 1 == 0 { x } else { x + w },
            if i & 2 == 0 { y } else { y + d },
            if i & 4 == 0 { z } else { z + h },
        ]
    };
    [
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ]
    .iter()
    .map(|t| t.map(at))
    .collect()
}

pub fn stl(shape: &Shape) -> Vec<u8> {
    let mut out = vec![0; 80];
    out.extend((shape.len() as u32).to_le_bytes());
    for t in shape {
        out.extend([0; 12]);
        for c in t.iter().flatten() {
            out.extend((*c as f32).to_le_bytes());
        }
        out.extend([0; 2]);
    }
    out
}

/// A 3MF file from its model and what the slicer adds
pub fn three_mf(model: &str, settings: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let files = [
        ("3D/3dmodel.model", model),
        ("Metadata/model_settings.config", settings),
    ];
    for (name, text) in files {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("the name is new");
        zip.write_all(text.as_bytes()).expect("there is room");
    }
    zip.finish().expect("there is room").into_inner()
}

/// The points and triangles of a 3MF mesh. The first triangle can say more
pub fn mesh(shape: &Shape, first: &str) -> String {
    let mut out = String::from("<mesh><vertices>");
    for [x, y, z] in shape.iter().flatten() {
        out += &format!("<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>");
    }
    out += "</vertices><triangles>";
    for i in 0..shape.len() {
        let more = if i == 0 { first } else { "" };
        out += &format!(
            "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\" {more}/>",
            3 * i,
            3 * i + 1,
            3 * i + 2
        );
    }
    out + "</triangles></mesh>"
}

/// A folder with these files
pub fn folder<T: AsRef<[u8]>>(files: &[(&str, T)]) -> TempDir {
    let out = tempfile::tempdir().expect("there is room for a folder");
    for (name, data) in files {
        let path = out.path().join(name);
        create_dir_all(path.parent().expect("it is in the folder")).expect("it can be made");
        write(path, data).expect("it can be written");
    }
    out
}

/// Close limits for everything
pub fn close() -> Asked {
    Asked {
        surface: Limit::Most(0.01),
        precision: "0.0005".parse().expect("it is above 0"),
        bounds: Limit::Most(0.001),
        center: Limit::Most(0.001),
        volume: Limit::Most(0.01),
        area: Limit::Most(0.01),
        pose: Limit::Most(0.001),
        settings: Sameness::Same,
        faces: Sameness::Same,
        bytes: Sameness::Any,
    }
}

pub fn compared(a: &Path, b: &Path, asked: &Asked) -> Comparison {
    compare(a, b, asked, &Limits::USUAL).expect("both can be compared")
}

/// Everything that fails or is undecided, with what it is about
pub fn failing(c: &Comparison) -> Vec<(&Subject, &Finding)> {
    let bad = |f: &&Finding| matches!(f.held, Held::Fails | Held::Undecided(_));
    c.groups
        .iter()
        .flat_map(|g| g.findings.iter().filter(bad).map(move |f| (&g.about, f)))
        .collect()
}

/// The kinds of everything that fails or is undecided, each once
pub fn wrong(c: &Comparison) -> Vec<What> {
    let mut out: Vec<What> = failing(c).iter().map(|(_, f)| f.what).collect();
    out.sort();
    out.dedup();
    out
}
