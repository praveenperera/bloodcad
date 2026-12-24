//! Splines, which a file writes as one word or as one word for each thing that they are

use std::iter::repeat_n;

use bloodcad_kernel::ShapeErrorKind::Mismatch;
use bloodcad_kernel::{EdgeCurve, EdgeSpline, SurfaceSpline, V3};

use super::book::{Id, Record};
use super::drawing::{Drawing, Unread};
use super::scan::Value;
use super::tree::plain_word;
use crate::error::{
    ImportError,
    ImportErrorKind::{BadNumber, BadSyntax, Shape},
};

/// The highest degree that a file may name. The engine refuses far lower ones with its own words
const MOST_DEGREE: f64 = 1000.0;
/// How often a knot may count
const MOST_TIMES: f64 = 100.0;

/// How the record of a spline tells its knots
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KnotRule {
    /// It lists them
    Listed,
    /// All of them are one step apart
    Uniform,
    /// The same, but the ends lie on the first and the last control
    QuasiUniform,
    /// Each piece has controls of its own, and shares only its ends
    Bezier,
}

impl KnotRule {
    /// The knots that a kind without a list has. None when it cannot have so many controls
    fn knots(self, degree: usize, count: usize) -> Vec<f64> {
        if degree == 0 || count <= degree {
            return Vec::new();
        }
        if self == Self::Bezier && !(count - 1).is_multiple_of(degree) {
            return Vec::new();
        }
        let knot = |i: usize| match self {
            Self::Uniform => i,
            Self::Bezier => ((i.max(1) - 1) / degree).min((count - 1) / degree),
            Self::Listed | Self::QuasiUniform => i.clamp(degree, count) - degree,
        };
        (0..=count + degree).map(|i| knot(i) as f64).collect()
    }
}

/// What a spline is made of
struct Parts<'r, 'b> {
    /// The degrees and the controls
    body: &'r Record<'b>,
    rule: KnotRule,
    /// The word that tells the rule, and the knots if it lists them
    knots: &'r Record<'b>,
    weights: Option<&'r Record<'b>>,
    /// It is one word with a name in front
    is_plain: bool,
}

/// The words of a spline curve or surface
struct Words {
    body: &'static str,
    weights: &'static str,
    rules: [(&'static str, KnotRule); 4],
}

const CURVE: Words = Words {
    body: "B_SPLINE_CURVE",
    weights: "RATIONAL_B_SPLINE_CURVE",
    rules: [
        ("B_SPLINE_CURVE_WITH_KNOTS", KnotRule::Listed),
        ("UNIFORM_CURVE", KnotRule::Uniform),
        ("QUASI_UNIFORM_CURVE", KnotRule::QuasiUniform),
        ("BEZIER_CURVE", KnotRule::Bezier),
    ],
};

const SURFACE: Words = Words {
    body: "B_SPLINE_SURFACE",
    weights: "RATIONAL_B_SPLINE_SURFACE",
    rules: [
        ("B_SPLINE_SURFACE_WITH_KNOTS", KnotRule::Listed),
        ("UNIFORM_SURFACE", KnotRule::Uniform),
        ("QUASI_UNIFORM_SURFACE", KnotRule::QuasiUniform),
        ("BEZIER_SURFACE", KnotRule::Bezier),
    ],
};

impl Words {
    /// The parts of a spline. Without them it is something else, whose name is the error
    fn parts<'r, 'b>(
        &self,
        records: &'r [Record<'b>],
        other: &str,
    ) -> Result<Parts<'r, 'b>, Unread> {
        let find = |word| records.iter().find(|r| r.word() == word);
        let body = match records {
            [one] => Some(one),
            _ => find(self.body),
        };
        let rule = records.iter().find_map(|r| {
            let mut rules = self.rules.iter();
            let (_, rule) = rules.find(|(word, _)| *word == r.word())?;
            Some((r, *rule))
        });
        match (body, rule) {
            (Some(body), Some((knots, rule))) => Ok(Parts {
                body,
                rule,
                knots,
                weights: find(self.weights),
                is_plain: records.len() == 1,
            }),
            _ => Err(Unread::Strange(match records {
                [one] => plain_word(one.word()),
                _ => other.into(),
            })),
        }
    }
}

fn degree(r: &Record<'_>, i: usize) -> Result<usize, ImportError> {
    let x = r.real(i)?;
    if (0.0..=MOST_DEGREE).contains(&x) && x.fract() == 0.0 {
        Ok(x as usize)
    } else {
        Err(r.fault(BadNumber))
    }
}

/// How many knots go with so many controls
fn most_knots(degree: usize, controls: usize) -> usize {
    controls + degree + 1
}

/// Every knot as often as the record says. The numbers of times are its value `times`, and the
/// knots its value `knots`
fn knots(r: &Record<'_>, times: usize, knots: usize, most: usize) -> Result<Vec<f64>, ImportError> {
    let (often, each) = (r.reals(times)?, r.reals(knots)?);
    if often.len() != each.len() {
        return Err(r.fault(BadSyntax));
    }
    repeated(&often, &each, most).ok_or(r.fault(BadNumber))
}

/// Each knot as often as it counts, or nothing when that is no number of times
///
/// A spline has room for `most`. The list stops one behind it, so that the spline refuses it, as a few
/// bytes can ask for a hundred knots each
fn repeated(often: &[f64], each: &[f64], most: usize) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    for (&n, &knot) in often.iter().zip(each) {
        if !(1.0..=MOST_TIMES).contains(&n) || n.fract() != 0.0 {
            return None;
        }
        let room = most + 1 - out.len();
        out.extend(repeat_n(knot, room.min(n as usize)));
    }
    Some(out)
}

