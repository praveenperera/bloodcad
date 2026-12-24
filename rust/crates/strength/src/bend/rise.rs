//! How much more the surface of an inner rounding or corner takes than a line into it tells
//!
//! The pull and the bending along a line even out the peak at a rounding, and the line starts at that
//! peak. Beside an inner rounding the stress falls off no faster than beside the end of a crack that is
//! as round (Creager and Paris 1967), beside a round hole (Kirsch) or a hollow ball. A line of length
//! `l` through each of these fields was fitted, and the peak is at most `sqrt(1 + 0.65 l / r)` times
//! what it gives, for a radius `r`
//!
//! At a sharp edge the stress has no end, and a plastic evens it out. What counts there is the stress
//! at some distance `d` from the edge. To round an edge without taking material away never makes a part
//! weaker, so a rounding counts for no more than the sharp edge at its place. Where the line goes through
//! all of the material, the balance of forces gives it the same pull and bending beside both, so they
//! compare as they are. In thicker material the stress at the surface goes with 1 over the root of its
//! radius, and the two are equal at a radius of `8 d`
//!
//! The rim of a face that never moves is such an edge too, by the same rule
//!
//! In the layers, bars with notches that broke tell `d`. Nobody has published any whose notch opens the
//! layers, so there it is a hundredth of that. As no peak falls faster than with the root of the
//! distance, a sharp edge then counts with up to ten times the stress that it has at the other distance

use bloodcad_kernel::V3;

use crate::bend::skin::Skin;
use crate::bend::stress::{FLAT, LONGEST};

/// The distance from a sharp edge, in mm, over which a plastic evens out the stress in its layers
pub(crate) const EVENS: f64 = 0.25;

/// The same for what layers take from each other, see the top of this file
pub(crate) const EVENS_ACROSS: f64 = EVENS / 100.0;

/// See the top of this file. The most that any of the three fields asks for is 0.63
const FALLS: f64 = 0.65;

/// How fast the stress grows toward an edge between two flat sides, as the power of the distance, for
/// the angle in degrees by which they turn into each other (Williams 1952)
const POWERS: [(f64, f64); 6] = [
    (0.0, 0.0),
    (30.0, 0.248),
    (45.0, 0.326),
    (60.0, 0.384),
    (90.0, 0.4555),
    (180.0, 0.5),
];

/// The same power for the rim of a face that does not move, where it meets a free one at a right angle. For
/// a plastic that gets thinner by 0.35 of what it gets longer, `sin^2(90 k) = (1.69 - k^2) / 1.6` has
/// `k = 0.68`, and the power is what that lacks to 1 (Williams 1952). Where the held place ends within a
/// flat face the power is 0.5, which asks for less at all lengths of a line that there are. In fine cells
/// beside the holds of an arm and of a short peg, the stress at 0.25 mm was 0.96 to 1.07 times that of the
/// line, and this makes 1.05 of it
const HELD: f64 = 0.32;

/// What the surface is like at a place
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rise {
    /// Flat, or bent outward
    None,
    /// Part of an inner rounding
    Round {
        /// In mm
        radius: f64,
        /// How much two of its flat pieces turn into each other here, as one of [`POWERS`]
        power: f64,
    },
    /// An inner edge
    Edge {
        /// How much its sides turn into each other, as one of [`POWERS`]
        power: f64,
    },
    /// On a place that does not move, or at its rim
    Held,
}

impl Rise {
    /// At most so many times what a line tells is the stress that counts at the surface, if the stress at
    /// the distance `evens` from a sharp edge does
    pub(crate) fn times(self, line: Reach, evens: f64) -> f64 {
        let long = line.long;
        match self {
            Self::None => 1.0,
            Self::Round { radius, power } => {
                let round = Self::surface(radius, long).min(Self::twin(radius, line, evens));
                // the edges between its flat pieces come from cutting it into triangles
                round.max(beside(power, long, EVENS)).max(1.0)
            }
            Self::Edge { power } => {
                // the end of a crack comes out like a rounding without a radius
                let slack = bloodcad_trig::pow(2.0 * FALLS, power);
                (slack * beside(power, long, evens)).max(1.0)
            }
            // no edge of the print, so its layers count like the plastic
            Self::Held => beside(HELD, long, EVENS).max(1.0),
        }
    }

    /// What the surface of a rounding takes
    fn surface(radius: f64, long: f64) -> f64 {
        (1.0 + FALLS * long / radius).sqrt()
    }

    /// What a sharp edge at the place of a rounding counts for
    fn twin(radius: f64, line: Reach, evens: f64) -> f64 {
        // in thick material the line at a rounding has less of the peak than the one at the edge
        let lacks = if line.is_through { 0.0 } else { radius };
        let twin = (lacks + FALLS * line.long) / (8.0 * evens);
        twin.sqrt().max(1.0)
    }

