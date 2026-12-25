//! What must hold for the three Booleans of a pair, without the kernel's own logic

use std::f64::consts::PI;
use std::fmt;

use feruscad_check::{Limits, read_bytes};
use feruscad_kernel::trig::atan2;
use feruscad_kernel::{Affine, FaceNumber, FileError, FileMesh, ORIGIN, Solid, Triangle, V3};

use crate::answer::Answer;
use crate::cases::Case;
use crate::dice::Dice;

/// What went wrong with one result
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Volumes of the parts do not add up
    Volume,
    /// A sample point is on the wrong side
    Membership,
    /// The mesh has an open or doubled edge
    Open,
    /// Triangles pass through each other
    Crossing,
    /// Triangles that share an edge lie on each other
    Folded,
    /// The file writer refused the result
    Export,
    /// Two faces lie back to back with nothing between them
    Film,
}

/// One of the three Booleans of a pair
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// `p` and `q`
    Union,
    /// `p` without `q`
    Cut,
    /// What `p` and `q` share
    Intersect,
}

impl fmt::Display for Made {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Union => "union",
            Self::Cut => "cut",
            Self::Intersect => "intersect",
        })
    }
}

/// What the judge says about a pair
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    /// What is wrong
    pub faults: Vec<(Made, Fault)>,
    /// How many results the kernel refused
    pub refused: usize,
    /// How many random points were far enough from a surface to count
    pub samples: usize,
    /// How many results touch themselves, so that a file cannot hold them
    pub touching: usize,
    /// How many results have something too thin for a file
    pub too_thin: usize,
    /// How many spots were compared with the face that they name
    pub named: usize,
    /// How many of them do not lie on it
    pub misnamed: usize,
    /// The largest distance of the others, in mm
    pub astray: f64,
}

impl Verdict {
    /// Whether nothing is wrong, nothing was refused and enough points were looked at
    pub fn is_right(&self) -> bool {
        // few random points come too close to a surface to count
        self.faults.is_empty() && self.refused == 0 && self.samples >= 40
    }
}

/// How often a closed surface surrounds a point, from the solid angle of every triangle
///
/// This has nothing in common with the shadow tests of the kernel, and has no special directions
pub(crate) fn surrounds(s: &Solid, p: V3) -> f64 {
    let sum: f64 = s
        .places()
        .map(|t| {
            let [a, b, c] = t.map(|x| x - p);
            let (la, lb, lc) = (a.len(), b.len(), c.len());
            let top = a.dot(b.cross(c));
            let bottom = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
            2.0 * atan2(top, bottom)
        })
        .sum();
    sum / (4.0 * PI)
}

/// Distance a point must keep from the inputs to count. Cleaning may move a surface by less
const MARGIN: f64 = 1e-3;

/// How far a spot may lie from the face it names. Every repair moves a surface by a speck at most,
/// and several can act on one spot
const ASTRAY: f64 = 1e-4;

/// Makes the three Booleans of a pair and judges them
pub fn judge(c: &Case, seed: u64) -> Verdict {
    let both = Answer::from(c.p.union(&c.q));
    let common = Answer::from(c.p.intersect(&c.q));
    let less = Answer::from(c.p.cut(&c.q));
    let mut v = Verdict::default();
    // cleaning may move every spot of the surface by a speck
    let (vp, vq) = (c.p.volume(), c.q.volume());
    let slack = 3e-5 * (c.p.area() + c.q.area()) + 1e-9 * (vp + vq);
    if let Some(shared) = common.volume() {
        if both
            .volume()
            .is_some_and(|x| (x + shared - vp - vq).abs() > slack)
        {
            v.faults.push((Made::Union, Fault::Volume));
        }
        if less
            .volume()
            .is_some_and(|x| (x + shared - vp).abs() > slack)
        {
            v.faults.push((Made::Cut, Fault::Volume));
        }
        if shared < 0.0 || shared > vp.min(vq) + slack {
            v.faults.push((Made::Intersect, Fault::Volume));
        }
    }
    let results = [
        (Made::Union, &both),
        (Made::Cut, &less),
        (Made::Intersect, &common),
    ];
    for (made, answer) in results {
        v.refused += usize::from(matches!(answer, Answer::Refused(_)));
        if let Some(s) = answer.solid() {
            v.inspect(made, s, c);
        }
    }
    for (made, answer) in results {
        if let Some(s) = answer.solid() {
            v.trace(s, c, made == Made::Cut, seed);
        }
    }

    // points near the surfaces of both inputs find mistakes that random points in space miss
    let mut d = Dice::new(seed ^ 0x5eed);
    for i in 0..60 {
        let host = if i % 2 == 0 { &c.p } else { &c.q };
        let [a, b, e] = host.triangle(row(host, d.row(host.triangle_count())));
        let u = d.between(0.0, 1.0);
        let w = d.between(0.0, 1.0 - u);
        let on = a + (b - a) * u + (e - a) * w;
        let reach = host.bounds().size().len() * d.tiny(-3.5, -0.5);
        let at = on + d.shift(reach);
        if c.p.distance_to(at) < MARGIN || c.q.distance_to(at) < MARGIN {
            continue;
        }
        let in_p = surrounds(&c.p, at) > 0.5;
        let in_q = surrounds(&c.q, at) > 0.5;
        v.samples += 1;
        v.expect(Made::Union, &both, at, in_p || in_q);
        v.expect(Made::Cut, &less, at, in_p && !in_q);
        v.expect(Made::Intersect, &common, at, in_p && in_q);
    }
    v
}

