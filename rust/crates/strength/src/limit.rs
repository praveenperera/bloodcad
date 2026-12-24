//! What a filament is known to take, for one question
//!
//! A [`Limit`] has no other maker than the functions here, and they take only measurements that fit
//! the question in every respect. Everything else ends in a [`Gap`] that says why

use bloodcad_units::{Pressure, Time, Typed};

use crate::decide::LimitRange;
use crate::evidence::{
    Known, LineWay, Measurement, Outcome, Property, Pulled, Specimen, Temperature, Values,
    WhoseData,
};
use crate::gap::{Gap, Need, Unfit, UnfitData};
use crate::profile::{Profile, ProfileKind};
use crate::question::{Lasts, Lines, Service};

/// How much weaker than the average the weakest bar may be, where only averages are published
const SCATTER: f64 = 1.5;

/// The stress that a filament is known to take, in MPa, with the measurements that say so
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    range: LimitRange,
    evidence: Vec<Measurement>,
}

impl Limit {
    /// The careful end is the lower one of the weakest bar and the average divided by 1.5. For a
    /// load that stays, it is also no higher than what bars carried for that long, divided by 1.5
    pub fn range(&self) -> LimitRange {
        self.range
    }

    /// The measurements that it rests on. Never empty
    pub fn evidence(&self) -> &[Measurement] {
        &self.evidence
    }
}

/// How stiff a printed filament is known to be, in MPa, with the measurements that say so
#[derive(Clone, Debug, PartialEq)]
pub struct Stiffness {
    range: LimitRange,
    evidence: Vec<Measurement>,
}

impl Stiffness {
    /// The least that counts, which is the average divided by 1.5 or the softest bar
    pub fn least(&self) -> f64 {
        self.range.careful()
    }

    /// The most that counts, which is 1.5 times the average
    pub fn most(&self) -> f64 {
        (self.range.average() * SCATTER).min(f64::MAX)
    }

    /// The measurements that it rests on. Never empty
    pub fn evidence(&self) -> &[Measurement] {
        &self.evidence
    }
}

/// The careful end and the average of some bars, in the stored unit. Nothing for a number of which
/// nobody says what it is
fn ends<Q: Typed>(values: &Values<Q>) -> Option<LimitRange> {
    let (average, weakest) = match values {
        Values::Average { of, weakest, .. } => {
            (of.get().stored(), weakest.said().map(|w| w.get().stored()))
        }
        Values::Each(all) => {
            let all = all.iter().map(|one| one.get().stored());
            let count = all.len() as f64;
            let weakest = all.clone().reduce(f64::min)?;
            (all.sum::<f64>() / count, Some(weakest))
        }
        Values::Unnamed(_) => return None,
    };
    // rounded down, as a third of all quotients would be rounded up otherwise
    let careful = (average / SCATTER)
        .next_down()
        .min(weakest.unwrap_or(f64::INFINITY));
    LimitRange::new(careful, average)
}

/// Both ranges together: the lower careful end, and the higher average
fn widest(a: LimitRange, b: LimitRange) -> Option<LimitRange> {
    LimitRange::new(a.careful().min(b.careful()), a.average().max(b.average()))
}

/// Which bars a limit may rest on
#[derive(Clone, Copy)]
enum Wanted {
    InLayers(LineWay),
    AcrossLayers,
}

impl Wanted {
    /// Nothing for bars that were pulled the other way, and otherwise what is wrong with them
    fn unfit(self, pulled: &Pulled) -> Option<Vec<Unfit>> {
        match (self, pulled) {
            (Self::AcrossLayers, Pulled::AcrossLayers) => Some(Vec::new()),
            (Self::InLayers(wanted), Pulled::InLayers(lines)) => {
                let is_right = matches!(lines, Known::Is(found) if *found == wanted);
                let wrong = (!is_right).then(|| Unfit::OtherLines(lines.clone()));
                Some(wrong.into_iter().collect())
            }
            _ => None,
        }
    }
}

/// Measurements that fit, and those of the same kind that do not
struct Sorted<T> {
    fit: Vec<(T, Measurement)>,
    unfit: Vec<UnfitData>,
}

impl<T> Sorted<T> {
    fn new() -> Self {
        Self {
            fit: Vec::new(),
            unfit: Vec::new(),
        }
    }

    fn add(&mut self, m: &Measurement, reasons: Vec<Unfit>, value: Option<T>) {
        match value {
            Some(value) if reasons.is_empty() => self.fit.push((value, m.clone())),
            _ => self.unfit.push(UnfitData {
                source: m.source.clone(),
                reasons,
            }),
        }
    }

    fn gap(self, need: Need) -> Gap {
        Gap::Evidence {
            need,
            unfit: self.unfit,
        }
    }
}

impl Profile {
    /// What the plastic takes in the plane of the layers, for lines that run this way in the part
    ///
    /// Lines that all run one way hold together sideways no better than layers do, so the limit of
    /// layers counts for them
    pub fn strength_in_layers(&self, lines: Lines, service: Service) -> Result<Limit, Gap> {
        match lines {
            Lines::Crossed => self.strength(Wanted::InLayers(LineWay::Crossed), service),
            Lines::OneWay => self.strength_across_layers(service),
        }
    }

    /// How much pull layers take from each other
    pub fn strength_across_layers(&self, service: Service) -> Result<Limit, Gap> {
        self.strength(Wanted::AcrossLayers, service)
    }