    /// The radius of a rounding of which a shorter line would tell more
    pub(crate) fn radius(self, line: Reach, evens: f64) -> Option<f64> {
        match self {
            Self::Round { radius, .. }
                if Self::surface(radius, line.long) < Self::twin(radius, line, evens) =>
            {
                Some(radius)
            }
            _ => None,
        }
    }

    pub(crate) fn is_edge(self) -> bool {
        matches!(self, Self::Edge { .. })
    }

    /// The one that asks for more
    pub(crate) fn or(self, other: Self) -> Self {
        let much = |r: Self| r.times(Reach::LONGEST, EVENS_ACROSS);
        if much(other) > much(self) {
            other
        } else {
            self
        }
    }
}

/// How far a line goes into the material
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    /// In mm
    pub(crate) long: f64,
    /// It leaves the material at its other end
    pub(crate) is_through: bool,
}

impl Reach {
    /// The one for which a peak counts the most
    pub(crate) const LONGEST: Self = Self {
        long: LONGEST,
        is_through: false,
    };
}

/// A field that grows with this power toward an edge, at a distance from it, over the start of the line
/// through it
fn beside(power: f64, long: f64, from: f64) -> f64 {
    let start = 4.0 / (1.0 - power) - 6.0 / (2.0 - power);
    bloodcad_trig::pow(long / from, power) / start
}

/// What each side of each triangle is like
pub(crate) fn rises(s: &Skin) -> Vec<[Rise; 3]> {
    let count = s.triangles.len() as u32;
    // how much each side turns inward, as an angle, or nothing if it does not
    let turns: Vec<[Option<f64>; 3]> = (0..count)
        .map(|t| std::array::from_fn(|side| turn_inward(s, t, side)))
        .collect();
    let is_shallow = |turn: &f64| bloodcad_trig::cos(*turn) > FLAT;
    // the turning of a triangle over its area, which is 1 over the radius of a cylinder
    let curve = |t: u32| {
        let places = s.places(t);
        let long = |j: usize| places[(j + 1) % 3].distance_to(places[j]);
        let of = |j: usize| turns[t as usize][j].filter(is_shallow).unwrap_or(0.0) * long(j);
        (0..3).map(of).sum::<f64>() / s.normal(t).len().max(f64::MIN_POSITIVE)
    };
    // a flat piece of a rounding turns inward at its other side as well
    let is_piece = |t: u32, side: usize| {
        let edge = [side, (side + 1) % 3].map(|j| s.places(t)[j]);
        let along = (edge[1] - edge[0]).unit();
        let far = |p: V3| (p - edge[0]).cross(along).len();
        let own = s.normal(t).unit();
        let is_level = |&u: &u32| s.normal(u).unit().dot(own) > 1.0 - 1e-9;
        let level = s.beside[t as usize].into_iter().filter(is_level);
        std::iter::once(t).chain(level).any(|u| {
            let places = s.places(u);
            (0..3).any(|j| {
                let middle = (places[j] + places[(j + 1) % 3]) * 0.5;
                turns[u as usize][j].is_some_and(|turn| is_shallow(&turn))
                    && far(middle) > 1e-6 * (edge[1] - edge[0]).len()
            })
        })
    };
    (0..count)
        .map(|t| {
            std::array::from_fn(|side| {
                let Some(turn) = turns[t as usize][side] else {
                    return Rise::None;
                };
                let power = power(turn.to_degrees());
                let other = s.beside[t as usize][side];
                let back = (0..3).find(|&k| s.beside[other as usize][k] == t);
                let is_round = is_shallow(&turn)
                    && (is_piece(t, side) || back.is_some_and(|back| is_piece(other, back)));
                if is_round {
                    let radius = 1.0 / curve(t).max(curve(other));
                    Rise::Round { radius, power }
                } else {
                    Rise::Edge { power }
                }
            })
        })
        .collect()
}

/// By what angle a triangle and the one beside it turn into the room outside, if they do
fn turn_inward(s: &Skin, t: u32, side: usize) -> Option<f64> {
    /// Less is rounding of the places
    const NOTHING: f64 = 1e-6;
    let other = s.beside[t as usize][side];
    let (a, b): (V3, V3) = (s.normal(t).unit(), s.normal(other).unit());
    let own = s.places(t);
    let along = (own[(side + 1) % 3] - own[side]).unit();
    let sin = -a.cross(b).dot(along);
    let turn = bloodcad_trig::atan2(sin, a.dot(b));
    // the sides of a slit without a width turn by half a circle, with a sign that rounding decides
    let turn = if a.dot(b) < 0.0 && sin.abs() < NOTHING {
        turn.abs()
    } else {
        turn
    };
    (turn > NOTHING).then_some(turn)
}

