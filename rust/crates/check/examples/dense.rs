//! Writes STL files of many triangles, to see how long judges take
//!
//! `cargo run --release -p bloodcad-check --example dense split FILE.stl TIMES OUT.stl` cuts every triangle into four,
//! TIMES times. `dense ring AROUND ACROSS RIPPLE OUT.stl` makes a rippled ring of 2 AROUND ACROSS triangles, no two of
//! which lie in one plane

#![expect(clippy::disallowed_methods, reason = "a test needs no last bit")]

use std::error::Error;
use std::f64::consts::TAU;
use std::fs::write;
use std::path::Path;

use bloodcad_check::{Limits, Point, read_file};

type Faces = Vec<[Point; 3]>;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (faces, out) = match args.as_slice() {
        ["split", file, times, out] => (split(Path::new(file), times.parse()?)?, out),
        ["ring", around, across, ripple, out] => {
            (ring(around.parse()?, across.parse()?, ripple.parse()?), out)
        }
        _ => {
            return Err(
                "usage: dense split FILE TIMES OUT | dense ring AROUND ACROSS RIPPLE OUT".into(),
            );
        }
    };
    println!("{} triangles", faces.len());
    Ok(write(out, stl(&faces))?)
}

fn split(file: &Path, times: u32) -> Result<Faces, Box<dyn Error>> {
    let all = read_file(file, &Limits::USUAL)?;
    let mut faces: Faces = all.iter().flat_map(|b| b.mesh.faces()).collect();
    for _ in 0..times {
        faces = faces.iter().flat_map(|t| quarters(*t)).collect();
    }
    Ok(faces)
}

fn quarters([a, b, c]: [Point; 3]) -> [[Point; 3]; 4] {
    // rounded as the file keeps it, so that both sides of an edge and all later cuts find the same middle
    let mid = |p: Point, q: Point| {
        let half = |x: f64, y: f64| f64::from(((x + y) / 2.0) as f32);
        Point::new(half(p.x, q.x), half(p.y, q.y), half(p.z, q.z))
    };
    let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
}

fn ring(around: u32, across: u32, ripple: f64) -> Faces {
    let at = |i: u32, j: u32| {
        let turn = |k: u32, n: u32| TAU * f64::from(k % n) / f64::from(n);
        let (u, v) = (turn(i, around), turn(j, across));
        let r = 12.0 + ripple * (31.0 * u).sin() * (17.0 * v).cos();
        let out = 40.0 + r * v.cos();
        Point::new(out * u.cos(), out * u.sin(), r * v.sin())
    };
    let mut faces = Vec::new();
    for i in 0..around {
        for j in 0..across {
            let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            faces.extend([[a, b, c], [a, c, d]]);
        }
    }
    faces
}

fn stl(all: &Faces) -> Vec<u8> {
    let mut out = vec![0; 80];
    out.extend((all.len() as u32).to_le_bytes());
    for t in all {
        out.extend([0; 12]);
        for x in t.iter().flat_map(|p| [p.x, p.y, p.z]) {
            out.extend((x as f32).to_le_bytes());
        }
        out.extend([0; 2]);
    }
    out
}
