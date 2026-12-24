//! Whether parts that need room between them have it, and separate solids as one

use crate::error::{ShapeError, ShapeErrorKind::Nothing, ShapeErrorKind::Tangled};
use crate::gap::{Closest, MEETING, Meeting};
use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{BadNumber, Empty},
};
use crate::solid::Solid;
use crate::tolerance::REACH;
use crate::topology::Found;
use crate::vector::V3;

/// How two parts stand to each other when they need room between them
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Interference {
    /// More than the clearance apart
    Clear(Closest),
    /// Apart, but by no more than the clearance
    Tight(Closest),
    /// The surfaces meet here, and the parts share at most a film of 0.00002 mm
    Touching(V3),
    /// The parts share this volume in mm³
    Overlapping(f64),
    /// The surfaces are this far apart, and nothing can tell whether one part lies inside the other
    Unknown(Closest),
}

/// Two parts of a list that are too close
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clash {
    /// The number of a part in the list
    pub first: usize,
    /// The number of a later part
    pub second: usize,
    /// How they stand to each other, never [`Interference::Clear`]
    pub kind: Interference,
}

fn check_room(clearance: f64) -> Result<(), InspectError> {
    if (0.0..=REACH).contains(&clearance) {
        Ok(())
    } else {
        Err(BadNumber.into())
    }
}

impl Solid {
    /// Whether two parts keep their distance, touch or share volume
    ///
    /// `clearance` is the room that the parts need, in mm. Fails when it is negative or no number
    pub fn interference(&self, other: &Self, clearance: f64) -> Result<Interference, InspectError> {
        check_room(clearance)?;
        let closest = || self.closest_points(other);
        Ok(match self.meeting(other) {
            Meeting::Overlaps { volume } => Interference::Overlapping(volume),
            Meeting::Apart { .. } => {
                let closest = closest();
                if closest.distance > clearance {
                    Interference::Clear(closest)
                } else {
                    Interference::Tight(closest)
                }
            }
            Meeting::Unclear => {
                let closest = closest();
                if closest.distance > MEETING {
                    Interference::Unknown(closest)
                } else {
                    Interference::Touching(closest.first)
                }
            }
        })
    }

    /// Compares every pair of parts and gives those that are not clear of each other
    ///
    /// Nothing found means that every pair keeps the clearance. Fails for an empty list
    pub fn interferences(parts: &[&Self], clearance: f64) -> Result<Found<Clash>, InspectError> {
        if parts.is_empty() {
            return Err(Empty.into());
        }
        check_room(clearance)?;
        let boxes: Vec<_> = parts
            .iter()
            .map(|p| p.bounds().grown(MEETING + clearance / 2.0))
            .collect();
        let mut clashes = Vec::new();
        for (first, a) in parts.iter().enumerate() {
            for (second, b) in parts.iter().enumerate().skip(first + 1) {
                if !boxes[first].touches(boxes[second]) {
                    continue;
                }
                let kind = a.interference(b, clearance)?;
                if !matches!(kind, Interference::Clear(_)) {
                    clashes.push(Clash {
                        first,
                        second,
                        kind,
                    });
                }
            }
        }
        Ok(clashes.into_iter().collect())
    }

    /// Separate solids as one with several bodies, without a cut in any face
    ///
    /// The faces of each part follow behind those of the parts before it. Fails with `Tangled` for
    /// parts that touch, overlap or cannot be told apart
    pub fn grouped(parts: &[Self]) -> Result<Self, ShapeError> {
        if parts.is_empty() {
            return Err(Nothing.into());
        }
        for (i, a) in parts.iter().enumerate() {
            let is_apart = |b: &&Self| {
                a.bounds().gap2(b.bounds()) > MEETING * MEETING || a.gap_to(b).is_some()
            };
            if let Some(b) = parts[i + 1..].iter().find(|b| !is_apart(b)) {
                return Err(Tangled.at(a.closest_points(b).first));
            }
        }
        Self::side_by_side(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Place;
    use crate::test_support::cube;
    use crate::vector::v3;

    #[test]
    fn clear_tight_touching_and_overlapping_parts_are_told_apart() {
        let a = cube(2.0, 0.0, 0.0, 0.0);
        let beside = cube(2.0, 2.2, 0.0, 0.0);
        let Ok(Interference::Clear(clear)) = a.interference(&beside, 0.1) else {
            panic!("0.2 mm is more than 0.1");
        };
        assert!((clear.distance - 0.2).abs() < 1e-12);
        let Ok(Interference::Tight(tight)) = a.interference(&beside, 0.3) else {
            panic!("0.2 mm is less than 0.3");
        };
        assert!((tight.first.x - 1.0).abs() < 1e-12 && (tight.second.x - 1.2).abs() < 1e-12);
        let touching = a.interference(&cube(2.0, 2.0, 1.0, 0.0), 0.3);
        let Ok(Interference::Touching(at)) = touching else {
            panic!("{touching:?}");
        };
        assert!((at.x - 1.0).abs() < 1e-12);
        let into = a.interference(&cube(2.0, 1.5, 0.0, 0.0), 0.0);
        assert!(matches!(into, Ok(Interference::Overlapping(v)) if (v - 2.0).abs() < 1e-9));
        // a part swallowed whole is far from the surface and still in the way
        let around = cube(20.0, 0.0, 0.0, 0.0).interference(&a, 0.3);
        assert!(matches!(around, Ok(Interference::Overlapping(v)) if (v - 8.0).abs() < 1e-9));
        for bad in [-1.0, f64::NAN, 2e6] {
            assert_eq!(a.interference(&beside, bad), Err(BadNumber.into()));
        }

        let far = cube(2.0, 50.0, 0.0, 0.0);
        let near = cube(2.0, 3.0, 0.0, 0.0);
        let parts = [&a, &beside, &far, &near];
        let clashes = Solid::interferences(&parts, 0.3).unwrap();
        let [one, other] = clashes.as_slice() else {
            panic!("{clashes:?}");
        };
        assert_eq!([one.first, one.second], [0, 1]);
        assert_eq!([other.first, other.second], [1, 3]);
        assert!(matches!(one.kind, Interference::Tight(_)));
        assert!(matches!(other.kind, Interference::Overlapping(_)));
        assert_eq!(Solid::interferences(&parts[..3], 0.1), Ok(Found::None));
        assert_eq!(Solid::interferences(&[], 0.0), Err(Empty.into()));
    }

    #[test]
    fn grouped_parts_keep_their_faces_and_do_not_touch() {
        let a = cube(2.0, 0.0, 0.0, 0.0);
        let b = cube(2.0, 4.0, 0.0, 0.0);
        let all = Solid::grouped(&[a.clone(), b.clone(), cube(2.0, 8.0, 0.0, 0.0)]).unwrap();
        assert!((all.volume() - 24.0).abs() < 1e-10);
        assert_eq!(all.triangle_count(), 3 * a.triangle_count());
        assert_eq!(all.face_count(), 3 * a.face_count());
        assert_eq!(all.shell_count(), 3);
        for x in [4.0, 5.0, 6.0] {
            let e = Solid::grouped(&[a.clone(), b.clone(), cube(2.0, x, 0.0, 0.0)]).unwrap_err();
            assert_eq!(e.kind, Tangled);
            assert!(
                matches!(e.place, Some(Place::Space(p)) if (p - v3(4.0, 0.0, 0.0)).len() < 2.0)
            );
        }
        assert_eq!(Solid::grouped(&[]).unwrap_err(), Nothing.into());
    }
}
