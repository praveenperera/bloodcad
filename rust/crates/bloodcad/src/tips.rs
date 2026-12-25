//! Tips about parts that print better another way up

use bloodcad_kernel::{
    Affine, BedFit, BetterDirection, DirectionGain, DirectionRules, InspectError, ORIGIN,
    PrintRoom, Solid, check_budget, in_parallel, trig::atan2, v2, v3,
};

use crate::checks::overhang_angle;
use crate::design::Design;
use crate::part::Berth;
use crate::piece::{Piece, PieceSet, undone};
use crate::printer::Printer;
use crate::relief::Step;
use crate::report::{Answer, Note, Subject, Verdict};
use crate::text::{brief, plain, settled, tidy};

/// A part with more triangles than this gets no search, which would take longer than some tenths of
/// a second. A limit in seconds would make the report of a design depend on the machine
const MOST_TRIANGLES: usize = 100_000;

/// Another way to print a part that is clearly better than the one that the design asks for
#[derive(Debug, PartialEq)]
struct BetterPrint {
    /// The turns from the model to the bed, as `print` takes them. Empty without any
    turns: Vec<Turn>,
    /// What is better about it, for a person to read
    gain: String,
}

/// A turn around an axis of the model
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    around: Around,
    degrees: f64,
}

/// An axis of the model
#[derive(Clone, Copy, Debug, PartialEq)]
enum Around {
    X,
    Y,
    Z,
}

impl Turn {
    /// A turn around one axis, or none where it moves nothing
    fn new(around: Around, degrees: f64) -> Option<Self> {
        (degrees != 0.0).then_some(Self { around, degrees })
    }

    fn map(self) -> Affine {
        match self.around {
            Around::X => Affine::turn_x(self.degrees),
            Around::Y => Affine::turn_y(self.degrees),
            Around::Z => Affine::turn_z(self.degrees),
        }
    }
}

/// The angle of a point as seen from the origin, in degrees. Rounded to what moves no part off its
/// bed
fn degrees_of(y: f64, x: f64) -> f64 {
    let degrees = tidy(atan2(y, x).to_degrees());
    if degrees == -180.0 { 180.0 } else { degrees }
}

/// The turns that bring the same side of the model up as a map does
///
/// One turn brings the direction that has to point up over the x axis, and another one upright
fn turns_upright(to_bed: Affine) -> Vec<Turn> {
    let up = v3(to_bed.x.z, to_bed.y.z, to_bed.z.z);
    let mut about_x = degrees_of(up.y, up.z);
    let mut about_y = degrees_of(-up.x, v2(up.y, up.z).len());
    let is_over_x = (about_x.abs() == 180.0 && about_y != 0.0) || about_y.abs() == 90.0;
    if is_over_x {
        about_x = 0.0;
        about_y = degrees_of(-up.x, up.z);
    }
    let turns = [Turn::new(Around::X, about_x), Turn::new(Around::Y, about_y)];
    turns.into_iter().flatten().collect()
}

/// What is better, and the price of it when that is more support
fn praise(better: &BetterDirection) -> String {
    let BetterDirection {
        gain,
        present: now,
        best,
    } = better;
    let (needs, needed) = (brief(best.support), brief(now.support));
    let support = format!("support for {needs} mm3, instead of {needed}");
    let mut better = match gain {
        DirectionGain::Fits => "fits the bed".to_string(),
        DirectionGain::Stands => format!(
            "stands until it leans by {} degrees, instead of {}",
            brief(best.lean),
            brief(now.lean.max(0.0))
        ),
        DirectionGain::Holds => format!(
            "has {} mm2 on the bed, instead of {}",
            brief(best.contact),
            brief(now.contact)
        ),
        DirectionGain::LessSupport if needs == "0" => {
            format!("needs no support, instead of support for {needed} mm3")
        }
        DirectionGain::LessSupport => format!("needs {support}"),
        DirectionGain::NoStarts => format!(
            "starts nothing in the air, instead of at {}",
            spots(now.steep_starts())
        ),
    };
    // no number that reads the same as before
    if best.support > now.support && needs != needed {
        better += &format!(". It then needs {support}");
    }
    let (starts, started) = (best.steep_starts(), now.steep_starts());
    if starts > started {
        let starts = spots(starts);
        better += &format!(". It then starts in the air at {starts}, instead of {started}");
    }
    better
}