fn power(degrees: f64) -> f64 {
    let next = POWERS.iter().position(|p| p.0 >= degrees);
    let next = next.unwrap_or(POWERS.len() - 1).max(1);
    let ((from, low), (to, high)) = (POWERS[next - 1], POWERS[next]);
    low + (high - low) * ((degrees - from) / (to - from)).min(1.0)
}

#[cfg(test)]
mod tests {
    use bloodcad_kernel::v3;

    use super::*;

    /// The start of a line that is laid through a field by least squares, from the surface on
    fn fitted(field: impl Fn(f64) -> f64, long: f64) -> f64 {
        let steps = 20_000;
        let (mut mean, mut slanted) = (0.0, 0.0);
        for n in 0..steps {
            let x = (f64::from(n) + 0.5) / f64::from(steps);
            let much = field(x * long) / f64::from(steps);
            mean += much;
            slanted += much * x;
        }
        4.0 * mean - 6.0 * slanted
    }

    /// A line that ends within the material
    fn thick(long: f64) -> Reach {
        Reach {
            long,
            is_through: false,
        }
    }

    /// Lines through a web carry the same beside any groove that leaves as much, so the rises compare
    #[test]
    fn in_a_web_rounder_is_never_worse() {
        for evens in [EVENS, EVENS_ACROSS] {
            for long in [0.85, 1.6, 2.0, 3.0, 3.99] {
                let line = Reach {
                    long,
                    is_through: true,
                };
                let mut before = Rise::Edge { power: 0.5 }.times(line, evens);
                for radius in [0.001, 0.02, 0.1, 0.5, 1.0, 2.0, 5.0, 50.0] {
                    let round = Rise::Round { radius, power: 0.0 }.times(line, evens);
                    assert!(round <= before, "{long} {radius}: {round}, {before}");
                    let surface = (1.0 + 0.65 * long / radius).sqrt();
                    let edge = Rise::Edge { power: 0.5 }.times(line, evens);
                    assert!(round >= 0.999 * surface.min(edge));
                    before = round;
                }
            }
        }
        // a groove with a radius of 1 mm that leaves 2 mm, bent: 1.6 times the formula at its surface
        let line = Reach {
            long: 2.0,
            is_through: true,
        };
        let round = Rise::Round {
            radius: 1.0,
            power: 0.0,
        };
        assert_eq!(round.times(line, EVENS), 1.0);
        assert!((round.times(line, EVENS_ACROSS) - 1.517).abs() < 1e-3);
    }

    /// The stress before a crack whose end has a radius, for the same load
    fn crack(radius: f64, x: f64) -> f64 {
        let from = x + radius / 2.0;
        (1.0 + radius / 2.0 / from) / from.sqrt()
    }

    #[test]
    fn no_field_beside_a_rounding_falls_off_faster() {
        // each around a radius of 1, by the distance from the surface
        let end = |x: f64| crack(1.0, x);
        let hole = |x: f64| {
            let a = 1.0 / (1.0 + x);
            (2.0 + bloodcad_trig::pow(a, 2.0) + 3.0 * bloodcad_trig::pow(a, 4.0)) / 2.0
        };
        let ball = |x: f64| {
            let a = 1.0 / (1.0 + x);
            1.0 + (4.0 - 5.0 * 0.35) / 10.5 * bloodcad_trig::pow(a, 3.0)
                + 9.0 / 10.5 * bloodcad_trig::pow(a, 5.0)
        };
        let round = Rise::Round {
            radius: 1.0,
            power: 0.0,
        };
        for long in [0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0] {
            for (name, field) in [
                ("crack", &end as &dyn Fn(f64) -> f64),
                ("hole", &hole),
                ("ball", &ball),
            ] {
                let peak = round.times(thick(long), EVENS_ACROSS) * fitted(field, long);
                assert!(peak >= field(0.0), "{name} {long}: {peak}");
                // and for short lines it is close
                assert!(
                    long > 0.5 || peak < 1.1 * field(0.0),
                    "{name} {long}: {peak}"
                );
            }
        }
    }

