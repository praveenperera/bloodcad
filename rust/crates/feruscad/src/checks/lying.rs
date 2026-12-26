//! The checks of one part the way it prints

use feruscad_kernel::{
    AirStart, ClosedSurface, Growth, Limit, OverhangAngle, OverhangHold, OverhangPlace,
    SMALL_OVERHANG, Solid,
};
use feruscad_units::Area;

use super::file::Filed;
use super::{Outcome, TOUCH, count, inside, inside_lying, mm, overhang_angle, root};
use crate::part::{PartOptions, Supports};
use crate::printer::Printer;
use crate::report::{Answer, Basis, Limits, Subject};
use crate::text::{brief, place_text, plain, point_text, settled};

/// More places than this are only counted
const STARTS_SHOWN: usize = 8;

/// A lattice can have thousands of hollows, and the largest ones tell enough
const HOLLOWS_SHOWN: usize = 8;

/// A place below this area is a leftover of rounding, unless there are no others, in mm²
const SPECK_OF_OVERHANG: f64 = 0.01;

fn mm2(area: f64) -> feruscad_units::Quantity {
    Area::mm2(area).into()
}

impl Filed<'_> {
    pub(super) fn check_lying(
        &self,
        printer: &Printer,
        answers: &mut Vec<Answer>,
    ) -> Result<(), Limit> {
        let all = self.lying.closed_surfaces();
        let (hollows, bodies): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| s.volume < 0.0);
        answers.push(self.check_bodies(&bodies)?);
        answers.push(self.check_hollows(hollows));
        answers.push(self.check_contact());
        answers.extend(self.check_standing(printer));
        self.check_overhang(printer, answers);
        answers.push(self.check_mid_air(printer));
        Ok(())
    }

    fn answer(&self, outcome: Outcome, basis: Basis, subject: Subject, text: String) -> Answer {
        outcome.answer(basis, subject, &[&self.piece.name], text)
    }

    fn check_bodies(&self, bodies: &[ClosedSurface]) -> Result<Answer, Limit> {
        let wanted = self.piece.options.pieces;
        let smallest =
            bodies[1..].iter().fold(
                bodies[0],
                |least, b| {
                    if b.volume < least.volume { *b } else { least }
                },
            );
        // a mesh of its own cannot have pieces so close, but the bodies of a part are in files of
        // their own
        let close = if bodies.len() > 1 && self.piece.bodies.len() > 1 {
            almost_joined(&self.lying)?
        } else {
            0
        };
        let closing = if close > 0 {
            format!(". Gaps under {} mm close in a file", plain(TOUCH))
        } else {
            String::new()
        };
        let found = if bodies.len() == wanted {
            bodies.len() - close
        } else {
            bodies.len()
        };
        let outcome = if found == wanted {
            Outcome::Passed
        } else {
            Outcome::Failed
        };
        let text = format!(
            "separate bodies, which come apart. Let solids overlap a little before a union to join them. The smallest body lies {}{closing}",
            inside_lying(smallest.bounds)
        );
        Ok(Answer {
            measured: Some(count(found)),
            limits: Some(Limits::Between(count(wanted), count(wanted))),
            place: Some(smallest.bounds.center().into()),
            ..self.answer(outcome, Basis::Exhaustive, Subject::Bodies, text)
        })
    }

    fn check_hollows(&self, mut hollows: Vec<ClosedSurface>) -> Answer {
        // the volume of a hollow is below zero, so this puts the largest one first
        hollows.sort_by(|a, b| a.volume.total_cmp(&b.volume));
        let outcome = if hollows.is_empty() {
            Outcome::Passed
        } else {
            Outcome::Warned
        };
        let shown = hollows.iter().take(HOLLOWS_SHOWN);
        let shown = shown.map(|h| {
            let size = plain(settled(-h.volume));
            format!("{size} mm3 {}", inside(h.bounds))
        });
        let mut text = String::from("sealed, so nobody sees them and no support can leave");
        if !hollows.is_empty() {
            text += ". They have ";
            text += &shown.collect::<Vec<_>>().join("; ");
            if hollows.len() > HOLLOWS_SHOWN {
                text += &format!("; and {} smaller ones", hollows.len() - HOLLOWS_SHOWN);
            }
            text += ", with the part turned the way it prints";
        }
        Answer {
            measured: Some(count(hollows.len())),
            limits: Some(Limits::AtMost(count(0))),
            place: hollows.first().map(|h| h.bounds.center().into()),
            ..self.answer(outcome, Basis::Exhaustive, Subject::Hollows, text)
        }
    }

    fn check_contact(&self) -> Answer {
        let least = self.piece.options.least_contact;
        // rounded as people see it, so that noise far below a printer cannot turn a value at its
        // limit into a fault
        let contact = settled(self.lying.bed_contact());
        let lies = contact >= least.in_mm2();
        let (outcome, help) = if lies {
            (Outcome::Passed, "")
        } else {
            (
                Outcome::Failed,
                ". For a round part that has to lie on its side, one that has to stand on an edge, or one on `supports`, a `least_contact` of 0 accepts it, and a `brim` helps it to hold",
            )
        };
        let text = format!("lies on the bed. `print` turns a part onto a flat side{help}");
        Answer {
            measured: Some(mm2(contact)),
            limits: Some(Limits::AtLeast(least.into())),
            ..self.answer(outcome, Basis::Exhaustive, Subject::Contact, text)
        }
    }

    fn check_overhang(&self, printer: &Printer, answers: &mut Vec<Answer>) {
        let options = &self.piece.options;
        // the solid as it was made, since rounded points could tilt a face over the limit
        let whole = self.piece.without_step();
        let angle = overhang_angle(printer);
        let layer = Some(printer.thin_layer());
        let hanging = settled(whole.overhang(angle));
        // a limit from the design counts all of it
        let is_limited = options.most_overhang.is_some()
            || options.most_reach.is_some()
            || options.supports == Some(Supports::Everywhere);
        let needs_help = if is_limited || hanging <= SMALL_OVERHANG {
            Vec::new()
        } else {
            whole.overhang_in_need(angle, layer, printer.longest_bridge())
        };
        let need = needs_help.iter().fold(0.0, |sum, o| sum + o.area);
        let is_small = need <= SMALL_OVERHANG;
        let places = if is_limited || is_small {
            overhangs(whole, angle)
        } else {
            needs_help
                .into_iter()
                .filter(|o| o.area >= SPECK_OF_OVERHANG)
                .collect()
        };
        let shown = match &places[..] {
            [] => String::new(),
            [only] => format!(" Those faces lie {}", inside_lying(only.bounds)),
            [largest, ..] => format!(
                " Those faces are in {} places. The largest has {} mm2 and lies {}",
                places.len(),
                plain(settled(largest.area)),
                inside_lying(largest.bounds)
            ),
        };
        let prints_alone = !is_limited && hanging > SMALL_OVERHANG && is_small;
        let Allowance { most, asks } = self.allowance(prints_alone, need, printer);
        let is_fine = most.is_none_or(|limit| hanging <= limit);
        let hold = if options.most_reach.is_some() || !is_fine {
            whole.overhang_reach(angle, layer)
        } else {
            None
        };
        let outcome = match (is_fine, options.most_overhang) {
            (true, _) => Outcome::Passed,
            (false, Some(_)) => Outcome::Failed,
            (false, None) => Outcome::Warned,
        };
        let held = match hold {
            Some(hold) if options.most_reach.is_none() => format!(".{}", told_hold(hold)),
            _ => String::new(),
        };
        let degrees = plain(settled(angle.degrees()));
        let text = format!("faces down within {degrees} degrees of level{asks}.{shown}{held}");
        let basis = if !is_limited
            && (hanging > SMALL_OVERHANG || options.supports == Some(Supports::FromBed))
        {
            Basis::Sampled
        } else {
            Basis::Exhaustive
        };
        answers.push(Answer {
            measured: Some(mm2(hanging)),
            limits: most.map(|m| Limits::AtMost(mm2(m))),
            place: places.first().map(|p| p.bounds.center().into()),
            ..self.answer(outcome, basis, Subject::Overhang, text)
        });
        if let Some(limit) = options.most_reach {
            answers.push(self.check_reach(hold, limit.in_mm()));
        }
    }

    /// How much may hang over, and what the part asks for to hold it
    fn allowance(&self, prints_alone: bool, need: f64, printer: &Printer) -> Allowance {
        let PartOptions {
            most_overhang,
            most_reach,
            supports,
            ..
        } = self.piece.options;
        let free = |asks: &str| Allowance {
            most: None,
            asks: asks.into(),
        };
        if let Some(limit) = most_overhang {
            return Allowance {
                most: Some(limit.in_mm2()),
                asks: String::new(),
            };
        }
        if most_reach.is_some() || supports == Some(Supports::Everywhere) {
            return free("");
        }
        if prints_alone {
            return free(
                ", and all of it prints without supports, as short ledges, short bridges and small round holes do",
            );
        }
        let asks = match supports {
            Some(Supports::FromBed) => {
                // supports from the bed end where the part itself is in the way
                let missed = settled(
                    self.piece
                        .without_step()
                        .overhang_above_itself(overhang_angle(printer)),
                );
                if missed <= SMALL_OVERHANG {
                    return free("");
                }
                format!(
                    ", and gets supports from the bed only, which cannot stand below {} mm2 with the part under them. `supports` everywhere lets them stand on the part",
                    brief(missed)
                )
            }
            Some(Supports::Everywhere | Supports::Off) | None => format!(
                ", and {} mm2 of it may need supports. `print` turns the part another way up, and `supports` turns them on in the 3MF file",
                brief(settled(need))
            ),
        };
        Allowance {
            most: Some(SMALL_OVERHANG),
            asks,
        }
    }

    fn check_reach(&self, hold: Option<OverhangHold>, limit: f64) -> Answer {
        let (far, place) = match hold {
            Some(OverhangHold::Reaches { far, at }) => (Some(settled(far)), Some(at)),
            Some(OverhangHold::Loose { at }) => (None, Some(at)),
            None => (Some(0.0), None),
        };
        let outcome = if far.is_some_and(|far| far <= limit) {
            Outcome::Passed
        } else {
            Outcome::Failed
        };
        let held = hold.map_or(String::new(), |hold| {
            format!(
                "{}, with the part turned the way it prints",
                told_hold(hold)
            )
        });
        let text = format!(
            "from the walls that carry an overhang to its farthest place, seen from above. A bridge counts half its length.{held}"
        );
        let basis = if hold.is_some() {
            Basis::Sampled
        } else {
            Basis::Exhaustive
        };
        Answer {
            measured: far.map(mm),
            limits: Some(Limits::AtMost(mm(limit))),
            place: place.map(Into::into),
            ..self.answer(outcome, basis, Subject::Reach, text)
        }
    }

    fn check_mid_air(&self, printer: &Printer) -> Answer {
        let options = &self.piece.options;
        let mut starts = self
            .piece
            .without_step()
            .air_starts(overhang_angle(printer), printer.thin_layer());
        // the others count as an overhang already
        starts.retain(AirStart::is_steep);
        let allowed = options.most_mid_air.unwrap_or(0);
        let outcome = if starts.len() <= allowed {
            Outcome::Passed
        } else if options.most_mid_air.is_some() {
            Outcome::Failed
        } else {
            Outcome::Warned
        };
        let help = match options.supports {
            Some(Supports::Everywhere | Supports::FromBed) => {
                "The supports that the part asks for may leave them out, so look below them in the preview of the slicer, and paint a support where one is missing"
            }
            Some(Supports::Off) | None => {
                "They need supports or a bridge, and a slicer may not say so"
            }
        };
        let text = format!(
            "start in the air between sides too steep to count as an overhang. {help}{}",
            listed_starts(&starts)
        );
        Answer {
            measured: Some(count(starts.len())),
            limits: Some(Limits::AtMost(count(allowed))),
            place: starts.first().map(|a| a.bounds.center().into()),
            ..self.answer(outcome, Basis::Sampled, Subject::MidAir, text)
        }
    }
}

