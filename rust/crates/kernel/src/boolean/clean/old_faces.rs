//! Which faces the triangles of a flat patch had before it was filled again

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::faces::FaceNumber;
use crate::facet::part_above;
use crate::region::{line_box, segment_gap};
use crate::tree::BoxTree;
use crate::vector::{V2, v2};

/// The steps that it takes to find out what two triangles share
const SHARED: usize = 16;

/// The triangles that covered a flat patch, with their faces
pub(super) struct OldFaces {
    faces: Vec<(FaceNumber, [V2; 3])>,
    boxes: BoxTree,
    speck: f64,
}

/// Face numbers for new triangles
pub(super) struct Named {
    pub(super) faces: Vec<FaceNumber>,
    /// Whether a triangle covers places of another face than the one that it names
    pub(super) is_smudged: bool,
}

/// How a face covers a spot: once forward for every time back, when its pieces are folded
struct Layer {
    face: FaceNumber,
    times: i32,
    /// Twice the area of its largest triangle there
    largest: f64,
}

impl OldFaces {
    pub(super) fn new(faces: Vec<(FaceNumber, [V2; 3])>, speck: f64) -> Self {
        let boxes = BoxTree::new(
            faces
                .iter()
                .map(|(_, at)| around(*at).grown(speck))
                .collect(),
        );
        Self {
            faces,
            boxes,
            speck,
        }
    }

    /// The one face of all triangles, if they have no others
    pub(super) fn only(&self) -> Option<FaceNumber> {
        let (first, _) = self.faces[0];
        self.faces.iter().all(|&(f, _)| f == first).then_some(first)
    }

    /// The face that covered the largest of some triangles
    pub(super) fn of_largest(&self, new: &[[V2; 3]]) -> Result<Option<FaceNumber>, Limit> {
        let size = |at: [V2; 3]| triangle_turn(at).abs();
        let largest = |most, at| if size(at) > size(most) { at } else { most };
        let Some(largest) = new.iter().copied().reduce(largest) else {
            return Ok(None);
        };
        self.face_at(largest).map(Some)
    }

    /// Names new triangles, each with the face that should cover it if that is known
    ///
    /// A triangle that this face does not fit takes the one that covered its middle
    pub(super) fn named(
        &self,
        new: impl IntoIterator<Item = ([V2; 3], Option<FaceNumber>)>,
    ) -> Result<Named, Limit> {
        let mut named = Named {
            faces: Vec::new(),
            is_smudged: false,
        };
        for (at, wanted) in new {
            if let Some(face) = wanted
                && self.reaches(face, at)?
                && !self.leaves_bare(at, face)?
            {
                named.faces.push(face);
                continue;
            }
            let best = self.face_at(at)?;
            named.faces.push(best);
            named.is_smudged = named.is_smudged || self.leaves_bare(at, best)?;
        }
        Ok(named)
    }

    fn near(&self, room: Bounds) -> Result<impl Iterator<Item = (FaceNumber, [V2; 3])>, Limit> {
        let mut found = Vec::new();
        self.boxes.neighbors(room, &mut Vec::new(), &mut found);
        step(1 + SHARED * found.len())?;
        // a triangle seen edge-on has no winding or area, but can still be the nearest
        // face when nothing covers the point
        Ok(found
            .into_iter()
            .map(|i| self.faces[i as usize])
            .filter(|&(_, flat)| triangle_turn(flat) != 0.0))
    }

    /// The face that covered the middle of a triangle
    fn face_at(&self, at: [V2; 3]) -> Result<FaceNumber, Limit> {
        let middle = middle_of(at);
        let turns_left = triangle_turn(at) > 0.0;
        let mut layers: Vec<Layer> = Vec::new();
        for (face, flat) in self.near(line_box(middle, middle))? {
            if triangle_gap(middle, flat) > 0.0 {
                continue;
            }
            let turn = triangle_turn(flat);
            let step = if (turn > 0.0) == turns_left { 1 } else { -1 };
            match layers.iter_mut().find(|l| l.face == face) {
                Some(l) => {
                    l.times += step;
                    l.largest = l.largest.max(turn.abs());
                }
                None => layers.push(Layer {
                    face,
                    times: step,
                    largest: turn.abs(),
                }),
            }
        }
        // a middle that nothing covers lies on a border, and the closest face will do
        let Some(first) = layers.first() else {
            step(self.faces.len())?;
            return Ok(self.nearest(middle));
        };
        // slivers of a neighbor can lie in the plane too, so of two faces the one with the larger
        // triangle counts
        let (best, _) =
            layers
                .iter()
                .filter(|l| l.times > 0)
                .fold((first.face, 0.0), |(best, most), l| {
                    if l.largest > most {
                        (l.face, l.largest)
                    } else {
                        (best, most)
                    }
                });
        Ok(best)
    }

