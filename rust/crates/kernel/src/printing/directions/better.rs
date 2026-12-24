//! A short way to a clearly better direction, for checks that look at every part

use super::choice::{CLEAR_SAVING, CLEAR_SHARE, SUPPORT_SLACK, good_contact};
use super::{
    DirectionGain, DirectionRules, Laid, Laying, PrintDirection, PrintDirections, PrintGoal,
};
use crate::inspect_error::InspectError;
use crate::plane::Direction;
use crate::printing::grid::FEWER_CELLS;
use crate::solid::Solid;
use crate::threads::map_all;

/// A direction in which a part prints clearly better than it lies now
#[derive(Clone, Debug, PartialEq)]
pub struct BetterDirection {
    /// The first reason to turn the part
    pub gain: DirectionGain,
    /// How it lies now
    pub present: PrintDirection,
    /// How it should lie. It can be the present direction, when the part only fits the bed after a
    /// turn around the vertical axis
    pub best: PrintDirection,
}

impl Solid {
    /// What [`PrintDirections::clear_gain`] and [`PrintDirections::clearly_better`] say, in a small
    /// part of the time
    ///
    /// Most parts lie well enough, which the present direction alone tells, and directions that
    /// cannot win are not measured. The support is an estimate from longer pieces than that of
    /// [`support_volume`](Self::support_volume), about 40 along the part, so close cases can come
    /// out the other way
    ///
    /// `contact` gets the contact of a direction in mm², and whether it is the present one, and
    /// gives the one to compare by, as in [`PrintDirections::with_contact`]. Fails like
    /// [`print_directions`](Self::print_directions), and with `BadNumber` for a contact below zero
    /// or out of reach
    pub fn better_print_direction(
        &self,
        rules: &DirectionRules,
        contact: impl Fn(f64, bool) -> f64 + Sync,
    ) -> Result<Option<BetterDirection>, InspectError> {
        let parts = Laying::new(self, rules)?;
        let laid = |up: Direction, is_present: bool| {
            let (mut way, there) = parts.laid(up)?;
            way.contact = good_contact(contact(way.contact, is_present))?;
            Ok::<_, InspectError>((way, there))
        };
        let measured =
            |way: &Laid, there: &Solid, most: f64| parts.measured(way, there, FEWER_CELLS, most);
        let volume = parts.near.volume();
        let (present, lying) = laid(Direction::Z, true)?;
        let is_good = present.passes(rules);
        // with a good present direction, its numbers say what the others have to reach
        let judged = if is_good && !present.is_turned() {
            let now = measured(&present, &lying, f64::INFINITY)?;
            let most = now
                .as_ref()
                .and_then(|now| worth_a_turn(now, rules, volume));
            if most.is_none() {
                return Ok(None);
            }
            now.zip(most)
        } else {
            None
        };
        let most = judged.as_ref().map_or(f64::INFINITY, |(_, most)| *most);
        let ways = map_all(&parts.near.upward_choices()?[1..], |&up| {
            let (way, there) = laid(up, false)?;
            // what does not pass the first steps cannot win, and the best one has to pass them
            if way.passes(rules) {
                measured(&way, &there, most)
            } else {
                Ok(None)
            }
        })?;
        let others: Vec<Option<PrintDirection>> = ways.into_iter().collect::<Result<_, _>>()?;
        let others: Vec<PrintDirection> = others.into_iter().flatten().collect();
        let now = match judged {
            Some((now, _)) => Some(now),
            None if others.is_empty() && !is_good => None,
            None => measured(&present, &lying, f64::INFINITY)?,
        };
        let Some(mut now) = now else {
            return Ok(None);
        };
        now.is_present = true;
        let found = [vec![now], others].concat();
        let ranked = PrintDirections::ranked(found, rules.clone(), volume);
        Ok(ranked.clear_gain().map(|gain| BetterDirection {
            gain,
            present: ranked.present().clone(),
            best: ranked.best().clone(),
        }))
    }
}

/// The most support in mm³ of a direction that can win over one that fits, stands and holds on to
/// the bed. `None` when that one is good enough whatever the others need
fn worth_a_turn(now: &PrintDirection, rules: &DirectionRules, volume: f64) -> Option<f64> {
    let slack = SUPPORT_SLACK * volume;
    let less = (CLEAR_SHARE * now.support).min(now.support - CLEAR_SAVING * volume);
    let most = if now.steep_starts() > 0 {
        now.support + slack
    } else if less >= 0.0 {
        less
    } else {
        return None;
    };
    // those about as good as the least one still compete for the next goal, so they have to stay.
    // When another goal comes first, the support of a direction says nothing about its chances
    let is_first = rules.all_goals().first() == Some(&PrintGoal::LeastSupport);
    Some(if is_first {
        most + slack
    } else {
        f64::INFINITY
    })
}
