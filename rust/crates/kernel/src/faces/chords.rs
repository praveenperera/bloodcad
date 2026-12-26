//! How far the facets of a face may lie off the curved shape that they follow

use super::FaceNumber;
use crate::ids::{Id, Table, Triangle};

/// What the step that made a face promised about its facets: no place of the shape is farther than
/// this from them, in mm
///
/// A face without a row has no promise, so whatever forgets to hand one on leaves a face that nobody
/// takes for exact. Another surface behind a number takes the promise of that number away
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Chords {
    /// In the order of the numbers, each once
    rows: Vec<(FaceNumber, f64)>,
}

impl Chords {
    /// The same promise for the faces up to number `count`
    pub(crate) fn even(count: usize, chord: f64) -> Self {
        Self {
            rows: (0..count).map(|f| (FaceNumber::new(f), chord)).collect(),
        }
    }

    /// The promises for the faces up to number `count`, out of those of all faces that go into each
    ///
    /// The largest one counts, and a single one without a promise leaves none
    fn gathered(count: usize, each: impl Iterator<Item = (FaceNumber, Option<f64>)>) -> Self {
        let mut found: Table<FaceNumber, Option<Option<f64>>> = Table::filled(count, None);
        for (f, chord) in each {
            found[f] = Some(match found[f] {
                None => chord,
                Some(known) => known.zip(chord).map(|(a, b)| a.max(b)),
            });
        }
        let rows = found
            .numbered()
            .filter_map(|(f, chord)| Some((f, chord.flatten()?)));
        Self {
            rows: rows.collect(),
        }
    }

    /// The promise for a face, if it has one
    pub(crate) fn of(&self, f: FaceNumber) -> Option<f64> {
        let row = self.rows.binary_search_by_key(&f, |r| r.0).ok()?;
        Some(self.rows[row].1)
    }

    /// The same promises when the solid has grown by a map
    pub(crate) fn stretched(&self, by: f64) -> Self {
        let rows = self.rows.iter().map(|&(f, chord)| (f, chord * by));
        Self {
            rows: rows.collect(),
        }
    }

    /// These promises and those of a second solid, whose faces come after `count` faces of this one
    pub(crate) fn followed_by(&self, count: usize, next: &Self) -> Self {
        let behind = next.rows.iter().map(|&(f, chord)| (f.later(count), chord));
        Self {
            rows: self.rows.iter().copied().chain(behind).collect(),
        }
    }

    /// The promises after each of `count` faces became `now[f]`, or went away
    pub(crate) fn renamed(
        &self,
        count: usize,
        now: impl Fn(FaceNumber) -> Option<FaceNumber>,
    ) -> Self {
        if self.rows.is_empty() {
            return Self::default();
        }
        let faces = (0..count).map(FaceNumber::new);
        let moved = faces.filter_map(|f| Some((now(f)?, self.of(f))));
        Self::gathered(count, moved)
    }

    /// Gives a new face with a number behind all others the promise of another one
    pub(crate) fn copy(&mut self, from: FaceNumber, to: FaceNumber) {
        if let Some(chord) = self.of(from) {
            self.rows.push((to, chord));
        }
    }

    /// Takes the promise of a face away
    pub(crate) fn forget(&mut self, f: FaceNumber) {
        self.rows.retain(|r| r.0 != f);
    }

    /// The promises of `count` new faces that take over the triangles of old ones
    pub(crate) fn taken_over(
        &self,
        old: &Table<Triangle, FaceNumber>,
        new: &Table<Triangle, FaceNumber>,
        count: usize,
    ) -> Self {
        if self.rows.is_empty() {
            return Self::default();
        }
        let each = old.iter().zip(new).map(|(&old, &new)| (new, self.of(old)));
        Self::gathered(count, each)
    }
}

#[cfg(test)]
mod tests {
    use super::Chords;
    use crate::affine::Affine;
    use crate::curve::Curve;
    use crate::faces::FaceNumber;
    use crate::ids::Id;
    use crate::path::Path;
    use crate::primitive::{BoxPosition, block};
    use crate::profile::Profile;
    use crate::solid::Solid;
    use crate::surface::Surface;
    use crate::sweep::extrude;
    use crate::tolerance::Tolerance;
    use crate::vector::{ORIGIN, V2, v2, v3};

