//! Parts that are off by the play of a bearing, the room in a bore or a load, and the gap that is left

use feruscad::{
    Angle, Assembly, Axis, BearingPlay, Fault, FaultCode, Length, LoadDisplacement, Part,
    PlayEnvelope, PlaySource, Point3, Requirement, ShaftClearance,
};

use super::Describe;
use super::assemblies::{Member, MemberPair};
use crate::asks::{About, Sort};
use crate::host::{List, Registry};

impl Describe for PlaySource {
    fn describe(&self) -> String {
        format!("PlaySource({self})")
    }
}

impl Describe for PlayEnvelope {
    fn describe(&self) -> String {
        format!("PlayEnvelope({self})")
    }
}

/// The pairs that may touch, by the names of their parts
fn names(pairs: &Option<List<MemberPair>>) -> Vec<[&str; 2]> {
    let pairs = pairs.iter().flat_map(|pairs| &pairs.0);
    pairs.map(MemberPair::names).collect()
}

/// A load with what it turns. The axis and at least one limit of the turn go together
fn with_turn(
    load: LoadDisplacement,
    around: Option<Axis>,
    least: Option<Angle>,
    most: Option<Angle>,
) -> feruscad::Result<PlaySource> {
    let none = Angle::degrees(0.0);
    match (around, least, most) {
        (None, None, None) => Ok(load.into()),
        (Some(axis), Some(_), _) | (Some(axis), _, Some(_)) => load
            .with_turn(axis, least.unwrap_or(none), most.unwrap_or(none))
            .map(Into::into),
        _ => Err(Fault::new(
            FaultCode::BadOptions,
            "load displacement, turn",
            "a turn needs both an axis and how far it goes",
        )
        .hint("give `around` with `turn_most`, `turn_least` or both")),
    }
}

pub(super) fn register(all: &mut Registry) {
    sources(all);
    all.function(
        "play_of",
        "where parts can be that hold together and are off by these sources, all at once. The order of the sources goes from the part to the ground. A part belongs to one of these only",
        ["parts", "sources"],
        |parts: List<Member>, sources: List<PlaySource>| {
            let names: Vec<String> = parts.0.iter().map(|own| own.name().to_owned()).collect();
            PlayEnvelope::new(names, sources.0)
        },
    );
    all.function(
        "check_play_clearance",
        "refuses parts that may come closer to each other than `least` where their play lets them go. It passes only what is proven for all places, and says how the parts are off where they clash. The pairs in `touching` are only compared as modeled. `keeps_clear_with_play` asks it of a design",
        ["assembly", "!least", "!play", "touching"],
        |assembly: Assembly,
         least: Length,
         play: List<PlayEnvelope>,
         touching: Option<List<MemberPair>>| {
            let found = assembly.check_clearance_with_play(least, &names(&touching), &play.0);
            found.map(|_| ())
        },
    );
    all.function(
        "keeps_clear_with_play",
        "the parts keep `least` from each other wherever their play lets them go. It holds only if that is proven for all places, and fails with how the parts are off where they do not. What a press fit joins belongs into one `play_of`",
        ["parts", "!least", "!play", "touching"],
        |parts: List<Part>,
         least: Length,
         play: List<PlayEnvelope>,
         touching: Option<List<MemberPair>>| {
            let parts: Vec<&Part> = parts.0.iter().collect();
            Requirement::clearance_with_play(&parts, least, &names(&touching), &play.0)
                .map(|own| About::of_all(own, Sort::PlayClearance, &parts))
        },
    );
}

fn sources(all: &mut Registry) {
    all.function(
        "bearing_play",
        "the play of a bearing: the part shifts by up to `radial` from the center to every side of the axis and by up to `axial` along it, either way, and leans by up to `tilt` around the point that the axis goes through",
        ["axis", "!radial", "!axial", "tilt"],
        |axis: Axis, radial: Length, axial: Option<Length>, tilt: Option<Angle>| {
            BearingPlay::new(axis, radial)?
                .with_axial(axial.unwrap_or(Length::ZERO))?
                .with_tilt(tilt.unwrap_or(Angle::degrees(0.0)))
                .map(PlaySource::from)
        },
    );
    all.function(
        "shaft_clearance",
        "the room of a shaft in its bore. `gap` is that on each side of a shaft in the middle, half of the difference of the diameters. The `length` of the bore tells how far the shaft leans in it, or `tilt` says so. The axis goes through the middle of the bore",
        ["axis", "!gap", "!length", "tilt"],
        |axis: Axis, gap: Length, length: Option<Length>, tilt: Option<Angle>| {
            let shaft = ShaftClearance::radial_gap(axis, gap)?;
            let shaft = match (length, tilt) {
                (None, None) => shaft,
                (Some(length), None) => shaft.over(length)?,
                (None, Some(tilt)) => shaft.with_tilt(tilt)?,
                (Some(_), Some(_)) => {
                    let reason = "both the length of the bore and a tilt say how far the shaft leans";
                    return Err(Fault::new(FaultCode::BadOptions, "shaft clearance", reason)
                        .hint("leave one of them out"));
                }
            };
            Ok(PlaySource::from(shaft))
        },
    );
    all.function(
        "load_displacement",
        "a load that shifts a part from where it is modeled up to all of `shift`. It can turn it `around` an axis too, from `turn_least` at 0 degrees or below to `turn_most` at 0 degrees or above",
        ["shift", "!around", "!turn_least", "!turn_most"],
        |shift: Point3, around: Option<Axis>, least: Option<Angle>, most: Option<Angle>| {
            with_turn(LoadDisplacement::toward(shift)?, around, least, most)
        },
    );
    all.function(
        "load_displacement_between",
        "the same as `load_displacement` with a range of its own along x, y and z. Without the load the part is where it is modeled, so 0 mm lies in each of them",
        ["!least", "!most", "!around", "!turn_least", "!turn_most"],
        |low: Point3,
         high: Point3,
         around: Option<Axis>,
         least: Option<Angle>,
         most: Option<Angle>| {
            with_turn(LoadDisplacement::between(low, high)?, around, least, most)
        },
    );
}
