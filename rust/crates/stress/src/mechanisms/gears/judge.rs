//! What must hold for a gear and for a pair, without the logic of the kernel

use std::f64::consts::TAU;

use bloodcad_kernel::trig::{atan2, cos, tan};
use bloodcad_kernel::{
    ExternalGearOptions, Gear, GearError, GearGeometry, GearKind, GearSpec, InternalGearOptions,
    Solid, Teeth, external_gear, internal_gear, mesh_gears, v2,
};

use super::cut::Cut;
use super::truth::{Truth, inv};
use super::{GearCase, Pair, facets_for};
use crate::judge::{Filed, in_file};
use crate::mechanisms::MechanismVerdict;

/// Rounding of the kernel, in mm
const EXACT: f64 = 1e-8;

/// How many places of a pair are looked at while it turns by one tooth
const PLACES: usize = 48;

fn refused(e: &GearError) -> MechanismVerdict {
    MechanismVerdict {
        refused: Some(format!("{e:?}")),
        ..MechanismVerdict::default()
    }
}

impl MechanismVerdict {
    /// What a file makes of a part
    pub(super) fn file(&mut self, name: &str, s: &bloodcad_kernel::Solid) {
        let wrong = match in_file(s) {
            Filed::Sound => None,
            Filed::TouchesItself => Some("touches itself".into()),
            Filed::TooThin => Some("is too thin for a file".into()),
            Filed::Wrong(faults) => Some(format!("{faults:?}")),
        };
        self.check(wrong.is_none(), || {
            format!("{name}: {}", wrong.unwrap_or_default())
        });
    }
}

pub(in super::super) fn judge_gear(seed: u64) -> MechanismVerdict {
    let case = GearCase::new(seed);
    let gear = match case.make() {
        Ok(gear) => gear,
        Err(e) => return refused(&e),
    };
    let mut v = MechanismVerdict::default();
    v.file("gear", &gear.solid);
    v.check(gear.geometry.spec() == case.spec, || "another size".into());
    let wall = case.wall.map(|w| {
        if case.is_ring {
            gear.geometry.pitch_radius() + w
        } else {
            w
        }
    });
    judge_flanks(
        &mut v,
        &Flanks {
            solid: &gear.solid,
            geometry: &gear.geometry,
            thickness: case.thickness,
            wall,
            chord: case.chord(),
        },
    );
    v
}

/// A gear or a ring with what is known about it
pub(super) struct Flanks<'a> {
    pub(super) solid: &'a Solid,
    pub(super) geometry: &'a GearGeometry,
    pub(super) thickness: f64,
    /// The radius of the side without teeth
    pub(super) wall: Option<f64>,
    pub(super) chord: f64,
}

