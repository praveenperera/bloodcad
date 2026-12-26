//! Writes damaged copies of an STL file, one for each kind of damage, to compare judges with each other
//!
//! `cargo run --release -p feruscad-check --example damage FILE.stl FOLDER` writes `FOLDER/KIND.stl`

use std::error::Error;
use std::fs::{create_dir_all, write};
use std::path::Path;

use feruscad_check::{Limits, Point, read_file};

type Faces = Vec<[Point; 3]>;

/// What to do to a surface. The place where it is done follows from the count of its triangles, so it is the same each time
type Damage = fn(&Faces, usize, Point) -> Faces;

const KINDS: [(&str, Damage); 16] = [
    ("sound", |all, _, _| all.clone()),
    ("flipped", |all, i, _| {
        with(all, i, |[a, b, c]| vec![[b, a, c]])
    }),
    ("missing", |all, i, _| with(all, i, |_| Vec::new())),
    ("twice", |all, i, _| with(all, i, |t| vec![t, t])),
    ("flat", |all, i, _| {
        with(all, i, |[a, b, c]| vec![[a, b, c], [a, b, a]])
    }),
    ("torn", |all, i, size| {
        with(all, i, |[a, b, c]| {
            vec![[
                a,
                b,
                Point {
                    z: c.z + size.z * 0.1,
                    ..c
                },
            ]]
        })
    }),
    ("dented", |all, i, size| dented(all, i, 0.4, size)),
    ("nudged", |all, i, size| dented(all, i, 1e-5, size)),
    ("inside-out", |all, _, _| {
        all.iter().map(|&[a, b, c]| [b, a, c]).collect()
    }),
    ("skin", |all, _, _| {
        // the same surface once more as its own hollow leaves walls without any thickness
        all.iter()
            .copied()
            .chain(all.iter().map(|&[a, b, c]| [b, a, c]))
            .collect()
    }),
    ("two", |all, _, size| {
        beside(all, Point::new(size.x * 0.3, size.y * 0.2, size.z * 0.1))
    }),
    ("in-line", |all, _, size| {
        beside(all, Point::new(size.x * 0.3, 0.0, 0.0))
    }),
    ("fold", |all, i, _| {
        with(all, i, |[a, b, c]| {
            // a tip beyond one side, as high as rounding hides, lies on its neighbors
            let tip = |a: f64, b: f64, c: f64| 0.6 * a + 0.6 * b - 0.2 * c + 1e-6;
            let tip = Point::new(tip(a.x, b.x, c.x), tip(a.y, b.y, c.y), tip(a.z, b.z, c.z));
            vec![[a, b, tip], [b, c, tip], [c, a, tip]]
        })
    }),
    ("far", |all, _, _| {
        each(all, |p| {
            Point::new(p.x + 30_000.0, p.y - 20_000.0, p.z + 10_000.0)
        })
    }),
    ("coarse", |all, _, _| {
        each(all, |p| Point::new(round(p.x), round(p.y), round(p.z)))
    }),
    ("tiny", |all, _, _| {
        each(all, |p| Point::new(p.x * 1e-3, p.y * 1e-3, p.z * 1e-3))
    }),
];

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, folder] = args.as_slice() else {
        return Err("usage: damage FILE.stl FOLDER".into());
    };
    let all = read_file(Path::new(file), &Limits::USUAL)?;
    let [one] = all.as_slice() else {
        return Err("the file has more than one mesh".into());
    };
    let faces: Faces = one.mesh.faces().collect();
    let size = one.mesh.bounds().size();
    create_dir_all(folder)?;
    for (kind, damage) in KINDS {
        write(
            Path::new(folder).join(format!("{kind}.stl")),
            stl(&damage(&faces, faces.len() * 5 / 13, size)),
        )?;
    }
    Ok(())
}

/// The surface with other triangles instead of one
fn with(all: &Faces, i: usize, to: impl Fn([Point; 3]) -> Faces) -> Faces {
    let mut out = all.clone();
    out.splice(i..=i, to(all[i]));
    out
}

fn each(all: &Faces, to: impl Fn(Point) -> Point) -> Faces {
    all.iter().map(|t| t.map(&to)).collect()
}

/// The surface twice, the second one moved
fn beside(all: &Faces, by: Point) -> Faces {
    let second = each(all, |p| Point::new(p.x + by.x, p.y + by.y, p.z + by.z));
    [all.clone(), second].concat()
}

/// One corner somewhere else in all its triangles, by a share of the size
fn dented(all: &Faces, i: usize, share: f64, size: Point) -> Faces {
    let from = all[i][0];
    let to = Point::new(
        from.x + share * size.x,
        from.y + share * size.y,
        from.z + share * size.z,
    );
    each(all, |p| if p == from { to } else { p })
}

fn round(x: f64) -> f64 {
    (x * 20.0).round() / 20.0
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
