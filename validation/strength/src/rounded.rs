//! How a rounding counts: by the stress at its surface, and never by more than a sharp edge in its place would
//!
//! To fill a sharp corner with a rounding never makes a part weaker. Along the layers a sharp edge counts by the stress a
//! little way off, which can be less than that at the surface of a rounding. So a case with a rounding names a second
//! case, its twin, which is the same part with a sharp edge there

use std::path::Path;

use crate::Trouble;
use crate::bench::{read, text_of};
use crate::case::{Case, Push, Question};
use crate::expected::{Expected, Ring, Sure, digest};
use crate::judge::{INNER, NEAR, at_distance};

/// A case with its part, and the expected answer if it has one that belongs to exactly this part and text
pub struct Stored {
    /// The part
    pub stl: Vec<u8>,
    /// The case
    pub case: Case,
    /// Of both
    pub digest: String,
    /// The answer of the simulation, as its file says
    pub expected: Option<Expected>,
}

impl Stored {
    /// Reads a case of a folder with what the simulation found
    pub fn read(folder: &Path, name: &str) -> Result<Self, Trouble> {
        let case = Case::parse(&text_of(&folder.join(format!("{name}.txt")))?)?;
        let stl = read(&folder.join(&case.part))?;
        let digest = digest(&stl, &case);
        let file = folder.join(format!("{name}.expected"));
        let expected = if file.exists() {
            Some(Expected::parse(&text_of(&file)?)?)
        } else {
            None
        };
        let expected = expected.filter(|own| own.digest == digest);
        Ok(Self {
            stl,
            case,
            digest,
            expected,
        })
    }

    /// The same, in which a rounding counts by no more than the sharp edge of the twin
    pub fn read_with_twin(folder: &Path, name: &str) -> Result<Self, Trouble> {
        let own = Self::read(folder, name)?;
        let (Some(expected), Some(twin)) = (&own.expected, &own.case.sharp) else {
            return Ok(own);
        };
        let wrong =
            |why: &str| Trouble::Contradiction(format!("{name} and its twin {twin}: {why}"));
        let sharp = Self::read(folder, twin)?;
        let times = own.case.times(&sharp.case).ok_or_else(|| {
            wrong("one has another plastic, direction, hold, or load that is no multiple")
        })?;
        let sharp = sharp
            .expected
            .ok_or_else(|| wrong("the twin has no answer"))?;
        let expected = Some(no_more_than(expected, &sharp, times));
        Ok(Self { expected, ..own })
    }
}

impl Case {
    /// How many times the loads of another case this one has, if all else is the same but the part and the limits
    fn times(&self, other: &Self) -> Option<f64> {
        let is_same = self.stuff == other.stuff
            && self.inside == other.inside
            && self.up == other.up
            && self.holds == other.holds
            && self.question == Question::Carries
            && other.question == Question::Carries
            && self.loads.len() == other.loads.len();
        let mut all = self.loads.iter().zip(&other.loads).map(|(a, b)| {
            let (Push::Force(own), Push::Force(its)) = (a.1, b.1) else {
                return None;
            };
            let times = own.dot(its) / its.dot(its);
            (a.0 == b.0 && times > 0.0 && (own - its * times).len() < 1e-6 * own.len())
                .then_some(times)
        });
        let first = all.next()??;
        let is_one = all.all(|own| own.is_some_and(|own| (own / first - 1.0).abs() < 1e-9));
        (is_same && is_one).then_some(first)
    }
}