/// How much area may hang over in mm², if there is a limit, and what the part asks for to hold it
struct Allowance {
    most: Option<f64>,
    asks: String,
}

/// Says how the overhang that is worst off is held
fn told_hold(hold: OverhangHold) -> String {
    match hold {
        OverhangHold::Reaches { far, at } => format!(
            " The farthest place is {} mm from the walls that carry it, at {}",
            brief(far),
            point_text(at)
        ),
        OverhangHold::Loose { at } => format!(
            " Nothing carries the one at {}, which starts in the air",
            point_text(at)
        ),
    }
}

fn listed_starts(starts: &[AirStart]) -> String {
    if starts.is_empty() {
        return String::new();
    }
    let told = |a: &AirStart| {
        let what = if a.length < 0.05 {
            "a point".into()
        } else if a.area > 0.0 {
            format!("a flat spot {} mm long", brief(a.length))
        } else {
            format!("an edge of {} mm", brief(a.length))
        };
        let held = match a.growth {
            Growth::Free => "",
            Growth::FromPart => ", held at an end",
        };
        let (at, gap) = (place_text(a.bounds.center()), brief(a.gap));
        format!("{what} at {at} with {gap} mm of air below{held}")
    };
    let shown: Vec<String> = starts.iter().take(STARTS_SHOWN).map(told).collect();
    let more = if starts.len() > STARTS_SHOWN {
        format!("; and {} shorter ones", starts.len() - STARTS_SHOWN)
    } else {
        String::new()
    };
    let shown = shown.join("; ");
    format!(": {shown}{more}, with the part turned the way it prints")
}

