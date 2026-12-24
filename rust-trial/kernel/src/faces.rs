//! `cad/faces.blood` and `cad/faces_names.blood`, with `rounding_of` of `shapes_net.blood`. Joining faces with names is left out

use crate::clean::height_and_normal;
use crate::math::{V3, v3};
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::trig::{cos, sin_cos_degrees};
use std::collections::HashSet;
use std::f64::consts::PI;

/// The number of a model face
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FaceNumber {
    pub index: usize,
}

/// Which faces of a feature a name stands for
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FacePart {
    All,
    Start,
    End,
    Side { n: u64, of: u64 },
}

/// Where the face behind a name is now
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NamePlace {
    Whole(FaceNumber),
    Within { face: FaceNumber, area: f64, group: FaceNumber },
    Unsure(FaceNumber),
    Gone,
}

/// One face with a name
#[derive(Clone, PartialEq, Debug)]
pub struct NameRow {
    pub feature: String,
    pub part: FacePart,
    pub place: NamePlace,
}

/// The model faces of a solid: the number of the face for each triangle, and the surface for each number
#[derive(Clone, PartialEq, Debug)]
pub struct Faces {
    pub of: Vec<FaceNumber>,
    pub surfaces: Vec<Surface>,
    pub names: Vec<NameRow>,
    pub sides: Option<u64>,
}

impl FaceNumber {
    fn later(self, by: usize) -> FaceNumber {
        FaceNumber { index: by + self.index }
    }
}

impl NamePlace {
    fn behind(self, by: usize) -> NamePlace {
        match self {
            NamePlace::Whole(n) => NamePlace::Whole(n.later(by)),
            NamePlace::Within { face, area, group } => {
                NamePlace::Within { face: face.later(by), area, group: group.later(by) }
            }
            NamePlace::Unsure(n) => NamePlace::Unsure(n.later(by)),
            NamePlace::Gone => NamePlace::Gone,
        }
    }
}

impl NameRow {
    fn number(&self) -> Option<FaceNumber> {
        match self.place {
            NamePlace::Whole(n) | NamePlace::Unsure(n) => Some(n),
            NamePlace::Within { face, .. } => Some(face),
            NamePlace::Gone => None,
        }
    }

    fn at(&self, place: NamePlace) -> NameRow {
        NameRow { feature: self.feature.clone(), part: self.part, place }
    }

    fn key(&self) -> String {
        let part = match self.part {
            FacePart::All => "a".to_string(),
            FacePart::Start => "s".to_string(),
            FacePart::End => "e".to_string(),
            FacePart::Side { n, of } => format!("{n}/{of}"),
        };
        format!("{part} {}", self.feature)
    }
}

/// Neighbors that turn less than this in degrees belong to one face
pub const SMOOTH: f64 = 15.0;
const SHAPE_TURN: f64 = 0.72;
const BUILT_OFF: f64 = 0.5 * SPECK;

/// What is known about the triangles while faces are found
struct Seen {
    normals: Vec<V3>,
    /// Twice the area, or zero for a sliver
    sizes: Vec<f64>,
}

impl Faces {
    /// Joins triangles to faces where they turn little
    pub fn by_angle(points: &[V3], corners: &[usize], pair: &[usize], degrees: f64, within: f64) -> Faces {
        let count = corners.len() / 3;
        let mut seen = Seen { normals: Vec::with_capacity(count), sizes: Vec::with_capacity(count) };
        for t in corners.as_chunks::<3>().0 {
            let (a, b, c) = (points[t[0]], points[t[1]], points[t[2]]);
            let (height, normal) = height_and_normal(a, b, c);
            seen.normals.push(normal);
            seen.sizes.push(if height <= SPECK { 0.0 } else { b.minus(a).cross(c.minus(a)).len() });
        }
        let (_, least) = sin_cos_degrees(degrees + 0.01);
        let none = FaceNumber { index: count };
        let mut of = vec![none; count];
        let mut surfaces = vec![];
        let mut members = vec![];
        for wants_sliver in [false, true] {
            for seed in 0..count {
                if of[seed] != none || (seen.sizes[seed] == 0.0) != wants_sliver {
                    continue;
                }
                let id = FaceNumber { index: surfaces.len() };
                members.clear();
                members.push(seed);
                of[seed] = id;
                let mut at = 0;
                while at < members.len() {
                    let t = members[at];
                    at += 1;
                    for h in 3 * t..3 * t + 3 {
                        let next = pair[h] / 3;
                        if of[next] != none || (seen.sizes[next] == 0.0) != wants_sliver {
                            continue;
                        }
                        if !wants_sliver && seen.normals[t].dot(seen.normals[next]) < least {
                            continue;
                        }
                        of[next] = id;
                        members.push(next);
                    }
                }
                let flat = seen.flat_through(points, corners, &members);
                surfaces.push(flat.unwrap_or(Surface::Unknown { degrees, within, flat: false }));
            }
            if !wants_sliver {
                follow_neighbors(pair, &mut of, none);
            }
        }
        if degrees >= SMOOTH {
            for i in seen.doubtful_flats(&of, pair, &surfaces, degrees) {
                surfaces[i] = Surface::Unknown { degrees, within, flat: true };
            }
        }
        Faces { of, surfaces, names: vec![], sides: None }
    }