    fn strength(&self, wanted: Wanted, service: Service) -> Result<Limit, Gap> {
        let mut once = Sorted::new();
        for m in self.measurements() {
            let Property::Strength(pulled, values) = &m.property else {
                continue;
            };
            let Some(mut reasons) = wanted.unfit(pulled) else {
                continue;
            };
            reasons.extend(self.unfit(m, service.warmest));
            let ends = ends(values);
            if ends.is_none() {
                reasons.push(Unfit::NoStatistic);
            }
            once.add(m, reasons, ends);
        }
        let need = match wanted {
            Wanted::InLayers(lines) => Need::InLayers(lines),
            Wanted::AcrossLayers => Need::AcrossLayers,
        };
        let range = once
            .fit
            .iter()
            .map(|&(range, _)| Some(range))
            .reduce(|a, b| widest(a?, b?))
            .flatten();
        let Some(range) = range else {
            return Err(once.gap(need));
        };
        let mut evidence: Vec<Measurement> = once.fit.into_iter().map(|(_, m)| m).collect();
        let Lasts::For(time) = service.lasts else {
            return Ok(Limit { range, evidence });
        };
        let (carried, tests) = self.carried(wanted, time.get(), service)?;
        let careful = range
            .careful()
            .min((carried.in_mpa() / SCATTER).next_down());
        evidence.extend(tests);
        LimitRange::new(careful, range.average())
            .map(|range| Limit { range, evidence })
            .ok_or(Gap::Evidence {
                need,
                unfit: Vec::new(),
            })
    }

    /// The most that bars carried for at least so long, if no bars broke under less
    fn carried(
        &self,
        wanted: Wanted,
        time: Time,
        service: Service,
    ) -> Result<(Pressure, Vec<Measurement>), Gap> {
        let mut tests = Sorted::new();
        for m in self.measurements() {
            let Property::Endured(pulled, test) = &m.property else {
                continue;
            };
            let Some(mut reasons) = wanted.unfit(pulled) else {
                continue;
            };
            reasons.extend(self.unfit(m, service.warmest));
            let is_long_enough = test.time.get() >= time;
            // bars that broke later than that tell nothing about this time. Those that broke just
            // then did not carry it that long
            match test.outcome {
                Outcome::Held if !is_long_enough => reasons.push(Unfit::TooShort),
                Outcome::Broke if test.time.get() > time => continue,
                _ => {}
            }
            tests.add(m, reasons, Some(*test));
        }
        let of = |outcome: Outcome| {
            let tests = tests.fit.iter().filter(move |(t, _)| t.outcome == outcome);
            tests.map(|(t, _)| t.stress.get())
        };
        let Some(held) = of(Outcome::Held).reduce(Pressure::max) else {
            for (_, m) in std::mem::take(&mut tests.fit) {
                let reasons = vec![Unfit::Broke];
                tests.add(&m, reasons, None);
            }
            return Err(tests.gap(match wanted {
                Wanted::InLayers(lines) => Need::InLayersFor(lines, service.lasts),
                Wanted::AcrossLayers => Need::AcrossLayersFor(service.lasts),
            }));
        };
        let most = of(Outcome::Broke).fold(held, Pressure::min);
        Ok((most, tests.fit.into_iter().map(|(_, m)| m).collect()))
    }

    /// How stiff bars are in the plane of their layers when the load comes
    pub fn stiffness(&self, service: Service) -> Result<Stiffness, Gap> {
        let mut found = Sorted::new();
        for m in self.measurements() {
            let Property::Stiffness(Pulled::InLayers(_), values) = &m.property else {
                continue;
            };
            let mut reasons = self.unfit(m, service.warmest);
            let ends = ends(values);
            if ends.is_none() {
                reasons.push(Unfit::NoStatistic);
            }
            found.add(m, reasons, ends);
        }
        let range = found
            .fit
            .iter()
            .map(|&(range, _)| Some(range))
            .reduce(|a, b| widest(a?, b?))
            .flatten();
        match range {
            Some(range) => Ok(Stiffness {
                range,
                evidence: found.fit.into_iter().map(|(_, m)| m).collect(),
            }),
            None => Err(found.gap(Need::Stiffness)),
        }
    }

    /// What keeps any measurement from standing for this filament in a part that gets this warm
    fn unfit(&self, m: &Measurement, warmest: Temperature) -> Vec<Unfit> {
        let mut reasons = Vec::new();
        match (&m.of, self.kind()) {
            (WhoseData::Another(name), _) => reasons.push(Unfit::OtherProduct(name.clone())),
            // a mixture has no variants, and says that it is one in every answer
            (WhoseData::ThisLine { .. }, ProfileKind::Generic(_)) => {}
            (
                WhoseData::ThisLine { variant, grade },
                ProfileKind::Published(product) | ProfileKind::Users(product),
            ) => {
                let plain = |name: &String| name.trim().to_lowercase();
                // a line without grades has none to compare
                let wanted = product.grade.said().map(plain);
                if wanted.is_some() && wanted != grade.said().map(plain) {
                    reasons.push(Unfit::OtherGrade {
                        asked: product.grade.clone(),
                        tested: grade.clone(),
                    });
                }
                let asked = product.variant.said().map(plain);
                if asked.is_none() || asked != variant.said().map(plain) {
                    reasons.push(Unfit::OtherVariant {
                        asked: product.variant.clone(),
                        tested: variant.clone(),
                    });
                }
            }
        }
        match &m.specimen {
            Known::Is(Specimen::Printed(settings)) => {
                if settings.filled_percent != Known::Is(100) {
                    reasons.push(Unfit::NotSolid(settings.filled_percent.clone()));
                }
            }
            Known::Is(Specimen::Molded | Specimen::Bulk) | Known::NotSaid => {
                reasons.push(Unfit::NotPrinted);
            }
        }
        if !m.temperature.said().is_some_and(|&t| t >= warmest) {
            reasons.push(Unfit::TooCold {
                asked: warmest,
                tested: m.temperature.clone(),
            });
        }
        reasons
    }
}