impl Drawing<'_> {
    /// The controls of a spline of these degrees
    fn controls(
        &mut self,
        r: &Record<'_>,
        ids: &[Id],
        degrees: [usize; 2],
    ) -> Result<Vec<V3>, ImportError> {
        self.count(r, ids.len(), degrees)?;
        let points = ids.iter().map(|&id| self.book.point(id, self.units.scale));
        points.collect()
    }

    /// A curve counts as a surface that is cubic the other way, as edges are looked at more often
    /// than faces
    pub(super) fn spline_curve(&mut self, words: &[Record<'_>]) -> Result<EdgeCurve, Unread> {
        let parts = CURVE.parts(words, "unknown curve")?;
        let r = parts.body;
        let first = usize::from(parts.is_plain);
        let degree = degree(r, first)?;
        let controls = self.controls(r, &r.ids(first + 1)?, [degree, 3])?;
        // after the degree and the controls come the form, whether it is closed and whether it
        // crosses itself
        let at = if parts.is_plain { 6 } else { 0 };
        let knots = match parts.rule {
            KnotRule::Listed => knots(parts.knots, at, at + 1, most_knots(degree, controls.len()))?,
            rule => rule.knots(degree, controls.len()),
        };
        let spline = match parts.weights {
            Some(w) => EdgeSpline::weighted(degree, controls, &knots, &w.reals(0)?),
            None => EdgeSpline::new(degree, controls, &knots),
        };
        Ok(EdgeCurve::Spline(spline.map_err(|e| r.fault(Shape(e)))?))
    }

    pub(super) fn polyline(&mut self, r: &Record<'_>) -> Result<EdgeCurve, ImportError> {
        let controls = self.controls(r, &r.ids(1)?, [1, 1])?;
        let knots = KnotRule::QuasiUniform.knots(1, controls.len());
        let spline = EdgeSpline::new(1, controls, &knots);
        Ok(EdgeCurve::Spline(spline.map_err(|e| r.fault(Shape(e)))?))
    }

    pub(super) fn spline_surface(&mut self, words: &[Record<'_>]) -> Result<SurfaceSpline, Unread> {
        let parts = SURFACE.parts(words, "unknown surface")?;
        let r = parts.body;
        let first = usize::from(parts.is_plain);
        let degrees = [degree(r, first)?, degree(r, first + 1)?];
        let mut rows = Vec::new();
        for row in r.list(first + 2)? {
            rows.push(self.controls(r, &r.ids_in(row)?, degrees)?);
        }
        let Some(wide) = rows.first().map(Vec::len) else {
            return Err(r.fault(BadSyntax).into());
        };
        // after the controls come the form, whether it is closed each way and whether it crosses
        // itself
        let at = if parts.is_plain { 8 } else { 0 };
        let [u, v] = match parts.rule {
            KnotRule::Listed => [
                knots(parts.knots, at, at + 2, most_knots(degrees[0], rows.len()))?,
                knots(parts.knots, at + 1, at + 3, most_knots(degrees[1], wide))?,
            ],
            rule => [
                rule.knots(degrees[0], rows.len()),
                rule.knots(degrees[1], wide),
            ],
        };
        let spline = match parts.weights {
            Some(w) => {
                let weights = weights(w, &rows)?;
                SurfaceSpline::weighted(degrees, &rows, &u, &v, &weights)
            }
            None => SurfaceSpline::new(degrees, &rows, &u, &v),
        };
        Ok(spline.map_err(|e| r.fault(Shape(e)))?)
    }
}

/// The weights of a surface, in lists as long as those of its controls
fn weights(r: &Record<'_>, rows: &[Vec<V3>]) -> Result<Vec<f64>, ImportError> {
    let mismatch = || r.fault(Shape(Mismatch.into()));
    let own: &[Value<'_>] = r.list(0)?;
    if own.len() != rows.len() {
        return Err(mismatch());
    }
    let mut out = Vec::new();
    for (weights, controls) in own.iter().zip(rows) {
        let weights = r.reals_in(weights)?;
        if weights.len() != controls.len() {
            return Err(mismatch());
        }
        out.extend(weights);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::KnotRule::{Bezier, QuasiUniform, Uniform};
    use super::repeated;

    #[test]
    fn knots_that_a_spline_has_no_room_for_are_not_kept() {
        let own = repeated(&[2.0, 1.0, 2.0], &[0.0, 1.0, 2.0], 5);
        assert_eq!(own, Some(vec![0.0, 0.0, 1.0, 2.0, 2.0]));
        // a hundred thousand times a hundred
        let many = vec![100.0; 100_000];
        assert_eq!(repeated(&many, &many, 4), Some(vec![100.0; 5]));
        assert_eq!(repeated(&[1.0, 101.0], &[0.0, 1.0], 4), None);
        assert_eq!(repeated(&[100.0, 0.5], &[0.0, 1.0], 4), None);
    }

    #[test]
    fn a_spline_without_a_list_of_knots_has_those_of_its_kind() {
        assert_eq!(Bezier.knots(2, 5), [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0]);
        assert_eq!(Uniform.knots(1, 3), [0.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(
            QuasiUniform.knots(2, 4),
            [0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0]
        );
        // pieces of two steps do not fit into four controls
        assert!(Bezier.knots(2, 4).is_empty());
        for count in 0..3 {
            assert!(Bezier.knots(0, count).is_empty());
            assert!(Bezier.knots(2, count).is_empty());
        }
    }
}