/// The places where faces hang that `Solid::overhang` counts, the largest first
fn overhangs(s: &Solid, angle: OverhangAngle) -> Vec<OverhangPlace> {
    let all = s.overhang_places(angle);
    let clear: Vec<_> = all
        .iter()
        .filter(|o| o.area >= SPECK_OF_OVERHANG)
        .copied()
        .collect();
    if clear.is_empty() { all } else { clear }
}

/// How many separate bodies lie so close to others that a file, or a slicer, closes the gap between
/// them
fn almost_joined(s: &Solid) -> Result<usize, Limit> {
    let bodies = s.bodies()?;
    let boxes: Vec<_> = bodies.iter().map(Solid::bounds).collect();
    let mut parent: Vec<usize> = (0..bodies.len()).collect();
    let mut joined = 0;
    for i in 0..bodies.len() {
        for j in 0..i {
            // the box around both is no larger than they are when they lie beside each other
            // without a gap
            let both = boxes[i].join(boxes[j]).size();
            let sizes = boxes[i].size() + boxes[j].size();
            if both.x > sizes.x + TOUCH
                || both.y > sizes.y + TOUCH
                || both.z > sizes.z + TOUCH
                || root(&mut parent, i) == root(&mut parent, j)
                || bodies[i].closest_points(&bodies[j])?.distance >= TOUCH
            {
                continue;
            }
            let (a, b) = (root(&mut parent, i), root(&mut parent, j));
            parent[a] = b;
            joined += 1;
        }
    }
    Ok(joined)
}
