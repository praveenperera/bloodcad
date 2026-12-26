//! What a narrow place is part of

use feruscad_kernel::{Probe, V3, trig, v3};

use super::profile::RIB;
use super::{ASIDE, Stroke};
use crate::text::brief;

/// Up to this far from a narrow place, in mm, the wider part that it belongs to is worth a word
const WIDER_WITHIN: f64 = 3.0;

/// The steps on the way there, in mm
const WIDER_STEP: f64 = 0.02;

/// How many of them
const WIDER_STEPS: usize = (WIDER_WITHIN / WIDER_STEP) as usize;

/// Ways around a narrow place, over half a turn
const WAYS_AROUND: usize = 36;

/// What comes next on the way from a narrow place, and how far it is
#[derive(Clone, Copy)]
enum Beside {
    Wide(f64),
    Air(f64),
    Nothing,
}

/// Says what a narrow place is part of when that is wider, so that nobody takes a groove for a wall
/// of the whole part. Empty for others
pub(super) fn beside_text(solid: &Probe, found: Stroke, least: f64) -> String {
    // the middle of a stroke can lie on the border to what is behind it, where nothing tells the
    // two apart
    let ways = [(0.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)];
    let near = ways.into_iter().find_map(|(x, y)| {
        let stroke = Stroke {
            at: found.at + v3(x, y, 0.0) * (WIDER_STEP / 2.0),
            ..found
        };
        Some((stroke, across_level(solid, stroke)?))
    });
    near.map_or(String::new(), |(stroke, across)| {
        beside_words(solid, stroke, across, least)
    })
}

fn beside_words(solid: &Probe, stroke: Stroke, across: V3, least: f64) -> String {
    let along = v3(-across.y, across.x, 0.0);
    let up = v3(0.0, 0.0, 1.0);
    let both = |way: V3| [way, -way].map(|way| beside(solid, stroke.at, way, across, least));
    match both(along) {
        [Beside::Wide(near), Beside::Wide(far)] => {
            return format!(
                ". A hole or a mark comes close to another side there, and {} mm beside it the wall is wide enough",
                brief(near.max(far))
            );
        }
        [Beside::Wide(near), Beside::Air(far)] | [Beside::Air(far), Beside::Wide(near)] => {
            return out_of_text(near + far);
        }
        _ => {}
    }
    match both(up) {
        [Beside::Wide(near), Beside::Air(far)] | [Beside::Air(far), Beside::Wide(near)] => {
            out_of_text(near + far)
        }
        _ => String::new(),
    }
}

/// Says how long a rib is whose thin end would be no fault if it were shorter
pub(super) fn rib_text(reach: f64) -> String {
    format!(
        ". It is the thin end of a rib that reaches {} mm out of a wall, such as what is left between two marks. Up to {} mm of that is no fault, so marks that are less deep help, or a wider gap between them",
        brief(reach),
        brief(RIB)
    )
}

fn out_of_text(far: f64) -> String {
    format!(
        ". It reaches only {} mm out of a wider place, as a raised stroke does, or what is left between two marks",
        brief(far)
    )
}

/// The level way across a stroke. A cut that leans may show one that no level way crosses at its
/// width
fn across_level(solid: &Probe, stroke: Stroke) -> Option<V3> {
    let slack = ASIDE.min(0.2 * stroke.size);
    let has = |d: V3| solid.contains(stroke.at + d);
    // several ways next to each other fit, and the true one is in their middle. Twice the angle, as
    // a way and its opposite are one
    let (mut x, mut y) = (0.0_f64, 0.0_f64);
    for i in 0..WAYS_AROUND {
        let degrees = 180.0 * i as f64 / WAYS_AROUND as f64;
        let (sin, cos) = trig::sin_cos_degrees(degrees);
        let way = v3(cos, sin, 0.0);
        let inner = way * (stroke.size / 2.0 - slack);
        let outer = way * (stroke.size / 2.0 + slack);
        if !(has(inner) && has(-inner)) || has(outer) || has(-outer) {
            continue;
        }
        let (twice_sin, twice_cos) = trig::sin_cos_degrees(2.0 * degrees);
        x += twice_cos;
        y += twice_sin;
    }
    if x.abs() + y.abs() < 1e-6 {
        return None;
    }
    let middle = trig::atan2(y, x) / 2.0;
    Some(v3(trig::cos(middle), trig::sin(middle), 0.0))
}

fn beside(solid: &Probe, from: V3, way: V3, across: V3, least: f64) -> Beside {
    // where the material starts to be as long across as it has to be wide
    let mut start: Option<f64> = None;
    for i in 1..=WIDER_STEPS {
        let far = WIDER_STEP * i as f64;
        let at = from + way * far;
        if !solid.contains(at) {
            // a stroke that bends or leans goes on beside its middle
            let goes_on = (1..=i).any(|k| {
                let aside = across * (WIDER_STEP * k as f64);
                solid.contains(at + aside) || solid.contains(at - aside)
            });
            return if goes_on {
                Beside::Nothing
            } else {
                Beside::Air(far - WIDER_STEP / 2.0)
            };
        }
        let left = material_along(solid, at, -across, least);
        let right = material_along(solid, at, across, least);
        if left + right < least {
            start = None;
            continue;
        }
        let start = *start.get_or_insert(far - WIDER_STEP / 2.0);
        // another thin stroke that crosses this one is long too
        let middle = at + across * ((right - left) / 2.0);
        if has_room(solid, middle, 0.95 * least) {
            return Beside::Wide(start);
        }
    }
    Beside::Nothing
}

/// How far the material goes from a place, up to `most`
fn material_along(solid: &Probe, at: V3, way: V3, most: f64) -> f64 {
    let mut far = 0.0;
    while far < most && solid.contains(at + way * (far + WIDER_STEP)) {
        far += WIDER_STEP;
    }
    far
}

/// Whether a level circle of this width around a place is all material
fn has_room(solid: &Probe, at: V3, wide: f64) -> bool {
    (0..8).all(|i| {
        let (sin, cos) = trig::sin_cos_degrees(45.0 * f64::from(i));
        solid.contains(at + v3(cos, sin, 0.0) * (wide / 2.0))
    })
}