    /// A prism over a wave, which has a free wall
    fn wave(tolerance: Tolerance) -> Solid {
        let mut path = Path::start(v2(-10.0, 0.0)).unwrap();
        path.line_to(v2(10.0, 0.0)).unwrap();
        path.cubic_to(v2(4.0, 9.0), v2(-4.0, 9.0), v2(-10.0, 0.0))
            .unwrap();
        let profile = Profile::new(path.close().unwrap()).unwrap();
        extrude(&profile, 5.0, tolerance).unwrap()
    }

    fn free(s: &Solid) -> FaceNumber {
        let mut all = s.face_numbers().iter().copied();
        all.find(|&f| s.surface(f) == Some(Surface::Free))
            .expect("a free wall")
    }

    const CURVE: Curve = Curve::Bezier {
        from: V2 { x: 10.0, y: 0.0 },
        a: V2 { x: 4.0, y: 9.0 },
        b: V2 { x: -4.0, y: 9.0 },
        to: V2 { x: -10.0, y: 0.0 },
    };

    /// How far the curve goes from the outline of its facets, at many places
    fn farthest(s: &Solid, stretch: f64) -> f64 {
        let own = free(s);
        let sides = s.triangles().filter(|&t| s.face_numbers()[t] == own);
        let sides: Vec<_> = sides.map(|t| s.triangle(t)).collect();
        let off = |t: f64| {
            let p = CURVE.at(t);
            let p = v3(p.x * stretch, p.y * stretch, 2.5 * stretch);
            let each = sides
                .iter()
                .map(|&t| crate::nearest::closest_on_triangle(p, t).distance_to(p));
            each.fold(f64::INFINITY, f64::min)
        };
        (0..=1000)
            .map(|i| off(f64::from(i) / 1000.0))
            .fold(0.0, f64::max)
    }

    #[test]
    fn a_wall_over_a_curve_promises_no_less_than_its_facets_are_off() {
        for chord in [0.01, 0.2] {
            let s = wave(Tolerance::new(chord, 45.0).unwrap());
            let promised = s.chord_bound(free(&s)).expect("a promise");
            let off = farthest(&s, 1.0);
            assert!(off > 0.1 * chord && off <= promised, "{off} {promised}");
            // a stretch takes the promise along
            let large = s.moved(Affine::scale(10.0, 10.0, 10.0, ORIGIN)).unwrap();
            let grown = large.chord_bound(free(&large)).expect("a promise");
            assert!((grown - 10.0 * promised).abs() < 1e-9);
            let off = farthest(&large, 10.0);
            assert!(off > chord && off <= grown, "{off} {grown}");
        }
    }

    #[test]
    fn a_cut_keeps_the_promise_and_another_surface_loses_it() {
        let s = wave(Tolerance::STANDARD);
        let own = free(&s);
        let bar = block(v3(4.0, 40.0, 2.0), BoxPosition::Center(v3(0.0, 0.0, 2.5))).unwrap();
        let cut = s.cut(&bar).unwrap();
        assert_eq!(cut.chord_bound(own), s.chord_bound(own));
        let behind = bar.cut(&s).unwrap();
        assert_eq!(behind.chord_bound(own.behind(&bar)), s.chord_bound(own));
        let joined = cut.with_flush_faces_joined();
        assert_eq!(joined.chord_bound(own), s.chord_bound(own));

        let mut faces = s.faces().clone();
        faces.set_surface(own, Surface::Free);
        assert_eq!(s.clone().with_faces(faces).chord_bound(own), None);
        // nobody knows what a file was made from
        let read = s.to_mesh().to_solid().unwrap();
        assert!(
            read.face_numbers()
                .iter()
                .all(|&f| read.chord_bound(f).is_none())
        );
    }

    #[test]
    fn faces_that_become_one_have_the_largest_promise_or_none() {
        let number = FaceNumber::new;
        let all = Chords::even(2, 0.5).followed_by(2, &Chords::even(1, 0.75));
        let joined = all.renamed(4, |f| Some(number(f.row() % 2)));
        // the last of the four has none
        assert_eq!([0, 1].map(|f| joined.of(number(f))), [Some(0.75), None]);
        let kept = all.renamed(4, |f| (f.row() < 3).then_some(number(0)));
        assert_eq!(kept.of(number(0)), Some(0.75));
    }
}
