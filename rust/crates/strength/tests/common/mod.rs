//! Parts, filaments and questions that several tests share
#![allow(dead_code, reason = "each test program uses some of it")]

use std::sync::Arc;

use bloodcad_kernel::{Affine, BoxPosition, Direction, Solid, V3, block, v3};
use bloodcad_strength::{
    Answer, Ask, Date, Known, Lasts, LineWay, Lines, Load, Meaning, Measurement, Place, Print,
    PrintSettings, Product, Profile, ProfileKind, Property, Pulled, Question, Reading, Safety,
    Service, Source, Specimen, Spread, Stacked, Supports, Temperature, Treated, Values, WhoseData,
};
use bloodcad_units::{Force, Length, Positive, Pressure};

pub const CROSSED: Pulled = Pulled::InLayers(Known::Is(LineWay::Crossed));

/// How stiff the plastic of these tests is, in MPa
pub const STIFF: f64 = 2000.0;

pub fn measured(property: Property) -> Measurement {
    let settings = PrintSettings {
        filled_percent: Known::Is(100),
        ..PrintSettings::NOT_SAID
    };
    Measurement {
        property,
        source: Source {
            document: "bars of the test".into(),
            place: "this file".into(),
            revision: Known::NotSaid,
            read: Reading::On(Date::new(2026, 12, 24).unwrap()),
        },
        of: WhoseData::ThisLine {
            variant: Known::Is("black".into()),
            grade: Known::NotSaid,
            revision: Known::NotSaid,
        },
        specimen: Known::Is(Specimen::Printed(settings)),
        method: Known::NotSaid,
        conditioning: Known::NotSaid,
        treated: Known::Is(Treated::No),
        water: Known::NotSaid,
        temperature: Known::Is(Temperature::ROOM),
        bars: Known::Is(5),
    }
}

pub fn each(mpa: f64) -> Values<Pressure> {
    // a bar at 1.5 times the least one makes the least one the careful end
    let bar = |x: f64| Positive::new(Pressure::mpa(x)).unwrap();
    Values::Each(vec![bar(mpa), bar(1.5 * mpa), bar(2.0 * mpa)])
}

/// A plastic of which the weakest bars took `lines` in and `layers` across their layers, in MPa,
/// and others up to twice that. The average is 1.5 times the weakest one
pub fn plastic(lines: f64, layers: f64) -> Arc<Profile> {
    stiff_plastic(lines, layers, STIFF)
}

/// The same with another stiffness
pub fn stiff_plastic(lines: f64, layers: f64, stiff: f64) -> Arc<Profile> {
    let kind = ProfileKind::Users(Product {
        maker: "Somebody".into(),
        line: "PLA Test".into(),
        variant: Known::Is("black".into()),
        grade: Known::NotSaid,
        sku: Known::NotSaid,
        revision: Known::NotSaid,
    });
    let stiff = Values::Average {
        of: Positive::new(Pressure::mpa(stiff)).unwrap(),
        spread: Known::Is(Spread {
            by: Pressure::mpa(0.0),
            means: Known::Is(Meaning::StandardDeviation),
        }),
        weakest: Known::NotSaid,
    };
    let all = vec![
        measured(Property::Strength(CROSSED, each(lines))),
        measured(Property::Strength(Pulled::AcrossLayers, each(layers))),
        measured(Property::Stiffness(CROSSED, stiff)),
    ];
    Arc::new(Profile::new("test", kind, all).unwrap())
}

pub fn boxed(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Center((low + high) * 0.5)).unwrap()
}

pub fn face(x: f64, y: f64, z: f64) -> Place {
    Place::Face { at: v3(x, y, z) }
}

pub fn around(x: f64, y: f64, z: f64, wide: f64) -> Place {
    Place::Around {
        at: v3(x, y, z),
        wide: Positive::new(Length::mm(wide)).unwrap(),
    }
}

/// Full plastic, stacked up along z
pub fn full() -> Print {
    Print {
        stacked: Stacked::Along(Direction::Z),
        lines: Lines::Crossed,
        walls: 3,
        line_width: Positive::new(Length::mm(0.4)).unwrap(),
        lids: Positive::new(Length::mm(0.8)).unwrap(),
        filled: 1.0,
    }
}

/// A part with one load, for a moment, with a safety of 1
pub fn loaded(
    part: Solid,
    held: Vec<Place>,
    on: Place,
    toward: Direction,
    newtons: f64,
    profile: &Arc<Profile>,
) -> Question {
    let load = Load {
        force: Positive::new(Force::newtons(newtons)).unwrap(),
        toward,
        on: vec![on],
    };
    let supports = Supports {
        held,
        against: Vec::new(),
    };
    let service = Service::new(Lasts::Moment, Temperature::ROOM);
    Question::new(
        &Arc::new(part),
        Ask::Carries(vec![load]),
        supports,
        service,
        full(),
        profile,
    )
    .unwrap()
    .with_safety(Safety::new(1.0).unwrap())
}

/// One line about an answer
pub fn told(a: &Answer) -> String {
    let weakest = a.weakest().map(|w| {
        format!(
            "{} at {:.1} {:.1} {:.1}, {:.2} to {:.2} MPa, uses {:.0} to {:.0}%",
            w.what,
            w.at.x,
            w.at.y,
            w.at.z,
            w.stress.low(),
            w.stress.high(),
            100.0 * w.uses.low(),
            100.0 * w.uses.high()
        )
    });
    let gaps: Vec<String> = a.gaps().iter().map(|g| g.to_string()).collect();
    format!(
        "{}: {}, moves {:?}, takes {:?}, gaps {gaps:?}",
        a.verdict(),
        weakest.unwrap_or_default(),
        a.moves()
            .map(|m| m.map(|x| (x.in_mm() * 1000.0).round() / 1000.0)),
        a.takes().map(|f| f.in_newtons().round())
    )
}

/// A part turned around x, y and z by these angles, and the way in which its points went
pub fn turned(part: &Solid, degrees: [f64; 3]) -> (Solid, impl Fn(V3) -> V3 + Copy + use<>) {
    let [x, y, z] = degrees;
    let m = Affine::turn_x(x)
        .then(Affine::turn_y(y))
        .then(Affine::turn_z(z));
    (part.moved(m).unwrap(), move |p| m.point(p))
}
