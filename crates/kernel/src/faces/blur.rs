//! How far a face may lie off the shape that was asked for, when a grid made it

use super::FaceNumber;
use crate::ids::{Id, Table, Triangle};

/// The error of each face that a grid made, in mm. All other faces follow their shape as closely as
/// their facets do
///
/// It belongs to the faces and not to the solid, so that a grid in one corner of a part leaves the
/// rest as exact as it was
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Blur {
    /// In the order of the numbers, with an error above zero in each
    rows: Vec<(FaceNumber, f64)>,
}

impl Blur {
    /// The same error for the faces up to number `count`
    pub(crate) fn even(count: usize, error: f64) -> Self {
        Self::of_faces((0..count).map(|f| (FaceNumber::new(f), error)))
    }

    /// Takes the errors in any order, with the largest one where a face has several
    fn of_faces(errors: impl Iterator<Item = (FaceNumber, f64)>) -> Self {
        let mut rows: Vec<(FaceNumber, f64)> = errors.filter(|r| r.1 > 0.0).collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        rows.dedup_by_key(|r| r.0);
        Self { rows }
    }

    /// The error of a face, or zero
    pub(crate) fn of(&self, f: FaceNumber) -> f64 {
        self.rows
            .binary_search_by_key(&f, |r| r.0)
            .map_or(0.0, |i| self.rows[i].1)
    }

    /// The same with every error raised to at least this one
    pub(crate) fn raised(&self, least: f64) -> Self {
        let rows = self.rows.iter().map(|&(f, error)| (f, error.max(least)));
        Self {
            rows: rows.collect(),
        }
    }

    /// The same errors when the solid has grown by a map
    pub(crate) fn stretched(&self, by: f64) -> Self {
        Self {
            rows: self
                .rows
                .iter()
                .map(|&(f, error)| (f, error * by))
                .collect(),
        }
    }

    /// These errors and those of a second solid, whose faces come after `count` faces of this one
    pub(crate) fn followed_by(&self, count: usize, next: &Self) -> Self {
        let behind = next.rows.iter().map(|&(f, error)| (f.later(count), error));
        Self {
            rows: self.rows.iter().copied().chain(behind).collect(),
        }
    }

    /// The errors when the surface moved once more, each face by up to `moved` of its number
    ///
    /// Here `count` is how many faces there are
    pub(crate) fn moved_on(&self, count: usize, moved: impl Fn(FaceNumber) -> f64) -> Self {
        let faces = (0..count).map(FaceNumber::new);
        Self::of_faces(faces.map(|f| (f, self.of(f) + moved(f))))
    }

    /// The errors after face `f` became `now[f]`, or went away
    pub(crate) fn renamed(&self, now: impl Fn(FaceNumber) -> Option<FaceNumber>) -> Self {
        Self::of_faces(self.rows.iter().filter_map(|&(f, e)| Some((now(f)?, e))))
    }

    /// Gives a new face with a number behind all others the error of another one
    pub(crate) fn copy(&mut self, from: FaceNumber, to: FaceNumber) {
        let error = self.of(from);
        if error > 0.0 {
            self.rows.push((to, error));
        }
    }

    /// The errors of new faces that take over the triangles of old ones
    pub(crate) fn taken_over(
        &self,
        old: &Table<Triangle, FaceNumber>,
        new: &Table<Triangle, FaceNumber>,
    ) -> Self {
        if self.rows.is_empty() {
            return Self::default();
        }
        Self::of_faces(old.iter().zip(new).map(|(&old, &new)| (new, self.of(old))))
    }
}

#[cfg(test)]
mod tests {
    use crate::faces::blur::Blur;
    use crate::ids::Id;
    use crate::{Affine, BoxPosition, FaceNumber, ORIGIN, Solid, block, v3};

    fn blurred(size: f64, error: f64) -> Solid {
        block(v3(size, size, size), BoxPosition::Center(ORIGIN))
            .unwrap()
            .with_blur(error)
    }

    fn errors(s: &Solid) -> Vec<f64> {
        (0..s.face_count())
            .map(|f| s.grid_error(FaceNumber::new(f)))
            .collect()
    }

    #[test]
    fn a_part_of_a_face_with_a_name_keeps_the_error() {
        let grid = blurred(10.0, 0.25);
        let first = grid.triangles().next().unwrap();
        let named = grid.tagged(&[first], &"spot".into());
        assert_eq!(errors(&named), [0.25; 7]);
    }

    #[test]
    fn edits_carry_the_error_of_each_face() {
        let grid = blurred(10.0, 0.25);
        assert_eq!(grid.most_grid_error(), 0.25);
        let exact = block(v3(4.0, 4.0, 40.0), BoxPosition::Center(ORIGIN)).unwrap();
        assert_eq!(exact.most_grid_error(), 0.0);
        let both = exact.union(&grid).unwrap();
        assert_eq!(errors(&both), [[0.0; 6], [0.25; 6]].concat());
        let cut = grid.cut(&exact).unwrap();
        assert_eq!(errors(&cut), [[0.25; 6], [0.0; 6]].concat());
        let grown = both.moved(Affine::scale(2.0, 2.0, 2.0, ORIGIN)).unwrap();
        assert_eq!(grown.most_grid_error(), 0.5);
        // the walls of the hole stay exact under their new numbers
        let anew = cut.with_faces_by_angle(15.0).unwrap();
        let mut found = errors(&anew);
        found.sort_by(f64::total_cmp);
        assert_eq!(found, [[0.0; 4].as_slice(), &[0.25; 6]].concat());
        let flush = blurred(10.0, 0.25)
            .union(
                &blurred(10.0, 0.75)
                    .moved(Affine::shift(v3(10.0, 0.0, 0.0)))
                    .unwrap(),
            )
            .unwrap()
            .with_flush_faces_joined();
        let used: Vec<f64> = flush
            .face_numbers()
            .iter()
            .map(|&f| flush.grid_error(f))
            .collect();
        // four sides of each run on, and the two ends are their own
        assert_eq!(used.iter().filter(|&&e| e == 0.25).count(), 2);
        assert!(used.iter().all(|&e| e == 0.25 || e == 0.75));
    }

    #[test]
    fn the_largest_error_of_joined_faces_counts() {
        let two = Blur::even(3, 0.5).followed_by(3, &Blur::even(1, 0.75));
        let one = two.renamed(|f| (f.index() != 0).then_some(FaceNumber::new(7)));
        assert_eq!(one.of(FaceNumber::new(7)), 0.75);
        assert_eq!(one.of(FaceNumber::new(0)), 0.0);
    }
}