    /// The faces of two solids as one list, where `of` holds the new number of each triangle
    pub fn followed_by(&self, next: &Faces, of: Vec<FaceNumber>) -> Faces {
        let mut surfaces = self.surfaces.clone();
        for &s in &next.surfaces {
            surfaces.push(s);
        }
        let mut names = self.names.clone();
        names.append(&mut next.names_behind(self.surfaces.len()));
        Faces { of, surfaces, names, sides: None }
    }

    pub(crate) fn names_behind(&self, by: usize) -> Vec<NameRow> {
        self.names.iter().map(|r| r.at(r.place.behind(by))).collect()
    }

    /// The same faces after an edit gave them other triangles
    pub fn with_triangles(&self, of: Vec<FaceNumber>) -> Faces {
        let names = if self.names.is_empty() {
            vec![]
        } else {
            rows_in_use(&self.names, &numbers_in_use(&of, self.surfaces.len()))
        };
        Faces { of, surfaces: self.surfaces.clone(), names, sides: None }
    }
}

fn numbers_in_use(of: &[FaceNumber], count: usize) -> Vec<bool> {
    let mut used = vec![false; count];
    for f in of {
        used[f.index] = true;
    }
    used
}

fn rows_in_use(rows: &[NameRow], used: &[bool]) -> Vec<NameRow> {
    let mut gone = HashSet::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        if r.number().is_some_and(|n| used[n.index]) {
            out.push(r.clone());
        } else if gone.insert(r.key()) {
            out.push(r.at(NamePlace::Gone));
        }
    }
    out
}

impl Seen {
    fn flat_through(&self, points: &[V3], corners: &[usize], members: &[usize]) -> Option<Surface> {
        let mut best = members[0];
        for &t in members {
            if self.sizes[t] > self.sizes[best] {
                best = t;
            }
        }
        if self.sizes[best] == 0.0 {
            return None;
        }
        let through = points[corners[3 * best]];
        let normal = self.normals[best];
        for &t in members {
            for h in 3 * t..3 * t + 3 {
                if points[corners[h]].minus(through).dot(normal).abs() > SPECK {
                    return None;
                }
            }
        }
        Some(Surface::Flat { through, outward: normal })
    }

    fn doubtful_flats(&self, of: &[FaceNumber], pair: &[usize], surfaces: &[Surface], degrees: f64) -> Vec<usize> {
        let least = cos(SHAPE_TURN.max(degrees * PI / 180.0));
        let mut first: Vec<Option<usize>> = vec![None; surfaces.len()];
        let mut out = vec![];
        let mut seen = vec![false; surfaces.len()];
        for h in 0..pair.len() {
            let beside = pair[h] / 3;
            let (f, g) = (of[h / 3].index, of[beside].index);
            if f == g || seen[f] {
                continue;
            }
            let Surface::Flat { outward, .. } = surfaces[f] else { continue };
            let theirs = if let Surface::Flat { outward, .. } = surfaces[g] { outward } else { self.normals[beside] };
            if self.sizes[beside] == 0.0 || outward.dot(theirs) < least {
                continue;
            }
            match first[f] {
                None => first[f] = Some(g),
                Some(other) if other == g => {}
                Some(_) => {
                    seen[f] = true;
                    out.push(f);
                }
            }
        }
        out
    }
}

fn follow_neighbors(pair: &[usize], of: &mut [FaceNumber], none: FaceNumber) {
    let mut known: Vec<usize> = (0..of.len()).filter(|&t| of[t] != none).collect();
    let mut at = 0;
    while at < known.len() {
        let t = known[at];
        at += 1;
        for h in 3 * t..3 * t + 3 {
            let next = pair[h] / 3;
            if of[next] == none {
                of[next] = of[t];
                known.push(next);
            }
        }
    }
}

/// How far the points can lie off the shape that they were made from
pub fn rounding_of(points: &[V3]) -> f64 {
    let mut far: f64 = 0.0;
    let mut low = v3(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut high = low.times(-1.0);
    let mut short = true;
    for p in points {
        far = far.max(p.x.abs()).max(p.y.abs()).max(p.z.abs());
        low = low.low(*p);
        high = high.high(*p);
        short = short && is_short(p.x) && is_short(p.y) && is_short(p.z);
    }
    let size = high.minus(low);
    let bits = 1.04e-7 * if short { far } else { far.min(size.x.max(size.y).max(size.z)) };
    let own = if short { 6e-8 } else { 0.0 };
    let mut grid = 1e-2;
    while grid > bits.max(BUILT_OFF) {
        if points.iter().all(|p| is_on_grid(p.x, grid, own) && is_on_grid(p.y, grid, own) && is_on_grid(p.z, grid, own))
        {
            return (1.15 * grid).max(bits);
        }
        grid *= 0.1;
    }
    bits.max(BUILT_OFF)
}

/// Whether a number has eight digits or fewer. The power and the logarithm are those of C, not of Blood
fn is_short(x: f64) -> bool {
    if f64::from(x as f32) == x {
        return true;
    }
    let scaled = x.abs() * 10f64.powf(8.0 - x.abs().log10().floor());
    (scaled - scaled.round()).abs() <= 1e-6
}

fn is_on_grid(x: f64, grid: f64, own: f64) -> bool {
    (x - (x / grid).round() * grid).abs() <= own * x.abs() + 1e-9
}
