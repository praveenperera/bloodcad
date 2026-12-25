//! Planes in which a filling ends, so that it does not round a face that has to stay flat

use std::collections::HashMap;

use crate::bounds::Bounds;
use crate::chosen::ChosenFaces;
use crate::faces::FaceNumber;
use crate::field::error::{FieldError, FieldErrorKind::NotFlat};
use crate::ids::Triangle;
use crate::solid::Solid;
use crate::tree::BoxTree;
use crate::vector::{V3, v3};
use crate::winding::Surrounding;

/// How far two planes may be apart to count as one, in mm
pub(super) const SAME_LID: f64 = 1e-6;

/// How far a corner of a face that stays flat may lie off its plane, in mm
const FLAT_MISS: f64 = 1e-4;

/// A place where the filling ends in a plane
#[derive(Debug)]
pub(super) struct Lid {
    pub(super) plane: LidPlane,
    pub(super) hold: LidHold,
}

/// The points whose way along the normal is the offset
#[derive(Clone, Copy, Debug)]
pub(super) struct LidPlane {
    pub(super) normal: V3,
    offset: f64,
}

/// Where a lid holds
#[derive(Debug)]
pub(super) enum LidHold {
    /// Over all faces in its plane, where both solids have one that looks the same way
    Both,
    /// Over this face of the first solid, and not over others that lie in the same plane
    First(FreeSide),
    /// Over this face of the second solid
    Second(FreeSide),
}

/// A flat face that stays free
#[derive(Debug)]
pub(super) struct FreeSide {
    pub(super) face: Surrounding,
    /// Around all places from which it can be the nearest one
    around: Bounds,
}

impl LidHold {
    /// Whether a place is too far from the face of a lid for a look at the distances
    pub(super) fn is_far(&self, p: V3) -> bool {
        match self {
            Self::Both => false,
            Self::First(side) | Self::Second(side) => !side.around.touches(Bounds::point(p)),
        }
    }
}

impl LidPlane {
    /// How far a place is above the plane
    pub(super) fn height(self, p: V3) -> f64 {
        self.normal.dot(p) - self.offset
    }

    /// One number for a plane. Planes that differ rarely share it, so equal ones are next to each
    /// other in order
    fn key(self) -> f64 {
        self.normal.dot(v3(0.5311, 0.7213, 0.4447)) + 0.6173 * self.offset
    }

    fn is_like(self, other: Self) -> bool {
        (self.normal - other.normal).len() < SAME_LID
            && (self.offset - other.offset).abs() < SAME_LID
    }
}

/// The planes in which both solids have a face that looks the same way
pub(super) fn shared_lids(p: &Solid, q: &Solid) -> Vec<Lid> {
    let others = flat_sides(q);
    let mut from = 0;
    flat_sides(p)
        .into_iter()
        .filter(|lid| {
            from += others[from..]
                .iter()
                .take_while(|o| o.key() < lid.key() - SAME_LID)
                .count();
            others[from..]
                .iter()
                .take_while(|o| o.key() <= lid.key() + SAME_LID)
                .any(|o| o.is_like(*lid))
        })
        .map(|plane| Lid {
            plane,
            hold: LidHold::Both,
        })
        .collect()
}

/// The lids over chosen faces, which belong to one of the solids. A face counts for places at most
/// `reach` away
pub(super) fn free_lids(
    [p, q]: [&Solid; 2],
    faces: &ChosenFaces,
    reach: f64,
) -> Result<Vec<Lid>, FieldError> {
    let on_first = faces.triangles_on(p);
    let (s, hold): (_, fn(FreeSide) -> LidHold) = match on_first {
        Ok(_) => (p, LidHold::First),
        Err(_) => (q, LidHold::Second),
    };
    // a choice has whole faces, and each one gets a plane of its own
    let mut sides: Vec<Vec<Triangle>> = Vec::new();
    let mut numbers: HashMap<FaceNumber, usize> = HashMap::new();
    for &t in faces.triangles_on(s)? {
        let i = *numbers.entry(s.face_numbers()[t]).or_insert_with(|| {
            sides.push(Vec::new());
            sides.len() - 1
        });
        sides[i].push(t);
    }
    sides
        .iter()
        .map(|side| {
            // a sliver knows its own direction badly, so the widest triangle gives the plane
            let wide = side[1..].iter().fold(side[0], |wide, &t| {
                if s.normal(t).len() > s.normal(wide).len() {
                    t
                } else {
                    wide
                }
            });
            let normal = s.normal(wide).unit();
            let plane = LidPlane {
                normal,
                offset: normal.dot(s.triangle(wide)[0]),
            };
            for &t in side {
                let corners = s.triangle(t);
                let bent = corners
                    .into_iter()
                    .find(|&c| plane.height(c).abs() > FLAT_MISS);
                let is_turned = s.normal(t).dot(normal) < 0.0;
                if let Some(place) = bent.or(is_turned.then_some(corners[0])) {
                    return Err(NotFlat.at(place));
                }
            }
            let boxes: Vec<Bounds> = side.iter().map(|&t| Bounds::of(&s.triangle(t))).collect();
            let around = boxes.iter().fold(Bounds::NONE, |all, &b| all.join(b));
            let face = Surrounding::over(&BoxTree::new(boxes), |i| s.triangle(side[i]));
            Ok(Lid {
                plane,
                hold: hold(FreeSide {
                    face,
                    around: around.grown(reach),
                }),
            })
        })
        .collect()
}

/// The planes of all triangles, each once and in the order of [`LidPlane::key`]
fn flat_sides(s: &Solid) -> Vec<LidPlane> {
    let mut all: Vec<LidPlane> = s
        .face_numbers()
        .ids()
        .filter_map(|t| {
            let normal = s.normal(t);
            (normal.len() > 0.0).then(|| LidPlane {
                normal: normal.unit(),
                offset: normal.unit().dot(s.triangle(t)[0]),
            })
        })
        .collect();
    all.sort_by(|a, b| a.key().total_cmp(&b.key()));
    let mut out: Vec<LidPlane> = Vec::new();
    for lid in all {
        let is_known = out
            .iter()
            .rev()
            .take_while(|o| o.key() >= lid.key() - SAME_LID)
            .any(|o| o.is_like(lid));
        if !is_known {
            out.push(lid);
        }
    }
    out
}