    #[test]
    fn a_rounding_counts_up_to_the_edge_at_its_place() {
        // the exact start of the line at a sharp end, as sums over steps miss the tip
        let sharp = |long: f64| 4.0 / long.sqrt();
        assert!((fitted(|x| crack(0.0, x), 4.0) / sharp(4.0) - 1.0).abs() < 0.02);
        for evens in [EVENS, EVENS_ACROSS] {
            let at_edge = crack(0.0, evens);
            for long in [0.8_f64, 1.6, 4.0] {
                let edge = Rise::Edge { power: 0.5 }.times(thick(long), evens) * sharp(long);
                assert!(edge >= at_edge && edge < 1.2 * at_edge.max(sharp(long)));
                for radius in [0.02, 0.1, 0.25, 0.5, 1.0, 1.9, 2.0, 3.0, 6.0] {
                    let line = fitted(|x| crack(radius, x), long);
                    let power = 0.0;
                    let much = Rise::Round { radius, power }.times(thick(long), evens) * line;
                    let needs = crack(radius, 0.0).min(at_edge);
                    assert!(much >= 0.99 * needs, "{long} {radius}: {much} for {needs}");
                    // and a sharper place is no milder, up to how closely the line tells it
                    assert!(much <= 1.03 * edge, "{long} {radius}: {much}, sharp {edge}");
                }
            }
            // both ways to count meet at this radius
            assert!((crack(8.0 * evens, 0.0) / at_edge - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn an_edge_counts_with_the_stress_beside_it() {
        for (degrees, power) in POWERS {
            let of = |x: f64| bloodcad_trig::pow(x, -power);
            for long in [0.8, 1.6, 4.0] {
                let line = fitted(of, long);
                let edge = |evens: f64| Rise::Edge { power }.times(thick(long), evens) * line;
                let (within, across) = (edge(EVENS), edge(EVENS_ACROSS));
                assert!(within >= 0.98 * of(EVENS), "{degrees} {long}: {within}");
                assert!(
                    across >= 0.98 * of(EVENS_ACROSS),
                    "{degrees} {long}: {across}"
                );
                assert!(across >= within);
            }
            // ten times for the end of a slit, and less for an edge that opens wide
            let ten = of(EVENS_ACROSS) / of(EVENS);
            assert!(
                ten <= 10.0 + 1e-9 && (power < 0.5 || ten > 9.999),
                "{degrees}: {ten}"
            );
        }
    }

    /// Triangles cut a rounding into flat pieces, and none of their edges is one of the part
    #[test]
    fn a_rounding_is_told_from_an_edge() {
        use bloodcad_kernel::{Affine, BoxPosition, RoundOptions, block, cylinder};

        use crate::bend::skin::Turn;
        let from = block(v3(40.0, 40.0, 10.0), BoxPosition::Center(V3::default())).unwrap();
        let lie = Affine::shift(v3(0.0, 0.0, 5.0));
        let of = |tool: bloodcad_kernel::Solid| {
            let part = from.cut(&tool.moved(lie).unwrap()).unwrap();
            let skin = Skin::new(&part, Turn::number(0));
            let all = rises(&skin).into_iter().flatten();
            all.filter(|r| *r != Rise::None).collect::<Vec<_>>()
        };
        for radius in [1.0, 5.0] {
            let long = RoundOptions::default();
            let hole = cylinder(radius, 40.0, long).unwrap();
            let all = of(hole.moved(Affine::shift(v3(0.0, 0.0, -20.0))).unwrap());
            assert!(all.len() > 20);
            for rise in all {
                let Rise::Round { radius: found, .. } = rise else {
                    panic!("{rise:?} in a hole of {radius}")
                };
                assert!((found / radius - 1.0).abs() < 0.1, "{found} for {radius}");
            }
        }
        // the walls of a pocket meet its floor and each other in edges
        let all = of(block(v3(8.0, 8.0, 8.0), BoxPosition::Center(V3::default())).unwrap());
        assert!(
            !all.is_empty() && all.iter().all(|r| r.is_edge()),
            "{all:?}"
        );
        // the walls of this one lean by 10 degrees, and one line parts its floor
        let wide = 30.0 * bloodcad_trig::tan(10f64.to_radians());
        let roof = block(
            v3(60.0, 60.0, 20.0),
            BoxPosition::Center(v3(0.0, 0.0, 10.0)),
        )
        .unwrap();
        let lean = |by: f64| roof.moved(Affine::turn_y(by)).unwrap();
        let valley = lean(5.0).union(&lean(-5.0)).unwrap();
        let cut = from.cut(&valley).unwrap();
        let skin = Skin::new(&cut, Turn::number(0));
        let all: Vec<Rise> = rises(&skin).into_iter().flatten().collect();
        assert!(
            all.iter().all(|r| !matches!(r, Rise::Round { .. })),
            "{all:?} {wide}"
        );
    }

    #[test]
    fn powers_lie_between_those_of_known_angles() {
        assert_eq!(power(0.0), 0.0);
        assert!((power(15.0) - 0.124).abs() < 1e-12);
        assert!((power(90.0) - 0.4555).abs() < 1e-12);
        assert_eq!(power(200.0), 0.5);
    }
}