    /// Whether a face came within a speck of the middle of a triangle
    fn reaches(&self, face: FaceNumber, at: [V2; 3]) -> Result<bool, Limit> {
        let middle = middle_of(at);
        let mut near = self.near(line_box(middle, middle))?;
        Ok(near.any(|(f, flat)| f == face && triangle_gap(middle, flat) <= self.speck))
    }

    /// The first of the faces closest to a point
    fn nearest(&self, p: V2) -> FaceNumber {
        let (_, face) = self.faces.iter().fold(
            (f64::INFINITY, self.faces[0].0),
            |(least, nearest), &(face, flat)| {
                let gap = triangle_gap(p, flat);
                if gap < least {
                    (gap, face)
                } else {
                    (least, nearest)
                }
            },
        );
        face
    }

    /// Whether `face` did not cover all of a triangle
    fn leaves_bare(&self, at: [V2; 3], face: FaceNumber) -> Result<bool, Limit> {
        let turns_left = triangle_turn(at) > 0.0;
        let own = self.near(around(at))?.filter(|&(f, _)| f == face);
        let covered = own.fold(0.0, |sum, (_, flat)| {
            let shared = shared_area(at, flat);
            sum + if (triangle_turn(flat) > 0.0) == turns_left {
                shared
            } else {
                -shared
            }
        });
        // a border can wander by a speck, and each member adds its rounding
        let long = (at[1] - at[0])
            .len()
            .max((at[2] - at[1]).len())
            .max((at[0] - at[2]).len());
        Ok(triangle_turn(at).abs() / 2.0 - covered > 8.0 * self.speck * long)
    }
}

fn middle_of(at: [V2; 3]) -> V2 {
    (at[0] + at[1] + at[2]) * (1.0 / 3.0)
}

fn around(at: [V2; 3]) -> Bounds {
    line_box(at[0], at[1]).join(line_box(at[1], at[2]))
}

/// The area that two triangles of a plane share, whichever way they turn
fn shared_area(a: [V2; 3], b: [V2; 3]) -> f64 {
    let turn = if triangle_turn(b) < 0.0 { -1.0 } else { 1.0 };
    let whole = a.map(|p| p.at_height(0.0)).to_vec();
    let shared = (0..3).fold(whole, |p, k| {
        let side = b[(k + 1) % 3] - b[k];
        part_above(&p, |x| turn * side.cross(v2(x.x, x.y) - b[k]))
    });
    let doubled = shared.windows(2).skip(1).fold(0.0, |sum, w| {
        sum + (w[0] - shared[0]).cross(w[1] - shared[0]).z
    });
    doubled.abs() / 2.0
}

/// Twice the area, negative when the corners run clockwise
fn triangle_turn(at: [V2; 3]) -> f64 {
    (at[1] - at[0]).cross(at[2] - at[0])
}

/// Distance from a point of the plane to a triangle that turns either way. Zero inside
fn triangle_gap(p: V2, at: [V2; 3]) -> f64 {
    let turns = [0, 1, 2].map(|k| triangle_turn([at[k], at[(k + 1) % 3], p]));
    if triangle_turn(at) != 0.0
        && (turns.iter().all(|&t| t >= 0.0) || turns.iter().all(|&t| t <= 0.0))
    {
        return 0.0;
    }
    segment_gap(p, at[0], at[1])
        .min(segment_gap(p, at[1], at[2]))
        .min(segment_gap(p, at[2], at[0]))
}

#[cfg(test)]
mod tests {
    use super::OldFaces;
    use crate::faces::{END_FACE, START_FACE};
    use crate::tolerance::FINEST;
    use crate::vector::v2;

    #[test]
    fn a_flattened_triangle_cannot_cancel_the_face_under_it() {
        let large = [v2(-2.0, -2.0), v2(2.0, -2.0), v2(0.0, 4.0)];
        let small = large.map(|p| p * 0.5);
        let flat = [v2(-1.0, 0.0), v2(0.0, 0.0), v2(1.0, 0.0)];
        let old = OldFaces::new(
            vec![(START_FACE, small), (END_FACE, large), (END_FACE, flat)],
            FINEST,
        );
        assert_eq!(old.face_at(small).unwrap(), END_FACE);
    }

    #[test]
    fn a_fine_repair_uses_its_own_distance_and_area_limits() {
        let old = OldFaces::new(
            vec![(START_FACE, [v2(0.0, 0.0), v2(1.0, 0.0), v2(0.0, 1.0)])],
            FINEST,
        );
        let across = [v2(0.0, -1e-5), v2(1.0, -1e-5), v2(0.0, -2e-5)];
        assert!(!old.reaches(START_FACE, across).unwrap());
        assert!(old.leaves_bare(across, START_FACE).unwrap());
    }
}