fn spots(count: usize) -> String {
    if count == 1 {
        "1 place".into()
    } else {
        format!("{count} places")
    }
}

impl BetterPrint {
    fn told(&self) -> String {
        let mut turns = self.turns.iter().map(|turn| {
            let Turn { around, degrees } = turn;
            format!("turn({}deg, around: {around:?})", plain(*degrees))
        });
        let Some(first) = turns.next() else {
            return format!("without `print` it {}", self.gain);
        };
        let all = turns.fold(first, |all, next| format!("{all}.then({next})"));
        format!("with `print: {all}` it {}", self.gain)
    }
}

/// Whether an answer finds fault with how its part lies on the bed
fn is_about_the_way_up(a: &Answer) -> bool {
    let is_open = a.verdict != Verdict::Holds || a.is_warning;
    is_open
        && matches!(
            a.subject,
            Subject::Bed
                | Subject::Contact
                | Subject::Foot
                | Subject::Overhang
                | Subject::Reach
                | Subject::MidAir
        )
}

impl Design {
    /// Tells how to print each part better that the checks found fault with on the bed. No answer
    /// depends on it
    ///
    /// The pieces of a split part have no `print` of their own, so there is nothing to tell
    pub(crate) fn tips(&self, set: &PieceSet, answers: &[Answer]) -> Vec<Note> {
        let is_asked = |piece: &&Piece| {
            let mut whole = self.parts.iter().filter(|part| part.cut().is_none());
            whole.any(|part| *part.name() == piece.name)
                && answers
                    .iter()
                    .any(|a| is_about_the_way_up(a) && a.parts.contains(&piece.name))
        };
        let asked: Vec<&Piece> = set.pieces.iter().filter(is_asked).collect();
        let found = in_parallel(&asked, |piece| piece.tip(&self.printer));
        found.into_iter().flatten().collect()
    }
}

impl Piece {
    fn tip(&self, printer: &Printer) -> Option<Note> {
        let count = self.lying.triangle_count();
        let text = if count > MOST_TRIANGLES {
            format!(
                "nobody looked for a better way up, as that takes long for its {count} triangles. `print_directions` compares them"
            )
        } else {
            match self.better_print(printer) {
                Ok(better) => better?.told(),
                Err(e) => format!("nobody knows whether another way up is better: {}", e.kind),
            }
        };
        Some(Note {
            part: Some(self.name.clone()),
            text,
        })
    }

    /// Looks for a clearly better way up. Fails when a step on the way does, as for a part of a
    /// kilometer, which cannot be turned at all
    fn better_print(
        &self,
        printer: &Printer,
    ) -> std::result::Result<Option<BetterPrint>, InspectError> {
        let bed = printer.bed();
        let [width, depth, height] = [bed.width, bed.depth, bed.height].map(|x| x.in_mm());
        let room = PrintRoom::new(width, depth, height)?;
        // the plates turn a part by a quarter by themselves, unless the design gives its spot
        let turns_by_itself = !matches!(self.options.berth, Berth::At { .. });
        let is_quarter =
            |fit: BedFit| turns_by_itself && fit == BedFit::FitsTurned { degrees: 90.0 };
        // a relief narrows another layer once the part lies another way
        let whole = self.without_step();
        // the part lies as the plates have it
        let (lying, on_plate) = if is_quarter(whole.bed_fit(room, 0.0)?) {
            let quarter = Affine::turn_z(90.0);
            (&whole.moved(quarter)?, quarter)
        } else {
            (whole, Affine::IDENTITY)
        };
        let rules = DirectionRules {
            room,
            margin: 0.0,
            overhang: overhang_angle(),
            layer: printer.thin_layer(),
            least_contact: self.options.least_contact.in_mm2(),
            ..DirectionRules::default()
        };
        let step = self.options.relief.and_then(|relief| relief.step(printer));
        let contact = |there: &Solid, area: f64, is_present: bool| {
            let left = match step {
                _ if is_present => Some(self.lying.bed_contact()),
                Some(step) => contact_left(step, there, area)?,
                None => Some(area),
            };
            // rounded as the check of the contact does it, so that both agree at the limit
            Ok(left.map(settled))
        };
        let better = lying.better_print_direction(&rules, contact)?;
        let Some(better) = better else {
            return Ok(None);
        };
        let best = &better.best;
        // only its turn matters, as the lowest point goes to the bed anyway
        let from_model = Affine {
            origin: ORIGIN,
            ..self.options.print.0
        };
        let to_bed = from_model.then(on_plate).then(best.lay);
        let mut turns = turns_upright(to_bed);
        let turn = turns
            .iter()
            .fold(Affine::IDENTITY, |all, turn| all.then(turn.map()));
        let there = whole.moved(undone(from_model).then(turn))?;
        match there.bed_fit(room, 0.0)? {
            fit @ BedFit::FitsTurned { degrees } => {
                if !is_quarter(fit) {
                    turns.extend(Turn::new(Around::Z, degrees));
                }
            }
            BedFit::TooWide => {
                // it fits only just, so it needs the very turn on the bed that the search found
                let rest = undone(turn).then(to_bed);
                turns.extend(Turn::new(Around::Z, degrees_of(rest.x.y, rest.x.x)));
            }
            BedFit::Fits | BedFit::TooTall { .. } => {}
        }
        Ok(Some(BetterPrint {
            turns,
            gain: praise(&better),
        }))
    }
}