fn no_more_than(own: &Expected, sharp: &Expected, times: f64) -> Expected {
    let lower = |a: Sure, b: Sure| {
        let b = Sure {
            value: b.value * times,
            off: b.off * times,
        };
        if b.value < a.value { b } else { a }
    };
    // where the layers are pulled apart a sharp edge counts many times over, and only its stress is known there. The same
    // number stands for its strain
    let inner = sharp.beside_inner.map(|one| Sure {
        value: INNER * one.value,
        off: INNER * one.off,
    });
    let rings = |own: &[Ring], sharp: &[Ring]| {
        // however far away one looks at a rounding, its twin counts by the one distance that the rule names
        let edge = at_distance(sharp, NEAR);
        let both = own.iter().map(|a| Ring {
            along: lower(a.along, edge.along),
            along_push: lower(a.along_push, edge.along_push),
            across: inner.map_or(a.across, |most| {
                // the twin also counts with what pulls at its other places, and that may be more than at the edge
                let edge = edge.across;
                let most = if edge.value > most.value { edge } else { most };
                lower(a.across, most)
            }),
            ..*a
        });
        both.collect()
    };
    Expected {
        at_surface: Some([own.strain.clone(), own.stress.clone()]),
        strain: rings(&own.strain, &sharp.strain),
        stress: rings(&own.stress, &sharp.stress),
        ..own.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUND: &str = "part a.stl\nstiffness 2000 ratio 0.35\nallowed along 0.01 across 0.005\nsolid\nup 0 0 1\n\
        hold face 0 5 2 facing -1 0 0 size 10 4 along 0 1 0\n\
        load face 80 5 2 facing 1 0 0 size 10 4 along 0 1 0 force 400 0 0\n";

    fn expected(rows: &str) -> Expected {
        Expected::parse(&format!(
            "digest x\npoints 1 2\ntimes 1\nway 1 0\nfarthest 1 0\n{rows}\
             strain 0 along 0 0 push 0 0 across 0 0 push 0 0 slide 0 0\n\
             strain 1 along 0 0 push 0 0 across 0 0 push 0 0 slide 0 0\nfitted even whole 0 0 between 0 0\nfitted near whole 0 0 between 0 0\n"
        ))
        .unwrap()
    }

    #[test]
    fn a_rounding_counts_by_no_more_than_the_sharp_edge_at_the_same_load() {
        let round = Case::parse(ROUND).unwrap();
        let half = ROUND.replace("force 400", "force 200");
        let times = round.times(&Case::parse(&half).unwrap()).unwrap();
        assert!((times - 2.0).abs() < 1e-12);
        let row = |kind: &str, away: f64, along: f64| {
            format!("{kind} {away} along {along} 0 push 0 0 across 0.001 0 push 0 0 slide 0 0\n")
        };
        // the rounding has 0.02 at its surface, and at twice its load the twin has 0.012, 0.25 mm away from the edge. What
        // the twin has 1 mm away counts for nothing
        let own = expected(&(row("stress", 0.25, 0.02) + &row("stress", 1.0, 0.02)));
        let sharp = expected(&(row("stress", 0.25, 0.006) + &row("stress", 1.0, 0.004)));
        let out = no_more_than(&own, &sharp, times);
        let along: Vec<f64> = out.stress.iter().map(|ring| ring.along.value).collect();
        assert_eq!(along, [0.012, 0.012]);
        assert_eq!(out.at_surface.as_ref().unwrap()[1], own.stress);
        // a milder rounding keeps its own number
        assert_eq!(out.stress[0].across.value, 0.001);
        // across the layers the sharp edge counts ten times, and what nobody looked at bounds nothing
        let across = |beside: Option<f64>, elsewhere: f64| {
            let mut sharp = sharp.clone();
            sharp.beside_inner = beside.map(|value| Sure { value, off: 0.0 });
            for ring in sharp.strain.iter_mut().chain(&mut sharp.stress) {
                ring.across.value = elsewhere;
            }
            let mut own = own.clone();
            for ring in &mut own.strain {
                ring.across.value = 0.001;
            }
            let out = no_more_than(&own, &sharp, times);
            assert_eq!(out.strain[0].across.value, out.stress[0].across.value);
            out.stress[0].across.value
        };
        assert_eq!(across(None, 0.00001), 0.001);
        assert_eq!(across(Some(0.0002), 0.00001), 0.001);
        assert_eq!(across(Some(0.00002), 0.00001), 0.0004);
        // what pulls elsewhere on the twin as well is no work of the rounding, so the cap leaves it
        assert_eq!(across(Some(0.00002), 0.0003), 0.0006);
        assert_eq!(no_more_than(&own, &sharp, 10.0).stress[0].along.value, 0.02);
    }

    #[test]
    fn a_twin_that_asks_something_else_is_none() {
        let round = Case::parse(ROUND).unwrap();
        for (from, to) in [
            ("force 400 0 0", "force 400 0 1"),
            ("force 400 0 0", "force -400 0 0"),
            ("up 0 0 1", "up 1 0 0"),
            ("stiffness 2000", "stiffness 2100"),
            ("hold face 0 5 2", "hold face 0 5 3"),
        ] {
            let other = Case::parse(&ROUND.replace(from, to)).unwrap();
            assert_eq!(round.times(&other), None, "{to}");
        }
    }
}
