//! Prisms as files of triangles and polygons

use std::f64::consts::TAU;
use std::fmt::Write as _;

use feruscad_kernel::trig::{sin, sin_cos};
use feruscad_kernel::{Affine, V3, v3};

use super::Contents;
use super::damage::Damage;
use crate::dice::Dice;

/// A prism with a regular outline
pub(super) struct Prism {
    pub(super) points: Vec<V3>,
    /// The corners of each side, seen from outside to the left around
    pub(super) sides: Vec<Vec<usize>>,
    pub(super) volume: f64,
}

impl Prism {
    pub(super) fn new(d: &mut Dice) -> Self {
        let n = 3 + d.row(10);
        let (radius, height) = (d.between(1.0, 12.0), d.between(0.5, 30.0));
        let start = d.between(0.0, TAU);
        let step = TAU / n as f64;
        let mut points = Vec::new();
        for z in [0.0, height] {
            for i in 0..n {
                let (s, c) = sin_cos(start + step * i as f64);
                points.push(v3(radius * c, radius * s, z));
            }
        }
        let mut sides = vec![(0..n).rev().collect(), (n..2 * n).collect()];
        sides.extend((0..n).map(|i| {
            let next = (i + 1) % n;
            vec![i, next, n + next, n + i]
        }));
        Self {
            points,
            sides,
            volume: 0.5 * n as f64 * radius * radius * sin(step) * height,
        }
    }

    pub(super) fn moved(mut self, by: Affine) -> Self {
        for p in &mut self.points {
            *p = by.point(*p);
        }
        self
    }

    /// Fans around the first corner of each side
    pub(super) fn triangles(&self) -> Vec<[usize; 3]> {
        let fan = |side: &Vec<usize>| {
            let first = side[0];
            side[1..]
                .array_windows()
                .map(|&[b, c]| [first, b, c])
                .collect::<Vec<_>>()
        };
        self.sides.iter().flat_map(fan).collect()
    }
}

/// One to three prisms beside each other
fn some_prisms(d: &mut Dice) -> Vec<Prism> {
    let count = 1 + d.row(3);
    let place = |i: usize, d: &mut Dice| {
        let along = Affine::shift(v3(100.0 * i as f64, d.between(-50.0, 50.0), 0.0));
        d.turn().then(along)
    };
    (0..count)
        .map(|i| {
            let prism = Prism::new(d);
            prism.moved(place(i, d))
        })
        .collect()
}

fn volume_of(all: &[Prism]) -> f64 {
    all.iter().map(|p| p.volume).sum()
}

pub(super) fn stl(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let all = some_prisms(d);
    let triangles: Vec<[V3; 3]> = all
        .iter()
        .flat_map(|p| p.triangles().into_iter().map(|t| t.map(|i| p.points[i])))
        .collect();
    let mut out = vec![0; 80];
    if d.one_in(3) {
        // some programs start the header of a binary file like a text
        out[..5].copy_from_slice(b"solid");
    }
    out.extend((triangles.len() as u32).to_le_bytes());
    for t in &triangles {
        let numbers = t.iter().flat_map(|p| [p.x, p.y, p.z]);
        let all = [0.0; 3].into_iter().chain(numbers);
        out.extend(all.flat_map(|x: f64| (x as f32).to_le_bytes()));
        out.extend([0, 0]);
    }
    let volume = volume_of(&all);
    (damage.bytes(out), Contents::Parts { count: 1, volume })
}

pub(super) fn stl_text(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let all = some_prisms(d);
    let (end, indent) = (["\n", "\r\n"][d.row(2)], ["  ", "\t", ""][d.row(3)]);
    let is_one = d.one_in(2);
    let mut text = String::new();
    let mut line = |words: &str, depth: usize| {
        text += &indent.repeat(depth);
        text += words;
        text += end;
    };
    for (i, p) in all.iter().enumerate() {
        if i == 0 || !is_one {
            line(&format!("solid part {i}"), 0);
        }
        for t in p.triangles() {
            line("facet normal 0 0 1", 1);
            line("outer loop", 2);
            for c in t {
                let V3 { x, y, z } = p.points[c];
                line(&format!("vertex {x} {y} {z:e}"), 3);
            }
            line("endloop", 2);
            line("endfacet", 1);
        }
        if i + 1 == all.len() || !is_one {
            line(&format!("endsolid part {i}"), 0);
        }
    }
    if d.one_in(4) {
        text = text.to_ascii_uppercase();
    }
    let pieces = [
        "facet normal 0 0 0\n",
        "outer loop\n",
        "vertex 1 2 3\n",
        "endsolid\n",
        "solid \n",
    ];
    let volume = volume_of(&all);
    let bytes = damage.text(text, &pieces).into_bytes();
    (bytes, Contents::Parts { count: 1, volume })
}

pub(super) fn obj(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let all = some_prisms(d);
    let mut text = "# made for a test\nmtllib none.mtl\n".to_owned();
    let mut add = |line: String| {
        text += &line;
        text.push('\n');
    };
    let is_named = d.one_in(2);
    let mut before = 0;
    for (i, p) in all.iter().enumerate() {
        if is_named {
            add(format!("o part {i}\ng group {i}"));
        }
        for V3 { x, y, z } in &p.points {
            add(format!("v {x} {y} {z}"));
        }
        add("vt 0.5 0.5\nvn 0 0 1".into());
        let way = d.pick(5);
        let known = before + p.points.len();
        for side in &p.sides {
            let mut words = "f".to_owned();
            for (k, &c) in side.iter().enumerate() {
                let own = before + c + 1;
                let corner = match way {
                    0 => format!("{own}"),
                    1 => format!("{own}/1"),
                    2 => format!("{own}//1"),
                    3 => format!("{own}/-1/1"),
                    // from the end of the list so far
                    _ => format!("{}", own as i64 - known as i64 - 1),
                };
                let gap = if k == 2 && d.one_in(9) { " \\\n" } else { " " };
                write!(words, "{gap}{corner}").expect("a text takes everything");
            }
            add(words);
        }
        before = known;
    }
    let pieces = [
        "f 1 2 3\n",
        "f 1 2 3 4 5\n",
        "v 1 2 3\n",
        "o next\n",
        "\\\n",
        "l 1 2\n",
    ];
    let contents = Contents::Parts {
        count: if is_named { all.len() } else { 1 },
        volume: volume_of(&all),
    };
    (damage.text(text, &pieces).into_bytes(), contents)
}