/// The number of the triangle in a row
fn row(s: &Solid, n: usize) -> Triangle {
    s.triangles().nth(n).expect("the row is below the count")
}

impl Verdict {
    fn expect(&mut self, made: Made, result: &Answer, at: V3, inside: bool) {
        let times = match result {
            Answer::Solid(s) => surrounds(s, at),
            Answer::Nothing => 0.0,
            Answer::Refused(_) => return,
        };
        let wanted = if inside { 1.0 } else { 0.0 };
        let fault = (made, Fault::Membership);
        // a repeat of the same fault says nothing new
        if (times - wanted).abs() > 0.01 && !self.faults.contains(&fault) {
            self.faults.push(fault);
        }
    }

    fn inspect(&mut self, made: Made, s: &Solid, c: &Case) {
        let mut wrong = |fault| self.faults.push((made, fault));
        if s.to_mesh().to_solid().is_err() {
            wrong(Fault::Open);
        }
        if has_film(s, c) {
            wrong(Fault::Film);
        }
        match in_file(s) {
            Filed::Sound => {}
            Filed::TouchesItself => self.touching += 1,
            Filed::TooThin => self.too_thin += 1,
            Filed::Wrong(faults) => faults.into_iter().for_each(wrong),
        }
    }

    /// Whether spots of the result lie on the input faces that they name, and look the same way
    fn trace(&mut self, s: &Solid, c: &Case, cuts: bool, seed: u64) {
        let mut d = Dice::new(seed ^ 0xface);
        // large triangles matter more, and a needle has no direction
        let mut sum = 0.0;
        let reach: Vec<f64> = s
            .places()
            .map(|t| {
                sum += area_vector(t).len();
                sum
            })
            .collect();
        for _ in 0..24 {
            let mark = d.between(0.0, sum);
            let t = reach.partition_point(|&r| r < mark).min(reach.len() - 1);
            let t = row(s, t);
            let place = s.triangle(t);
            let at = (place[0] + place[1] + place[2]) * (1.0 / 3.0);
            let number = s.face_numbers()[t];
            let is_second = number.index() >= c.p.face_count();
            let host = if is_second { &c.q } else { &c.p };
            let is_own = |f: FaceNumber| number == if is_second { f.behind(&c.p) } else { f };
            let up = area_vector(place).unit() * if is_second && cuts { -1.0 } else { 1.0 };
            // a sliver is so narrow that moving its corners by a speck turns it, so only its place
            // counts
            let is_sliver = narrowest(place) <= ASTRAY;
            let gap = host
                .places()
                .zip(host.face_numbers())
                .filter(|&(t, &f)| {
                    is_own(f) && (is_sliver || area_vector(t).unit().dot(up) >= 0.99)
                })
                .map(|(t, _)| gap_to_triangle(at, t))
                .fold(f64::INFINITY, f64::min);
            self.named += 1;
            if gap <= ASTRAY {
                self.astray = self.astray.max(gap);
            } else {
                self.misnamed += 1;
            }
        }
    }
}

/// What a file makes of a solid
pub(crate) enum Filed {
    Sound,
    TouchesItself,
    TooThin,
    Wrong(Vec<Fault>),
}

pub(crate) fn in_file(s: &Solid) -> Filed {
    // 32-bit numbers are finest near zero, so a far away result would only show the limits of the
    // file
    let center = s.bounds().center();
    let Ok(near) = s.moved(Affine::shift(-center)) else {
        return Filed::Wrong(vec![Fault::Export]);
    };
    let bytes = match FileMesh::new([&near]) {
        Ok(file) => file.to_stl(),
        Err(FileError::TouchingSurfaces) => return Filed::TouchesItself,
        Err(FileError::FoldedTriangles | FileError::FlatTriangle) => return Filed::TooThin,
        Err(FileError::Empty | FileError::TooLarge | FileError::OverBudget(_)) => {
            return Filed::Wrong(vec![Fault::Export]);
        }
    };
    let meshes = read_bytes(&bytes, "result.stl", &Limits::USUAL).unwrap_or_default();
    let [mesh] = meshes.as_slice() else {
        return Filed::Wrong(vec![Fault::Export]);
    };
    let r = mesh.mesh.report();
    let faults: Vec<Fault> = [
        (r.edges.has_passed(), Fault::Open),
        (r.crossing.has_passed(), Fault::Crossing),
        (r.folded.has_passed(), Fault::Folded),
    ]
    .into_iter()
    .filter_map(|(passed, fault)| (!passed).then_some(fault))
    .collect();
    if faults.is_empty() {
        Filed::Sound
    } else {
        Filed::Wrong(faults)
    }
}

