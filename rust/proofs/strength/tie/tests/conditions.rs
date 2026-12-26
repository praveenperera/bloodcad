//! What may carry an answer may also count against it, for each kind of condition of a test
//!
//! Beside a result that carries the answer under a condition which is harsher than what the part gets, a
//! worse one from the same condition has to lower the limit or leave none

use feruscad_strength::{
    Known, Lasts, LineWay, Lines, Measurement, Outcome, Property, Pulled, Reading, Service,
    Specimen, Temperature, Treated, Values, Water,
};
use feruscad_strength_ties::{average, black, endured, hours, measured, room};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Harsher {
    Warm,
    Damp,
    Hollow,
    /// The lines ran straight across the pull
    Square,
}

const ALL: [Harsher; 4] = [
    Harsher::Warm,
    Harsher::Damp,
    Harsher::Hollow,
    Harsher::Square,
];

impl Harsher {
    fn pulled(self) -> Pulled {
        match self {
            Self::Square => Pulled::InLayers(Known::Is(LineWay::Square)),
            _ => Pulled::AcrossLayers,
        }
    }

    fn puts_on(self, mut m: Measurement) -> Measurement {
        match self {
            Self::Warm => m.temperature = Known::Is(Temperature::celsius(60.0).unwrap()),
            Self::Damp => m.water = Known::Is(Water::Damp),
            Self::Hollow => {
                let Known::Is(Specimen::Printed(settings)) = &mut m.specimen else {
                    unreachable!("bars of the ties are printed")
                };
                settings.filled_percent = Known::Is(50);
            }
            Self::Square => {
                if let Property::Endured(pulled, _) = &mut m.property {
                    *pulled = self.pulled();
                }
            }
        }
        m
    }

    fn service(self, lasts: Lasts) -> Service {
        let mut service = room(lasts);
        if self == Self::Damp {
            service.water = Known::Is(Water::Dry);
        }
        service
    }

    fn careful(self, measurements: Vec<Measurement>, lasts: Lasts) -> Option<f64> {
        let (profile, service) = (black(measurements), self.service(lasts));
        let limit = match self {
            Self::Square => profile.strength_in_layers(Lines::Crossed, &service),
            _ => profile.strength_across_layers(&service),
        };
        limit
            .ok()
            .filter(|limit| limit.carries())
            .map(|limit| limit.range().careful())
    }

    fn bars(self, stress: f64) -> Measurement {
        self.puts_on(measured(Property::Strength(self.pulled(), average(stress))))
    }
}

/// What keeps the worse result from carrying anything itself
#[derive(Clone, Copy, Debug)]
enum Doubt {
    None,
    NoSpread,
    Treated,
    NotFound,
}

impl Doubt {
    const ALL: [Self; 4] = [Self::None, Self::NoSpread, Self::Treated, Self::NotFound];

    fn puts_on(self, mut m: Measurement) -> Measurement {
        match self {
            Self::None => {}
            Self::NoSpread => {
                if let Property::Strength(_, values) = &mut m.property {
                    let Values::Average { of, .. } = values else {
                        unreachable!("only averages are added")
                    };
                    *values = Values::Average {
                        of: *of,
                        spread: Known::NotSaid,
                        weakest: Known::NotSaid,
                    };
                }
            }
            Self::Treated => m.treated = Known::Is(Treated::Was("annealed".into())),
            Self::NotFound => m.source.read = Reading::NotCompared,
        }
        m
    }
}

/// Every condition and doubt for which bars at 3 MPa leave more than two thirds of that, for a load of a
/// moment or for one that stays
fn overlooked(lasts: Lasts) -> Vec<(Harsher, Doubt, f64)> {
    let mut all = Vec::new();
    for harsher in ALL {
        let mut known = vec![harsher.bars(45.0)];
        let worse = match lasts {
            Lasts::Moment => harsher.bars(3.0),
            Lasts::For(_) => {
                known.push(harsher.puts_on(endured(9.0, 200.0, Outcome::Held)));
                harsher.puts_on(endured(3.0, 50.0, Outcome::Broke))
            }
        };
        let before = harsher.careful(known.clone(), lasts);
        // otherwise nothing carries under this condition, and the test would say nothing
        assert!(before.is_some_and(|b| b > 5.9), "{harsher:?}: {before:?}");
        for doubt in Doubt::ALL {
            let mut more = known.clone();
            more.push(doubt.puts_on(worse.clone()));
            if let Some(after) = harsher.careful(more, lasts).filter(|&a| a > 2.0) {
                all.push((harsher, doubt, after));
            }
        }
    }
    all
}

#[test]
fn what_carries_for_a_moment_counts_against() {
    let all = overlooked(Lasts::Moment);
    assert!(all.is_empty(), "{all:?}");
}

#[test]
fn what_carries_a_load_that_stays_counts_against() {
    let all = overlooked(Lasts::For(hours(100.0)));
    assert!(all.is_empty(), "{all:?}");
}