/// Compares every corner and every facet of the flanks with the involute
pub(super) fn judge_flanks(v: &mut MechanismVerdict, gear: &Flanks) {
    let (g, chord, spec) = (gear.geometry, gear.chord, gear.geometry.spec());
    let is_ring = g.kind() == GearKind::Internal;
    let truth = Truth::of(&spec, is_ring);
    let same = |a: f64, b: f64| (a - b).abs() < EXACT;
    v.check(
        same(g.tip_radius(), truth.tip)
            && same(g.root_radius(), truth.root)
            && same(g.base_radius(), truth.base)
            && same(g.pitch_radius(), truth.pitch),
        || "a circle has another size".into(),
    );
    let (inner, outer) = (truth.tip.min(truth.root), truth.tip.max(truth.root));
    let end = g.flank_radius();
    let is_flank = |r: f64| {
        // what lies on the root circle belongs to no flank, even if the involute runs down to it
        r > truth.base + EXACT
            && (r - truth.root).abs() > chord + EXACT
            && if is_ring {
                r < end - EXACT && r > inner + EXACT
            } else {
                r > end - EXACT && r < outer - chord - EXACT
            }
    };
    let (mut most, mut least, mut count) = (0.0_f64, 0.0_f64, 0);
    for &p in gear.solid.points() {
        let r = (p.x * p.x + p.y * p.y).sqrt();
        if gear.wall.is_some_and(|w| same(r, w)) {
            continue;
        }
        v.check(
            r > inner - chord - EXACT && r < outer + chord + EXACT,
            || format!("a corner is {r} mm from the axis"),
        );
        if is_flank(r) {
            let depth = truth.depth(p, gear.thickness);
            (most, least, count) = (most.max(depth), least.min(depth), count + 1);
        }
    }
    // corners of a gear lie on the involute. Those of a ring lie outside of the space between its
    // teeth, where two tangents meet. The long facets of winding teeth have corners between their
    // ends, which are off by the chord on either side
    let wound = if spec.lean == Teeth::Straight {
        EXACT
    } else {
        chord + EXACT
    };
    let allowed = if is_ring {
        (-chord - wound, wound)
    } else {
        (-wound, wound)
    };
    v.check(count > 0 && least >= allowed.0 && most <= allowed.1, || {
        format!("{count} corners of flanks from {least} to {most} mm inside the involute")
    });
    // the middle of a facet is where it is farthest from the curve
    let (mut most, mut least) = (0.0_f64, 0.0_f64);
    for [a, b] in Cut::of(gear.solid, 0.0).edges {
        if is_flank(a.len()) && is_flank(b.len()) {
            let middle = (a + b) * 0.5;
            let depth = truth.depth(bloodcad_kernel::v3(middle.x, middle.y, 0.0), gear.thickness);
            (most, least) = (most.max(depth), least.min(depth));
        }
    }
    let allowed = if is_ring {
        (-chord - EXACT, EXACT)
    } else {
        (-EXACT, chord + EXACT)
    };
    v.check(least >= allowed.0 && most <= allowed.1, || {
        format!("facets of flanks from {least} to {most} mm inside the involute")
    });
    // a foot that gives way on purpose costs a little of the flank
    if !is_ring && g.undercut() == 0.0 && spec.foot_relief == 0.0 {
        let needed = truth.needed_start(&spec).max(truth.root);
        v.check(end <= needed + 1e-6, || {
            format!("the flank starts at {end} mm and is needed from {needed} mm")
        });
    }
}

/// The gears of a pair with a level cut of each
fn cut_of(spec: GearSpec, is_ring: bool) -> Result<(Gear, Cut), GearError> {
    let tolerance = facets_for(spec.module);
    let thickness = 0.4 * spec.module;
    let gear = if is_ring {
        internal_gear(
            spec,
            thickness,
            InternalGearOptions {
                wall: Some(6.0 * spec.module),
                tolerance,
            },
        )
    } else {
        external_gear(
            spec,
            thickness,
            ExternalGearOptions {
                bore: None,
                tolerance,
            },
        )
    }?;
    let cut = Cut::of(&gear.solid, 0.0);
    Ok((gear, cut))
}

/// Turns a pair by one tooth, and compares its gap with the play that both sizes ask for
///
/// Every level cut of leaning teeth looks the same but for a turn that both gears share, so one cut
/// tells about all of the thickness
pub(in super::super) fn judge_mesh(seed: u64) -> MechanismVerdict {
    let pair = Pair::new(seed);
    match run_pair(&pair) {
        Ok(v) => v,
        Err(e) => refused(&e),
    }
}

/// What gears without play lose in modules, on each flank, before they have to run clear
const TOUCH: f64 = 1e-3;