/// The contact in mm² that a relief leaves of a part that lies on the bed. `None` where a part would
/// be refused that way, as it has no room for the relief
fn contact_left(
    step: Step,
    lying: &Solid,
    contact: f64,
) -> std::result::Result<Option<f64>, InspectError> {
    let left = step.contact_left(lying, contact).ok();
    // a step that ended early says nothing about the part
    check_budget()?;
    Ok(left)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bloodcad_kernel::{
        BoxPosition, Budget as KernelBudget, Loop, Profile, RingOptions, Tolerance,
        block as kernel_block, extrude, sphere,
    };
    use bloodcad_units::Length;

    use super::*;
    use crate::part::Part;
    use crate::relief::Relief;
    use crate::solid::Solid;

    /// What a part is told while nothing is left of the budget, or with all the time
    fn told(part: Part, time: Option<Duration>) -> Option<String> {
        let printer = Printer::unmeasured();
        let design = Design::new(&printer, vec![part], vec![], vec![]).unwrap();
        let set = design.piece_set();
        let budget = KernelBudget {
            time,
            ..KernelBudget::default()
        };
        let mut found = None;
        let _ = budget.run(|| found = set.pieces[0].tip(&printer));
        found.map(|note| note.text)
    }

    #[test]
    fn a_search_that_ended_early_is_never_silent() {
        let part = || {
            let ball = sphere(20.0, RingOptions::default()).unwrap();
            Part::new("ball", &Solid::from(ball)).unwrap()
        };
        assert_eq!(told(part(), None), None);
        assert_eq!(
            told(part(), Some(Duration::ZERO)).unwrap(),
            "nobody knows whether another way up is better: the time of the budget is over"
        );
    }

    #[test]
    fn a_relief_that_ended_early_says_nothing_about_a_way() {
        let step = Relief::By(Length::mm(0.2)).step(&Printer::unmeasured());
        let ball = sphere(20.0, RingOptions::default()).unwrap();
        let ball = ball.moved(Affine::shift(v3(0.0, 0.0, 20.0))).unwrap();
        let budget = KernelBudget {
            time: Some(Duration::ZERO),
            ..KernelBudget::default()
        };
        let mut left = None;
        let _ = budget.run(|| left = Some(contact_left(step.unwrap(), &ball, ball.bed_contact())));
        assert!(left.unwrap().is_err());
        assert!(contact_left(step.unwrap(), &ball, ball.bed_contact()).is_ok());
    }

    #[test]
    fn a_relief_leaves_the_same_contact_over_upright_walls_and_bevels() {
        let step = Relief::By(Length::mm(0.2)).step(&Printer::unmeasured());
        let block = |w: f64, low: f64, high: f64| {
            let corner = v3(-w / 2.0, -w / 2.0, low);
            kernel_block(v3(w, w, high - low), BoxPosition::Corner(corner)).unwrap()
        };
        // under the wide block, a foot that is thinner than the first layer
        let stepped = block(20.0, 0.05, 9.0)
            .union(&block(10.0, 0.0, 1.0))
            .unwrap();
        for (solid, left) in [(block(20.0, 0.0, 9.0), 19.6 * 19.6), (stepped, 100.0)] {
            let own = step
                .unwrap()
                .contact_left(&solid, solid.bed_contact())
                .unwrap();
            assert!((own - left).abs() < 1e-6, "{own} and not {left}");
        }
    }

    #[test]
    fn a_part_of_very_many_triangles_is_told_that_nobody_looked() {
        let options = RingOptions {
            tolerance: Tolerance::new(0.001, 1.0).unwrap(),
            ..RingOptions::default()
        };
        let ball = sphere(20.0, options).unwrap();
        let count = ball.triangle_count();
        assert!(count > MOST_TRIANGLES, "{count}");
        let text = told(Part::new("ball", &Solid::from(ball)).unwrap(), None).unwrap();
        assert!(
            text.starts_with("nobody looked for a better way up"),
            "{text}"
        );
        assert!(text.contains(&format!("its {count} triangles")), "{text}");
    }

    #[test]
    fn contact_left_matches_real_relief_cut_on_stepped_and_sheared_parts() {
        // disjoint bed foot on z in [0, 0.05] and equal-area leg crossing z = 0.1, bridged below
        let corner_box = |x: f64, y: f64, z: f64, w: f64, d: f64, h: f64| {
            kernel_block(v3(w, d, h), BoxPosition::Corner(v3(x, y, z))).unwrap()
        };
        let stepped = corner_box(0.0, 0.0, 0.0, 5.0, 5.0, 0.05)
            .union(&corner_box(4.5, 0.0, 0.02, 6.0, 5.0, 0.03))
            .unwrap()
            .union(&corner_box(10.0, 0.0, 0.02, 5.0, 5.0, 9.98))
            .unwrap();
        let step_a = Relief::By(Length::mm(0.15))
            .step(&Printer::unmeasured())
            .unwrap();
        let exact_a = stepped
            .cut(&step_a.tool(&stepped).unwrap())
            .unwrap()
            .bed_contact();
        let got_a = step_a
            .contact_left(&stepped, stepped.bed_contact())
            .unwrap();
        assert!(exact_a < 1e-6, "real cut leaves no bed contact: {exact_a}");
        assert!(
            (got_a - exact_a).abs() < 1e-6,
            "stepped contact_left {got_a} != exact {exact_a}"
        );

        // 1.0 x 12.0 mm rib sheared 60 degrees from vertical along +X
        let shift = 0.2 * 3.0_f64.sqrt();
        let rib_profile = Loop::polygon(&[
            v2(0.0, 0.0),
            v2(1.0, 0.0),
            v2(1.0 + shift, 0.2),
            v2(0.7, 0.55),
            v2(0.5, 0.7),
            v2(0.15, 0.45),
            v2(shift, 0.2),
        ])
        .unwrap();
        let sheared = extrude(
            &Profile::new(rib_profile).unwrap(),
            12.0,
            Tolerance::STANDARD,
        )
        .unwrap()
        .moved(Affine::turn_x(90.0))
        .unwrap();
        let step_b = Relief::By(Length::mm(0.05))
            .step(&Printer::unmeasured())
            .unwrap();
        let exact_b = sheared
            .cut(&step_b.tool(&sheared).unwrap())
            .unwrap()
            .bed_contact();
        let got_b = step_b
            .contact_left(&sheared, sheared.bed_contact())
            .unwrap();
        let expected = (1.0 - 0.05 - 0.1 * 3.0_f64.sqrt()) * 11.9;
        assert!((exact_b - expected).abs() < 1e-4, "{exact_b} vs {expected}");
        assert!(
            (got_b - exact_b).abs() < 1e-6,
            "sheared contact_left {got_b} != exact {exact_b}"
        );
    }
}