fn area_vector([a, b, c]: [V3; 3]) -> V3 {
    (b - a).cross(c - a)
}

/// The smallest height of a triangle
fn narrowest(t: [V3; 3]) -> f64 {
    let longest = (0..3)
        .map(|k| t[k].distance_to(t[(k + 1) % 3]))
        .fold(0.0, f64::max);
    area_vector(t).len() / longest
}

/// Two faces closer than this are one face to a Boolean, so nothing may be left between them, in mm
const FILM: f64 = 1e-6;

/// How wide a film is at least, in mm. Cleaning can leave a sliver of one that is narrower, and a
/// file holds it
const WIDE: f64 = 0.01;

/// Whether two faces lie back to back with less than `FILM` between them, over more than `WIDE`
///
/// The tip of a wedge is as thin and sound, and so is the end of a thicker wall that lost its
/// corners to cleaning. So this only looks at pieces of flat and parallel input faces that are this
/// close themselves
fn has_film(s: &Solid, c: &Case) -> bool {
    struct Wide {
        at: [V3; 3],
        up: V3,
        face: FaceNumber,
        plane: Plane,
    }
    let mut planes = flat_faces(&c.p);
    planes.extend(flat_faces(&c.q));
    let wide: Vec<Wide> = s
        .places()
        .zip(s.face_numbers())
        .filter_map(|(at, &face)| {
            let plane = planes[face.index()]?;
            (narrowest(at) > WIDE).then(|| Wide {
                at,
                up: area_vector(at).unit(),
                face,
                plane,
            })
        })
        .collect();
    wide.iter().enumerate().any(|(i, a)| {
        wide[i + 1..].iter().any(|b| {
            // cleaning can turn a sliver of a face against the rest of it, which says nothing about
            // a second face
            a.up.dot(b.up) <= -0.999999
                && a.face != b.face
                && a.plane.up.cross(b.plane.up).len() <= 1e-9
                && a.plane.up.dot(b.plane.at - a.plane.at).abs() < FILM
                && is_film(a.at, a.up, b.at)
        })
    })
}

/// A flat face: one of its points and its direction
#[derive(Clone, Copy)]
struct Plane {
    at: V3,
    up: V3,
}

/// The faces by number, or nothing for one that is not flat
fn flat_faces(s: &Solid) -> Vec<Option<Plane>> {
    enum Face {
        Unseen,
        Flat(Plane),
        Bent,
    }
    let mut faces: Vec<Face> = (0..s.face_count()).map(|_| Face::Unseen).collect();
    for (t, f) in s.places().zip(s.face_numbers()) {
        let up = area_vector(t).unit();
        let face = &mut faces[f.index()];
        match face {
            Face::Unseen => *face = Face::Flat(Plane { at: t[0], up }),
            Face::Flat(seen) if seen.up.cross(up).len() > 1e-9 => *face = Face::Bent,
            Face::Flat(_) | Face::Bent => {}
        }
    }
    faces
        .into_iter()
        .map(|f| match f {
            Face::Flat(plane) => Some(plane),
            Face::Unseen | Face::Bent => None,
        })
        .collect()
}

fn is_film(a: [V3; 3], up: V3, b: [V3; 3]) -> bool {
    let mut shared = b.to_vec();
    // the part of the second triangle over the first
    for e in 0..3 {
        let from = a[e];
        let inward = up.cross(a[(e + 1) % 3] - from);
        let mut left = Vec::with_capacity(shared.len() + 1);
        for (i, &p) in shared.iter().enumerate() {
            let q = shared[(i + 1) % shared.len()];
            let (x, y) = ((p - from).dot(inward), (q - from).dot(inward));
            if x >= 0.0 {
                left.push(p);
            }
            if (x >= 0.0) != (y >= 0.0) {
                left.push(p + (q - p) * (x / (x - y)));
            }
        }
        if left.len() < 3 {
            return false;
        }
        shared = left;
    }
    if shared.iter().any(|&p| (p - a[0]).dot(up).abs() >= FILM) {
        return false;
    }
    let first = shared[0];
    let twice = (1..shared.len() - 1).fold(ORIGIN, |sum, i| {
        sum + (shared[i] - first).cross(shared[i + 1] - first)
    });
    let longest = shared
        .iter()
        .flat_map(|p| shared.iter().map(|q| p.distance_to(*q)))
        .fold(0.0, f64::max);
    twice.len() > WIDE * longest
}

pub(crate) fn gap_to_triangle(p: V3, t: [V3; 3]) -> f64 {
    let up = area_vector(t).unit();
    let mut is_inside = true;
    let mut nearest = f64::INFINITY;
    for k in 0..3 {
        let side = t[(k + 1) % 3] - t[k];
        let arm = p - t[k];
        is_inside &= side.cross(arm).dot(up) >= 0.0;
        let along = (arm.dot(side) / side.dot(side)).clamp(0.0, 1.0);
        nearest = nearest.min((arm - side * along).len());
    }
    if is_inside {
        (p - t[0]).dot(up).abs()
    } else {
        nearest
    }
}

#[cfg(test)]
mod tests;