fn run_pair(pair: &Pair) -> Result<MechanismVerdict, GearError> {
    let mut v = MechanismVerdict::default();
    let kind = if pair.is_ring {
        GearKind::Internal
    } else {
        GearKind::External
    };
    let (first, first_cut) = cut_of(pair.first, false)?;
    let mut second = pair.second;
    let plain = GearGeometry::new(second, kind)?;
    let before = mesh_gears(&first.geometry, &plain, pair.thickness)?;
    second.tip_cut += before.tip_cut;
    let (second, second_cut) = cut_of(second, pair.is_ring)?;
    let mesh = mesh_gears(&first.geometry, &second.geometry, pair.thickness)?;
    let (a, b) = (
        Truth::of(&pair.first, false),
        Truth::of(&pair.second, pair.is_ring),
    );
    let sign = if pair.is_ring { -1.0 } else { 1.0 };
    let (z1, z2) = (pair.first.teeth as f64, pair.second.teeth as f64);
    // the pressure angle at which both gears have room for each other on their rolling circles
    let shifts = pair.second.shift + sign * pair.first.shift;
    let wanted = inv(a.angle)
        + 2.0 * shifts * tan(pair.first.pressure_angle.to_radians()) / (z2 + sign * z1);
    v.check((inv(mesh.working_angle) - wanted).abs() < 1e-9, || {
        "the pressure angle is another".into()
    });
    let distance = (b.base + sign * a.base) / cos(mesh.working_angle);
    v.check((distance - mesh.center_distance).abs() < EXACT, || {
        "the axes have another distance".into()
    });

    // both flanks of a tooth keep half of what is taken off, square to them
    let play = (pair.first.flank_thinning + pair.second.flank_thinning) * cos(a.angle);
    let chord = pair.chord();
    let place = mesh.place.map();
    let phase = atan2(place.x.y, place.x.x);
    let at = v2(place.origin.x, place.origin.y);
    let ratio = if pair.is_ring { z1 / z2 } else { -z1 / z2 };
    let tip = if pair.is_ring { b.root } else { b.tip };
    let margin = 2.0 * pair.first.module;
    let flanks = [
        first_cut.flanks_of(&first.geometry, false),
        second_cut.flanks_of(&second.geometry, pair.is_ring),
    ];
    let (mut least, mut nearest) = (f64::INFINITY, Some(f64::INFINITY));
    for k in 0..PLACES {
        let turn = TAU / z1 * k as f64 / PLACES as f64;
        let one = |cut: &Cut| {
            cut.moved(turn, v2(0.0, 0.0)).near(|p| {
                let r = (p - at).len();
                if pair.is_ring {
                    r > second.geometry.tip_radius() - margin
                } else {
                    r < tip + margin
                }
            })
        };
        let other = |cut: &Cut| {
            cut.moved(phase + ratio * turn, at)
                .near(|p| p.len() < a.tip + margin)
        };
        let whole = one(&first_cut).gap_to(&other(&second_cut));
        nearest = nearest.zip(whole).map(|(a, b)| a.min(b));
        let gap = one(&flanks[0]).gap_to(&other(&flanks[1]));
        least = least.min(gap.unwrap_or(0.0));
    }
    let deep = chord / pair.first.module;
    let is_shallow = pair.is_ring && pair.first.clearance < deep;
    if nearest.is_none() && (play == 0.0 || is_shallow) {
        // teeth without play touch, and facets may then reach into each other by a rounding. The
        // facets of the root of a ring stand in by up to a chord too. The same gears with a speck
        // of play and roots that are so much deeper have to run
        let speck = TOUCH * pair.first.module;
        let thinner = |g: GearSpec| GearSpec {
            flank_thinning: g.flank_thinning + speck,
            clearance: g.clearance.max(deep),
            ..g
        };
        return run_pair(&Pair {
            first: thinner(pair.first),
            second: thinner(pair.second),
            ..*pair
        });
    }
    v.check(nearest.is_some(), || "the teeth overlap".into());
    // the gap that was told is that of the smooth teeth, and holds for the facets up to a chord
    let slack = 0.01 * pair.first.module;
    v.check(nearest.is_none_or(|n| n > mesh.gap - slack), || {
        format!("{nearest:?} mm apart instead of {} mm", mesh.gap)
    });
    let is_straight = pair.first.lean == Teeth::Straight;
    v.check(
        !is_straight || nearest.is_none_or(|n| n < mesh.gap + slack),
        || format!("{nearest:?} mm apart, more than the {} mm told", mesh.gap),
    );
    // the ends of the flanks of a ring with a few more teeth may pass each other closer than that,
    // which the pair has to tell
    let kept = (play - 1e-6).min(mesh.gap - slack);
    v.check(least > kept, || {
        format!("flanks {least} mm apart instead of {play} mm")
    });
    if mesh.contact >= 1.0 {
        v.check(least < play + 2.0 * chord + 1e-6, || {
            format!("the teeth do not come closer than {least} mm, and should to {play} mm")
        });
    }
    Ok(v)
}
