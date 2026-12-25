//! Loose parts that hold each other and slide over a floor with ribs and holes of any width

use feruscad_kernel::{Affine, Motion, MotionError, PartRest, v3};

use super::{Bar, MechanismVerdict, hash_of, slide, way, whole};
use crate::dice::Dice;

/// A stretch of the way that is shorter holds nobody for sure, in mm
const SHORT: f64 = 5e-3;

/// The room between the lanes in which the parts stand beside each other, in mm
const LANE: f64 = 10.0;

pub(in super::super) struct StackCase {
    loose: Vec<Vec<Bar>>,
    floor: Vec<Bar>,
    place: Affine,
    long: f64,
    most: f64,
    is_backwards: bool,
}

/// How deep the parts are on one stretch of the way
struct Level {
    length: f64,
    sinks: Vec<f64>,
}

impl StackCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let long = d.tiny(1.0, 3.0);
        let (mut loose, mut floor) = (Vec::new(), Vec::new());
        for k in 0..=d.row(5) {
            let y = LANE * k as f64;
            let w = d.tiny(-1.0, 0.7);
            let x = d.between(0.0, 1.0) * (3.0 - w).max(0.0);
            let lift = d.between(0.2, 1.5);
            // a foot on the floor, and a tongue for the next part
            let mut part = vec![
                Bar::new(v3(x, y, lift), v3(x + w, y + 4.0, 8.0)),
                Bar::new(v3(0.0, y + 3.0, 5.0), v3(3.0, y + 9.0, 5.5)),
            ];
            if k > 0 {
                let above = 5.5 + d.tiny(-2.0, 0.0);
                part.push(Bar::new(
                    v3(0.0, y - 4.0, above),
                    v3(3.0, y + 1.0, above + 0.5),
                ));
                if d.one_in(2) {
                    let below = 5.0 - d.tiny(-2.0, 0.0);
                    part.push(Bar::new(
                        v3(0.0, y - 4.0, below - 0.5),
                        v3(3.0, y + 1.0, below),
                    ));
                }
            }
            loose.push(part);
            // the floor of that lane goes on from one place to the next
            let strip = |from: f64, to: f64, top: f64| {
                Bar::new(v3(from, y - 1.0, -3.0), v3(to, y + 5.0, top))
            };
            let mut at = -5.0;
            let end = long + 12.0;
            for _ in 0..d.pick(4) {
                let next = at + d.between(0.01, 1.0) * (end - at) * 0.6;
                // about as wide as the foot, or of any width
                let wide = if d.one_in(2) {
                    w * d.between(0.5, 1.5)
                } else {
                    d.tiny(-1.5, 0.7)
                };
                if next + wide > end - 0.5 {
                    break;
                }
                floor.push(strip(at, next, 0.0));
                match d.row(4) {
                    // nothing at all
                    0 => {}
                    1 => floor.push(strip(next, next + wide, -d.tiny(-2.0, 0.0))),
                    _ => floor.push(strip(next, next + wide, lift * d.between(0.02, 0.9))),
                }
                at = next + wide;
            }
            floor.push(strip(at, end, 0.0));
        }
        Self {
            loose,
            floor,
            place: d.place(50.0),
            long,
            most: d.tiny(-1.7, 0.0),
            is_backwards: d.one_in(2),
        }
    }

    fn run(&self) -> Result<Vec<PartRest>, MotionError> {
        let going = slide(way(self.place, v3(1.0, 0.0, 0.0)), 1.0);
        let mut parts: Vec<_> = self.loose.iter().enumerate().collect();
        if self.is_backwards {
            parts.reverse();
        }
        let start = Motion::new(0.0, self.long)?;
        let start = start.with_part("floor", whole(&self.floor, self.place)?, &[])?;
        let m = parts.into_iter().try_fold(start, |m, (k, bars)| {
            m.with_part(&format!("{k}"), whole(bars, self.place)?, &[going])
        })?;
        m.at_rest(&["floor"], way(self.place, v3(0.0, 0.0, 1.0)), self.most)
    }

    /// How far one thing falls onto another one when it has gone `at` mm farther along the way
    fn fall(upper: &[Bar], lower: &[Bar], at: f64) -> f64 {
        let pairs = upper.iter().flat_map(|a| lower.iter().map(move |b| (a, b)));
        pairs
            .filter(|(a, b)| {
                a.low.x + at < b.high.x
                    && b.low.x < a.high.x + at
                    && a.low.y < b.high.y
                    && b.low.y < a.high.y
                    && a.low.z >= b.high.z
            })
            .fold(f64::INFINITY, |least, (a, b)| least.min(a.low.z - b.high.z))
    }

    /// How deep all parts are on each stretch of the way, on which nothing changes
    fn levels(&self) -> Vec<Level> {
        let mut ends = vec![0.0, self.long];
        for a in self.loose.iter().flatten() {
            for b in &self.floor {
                ends.extend([b.low.x - a.high.x, b.high.x - a.low.x]);
            }
        }
        ends.retain(|&e| (0.0..=self.long).contains(&e));
        ends.sort_by(f64::total_cmp);
        let level = |&[from, to]: &[f64; 2]| {
            let middle = (from + to) / 2.0;
            let mut sinks: Vec<f64> = self
                .loose
                .iter()
                .map(|p| Self::fall(p, &self.floor, middle))
                .collect();
            for _ in 0..sinks.len() {
                for i in 0..sinks.len() {
                    for j in 0..sinks.len() {
                        if i != j {
                            let onto = Self::fall(&self.loose[i], &self.loose[j], 0.0);
                            sinks[i] = sinks[i].min(sinks[j] + onto);
                        }
                    }
                }
            }
            Level {
                length: to - from,
                sinks,
            }
        };
        ends.array_windows::<2>().map(level).collect()
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let levels = self.levels();
        // the least and the most that a part is deep, on stretches longer than some length
        let range = |i: usize, length: f64| {
            let long = levels.iter().filter(|l| l.length > length);
            long.fold([f64::INFINITY, 0.0], |[low, high], l| {
                [f64::min(low, l.sinks[i]), f64::max(high, l.sinks[i])]
            })
        };
        let count = self.loose.len();
        let falls = |length: f64| (0..count).any(|i| range(i, length)[1] == f64::INFINITY);
        let rests = match self.run() {
            Ok(rests) => rests,
            Err(MotionError::Falls { name, .. }) => {
                v.check(falls(0.0), || format!("{name} falls, and has a floor"));
                return v;
            }
            Err(e @ (MotionError::Unproven { .. } | MotionError::CloseClimb { .. })) => {
                v.refused = Some(e.to_string());
                return v;
            }
            Err(e) => {
                v.faults.push(e.to_string());
                return v;
            }
        };
        let is_proven = rests.iter().all(|r| r.climbs <= self.most);
        v.check(!is_proven || !falls(SHORT), || {
            format!("a part falls through the floor, and {rests:?} was said")
        });
        for r in &rests {
            let i: usize = r.name.parse().expect("parts are numbered");
            let [low, high] = range(i, SHORT);
            let [lowest, deepest] = range(i, 0.0);
            let climbs = high - low;
            v.check(!is_proven || climbs <= self.most + 1e-6, || {
                format!(
                    "{i} climbs by {climbs}, {} may be, and {r:?} was said",
                    self.most
                )
            });
            v.check(r.climbs <= deepest - lowest + 1e-6, || {
                format!("{i} climbs by {} and not by {}", r.climbs, deepest - lowest)
            });
            v.check(
                r.sinks <= deepest + 1e-6 && r.sinks >= lowest - 1e-6,
                || format!("{i} sinks by {} and not by {lowest} to {deepest}", r.sinks),
            );
        }
        v
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.run() {
            Ok(rests) => {
                let numbers = rests.iter().flat_map(|r| [r.sinks, r.climbs, r.value]);
                format!("rests {}", hash_of(numbers))
            }
            Err(MotionError::Unproven { value, .. } | MotionError::CloseClimb { value, .. }) => {
                format!("unproven {}", hash_of([value]))
            }
            Err(e) => format!("refused {e}"),
        }
    }
}
