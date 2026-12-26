//! How the parts lie on the plates

use feruscad_kernel::{Affine, Bounds, ShapeError, Solid, v3};
use feruscad_units::Length;

use super::file::{Filed, FiledSet};
use super::relation::Relation;
use super::{Outcome, TOUCH, box_gap, mm, unclear};
use crate::fault::{Fault, FaultCode};
use crate::inexact::Reach;
use crate::name::Name;
use crate::part::{Brim, PartOptions, Supports};
use crate::plates::{Laid, Spot};
use crate::printer::{BedMargin, PrintArea};
use crate::report::{Answer, Basis, Limits, Subject, Verdict};
use crate::text::{plain, settled, size_text};

/// Parts on a plate closer than this may stick together, in mm
const LEAST_PLATE_GAP: f64 = 1.0;

/// The least gap between two parts on a plate that both ask for supports, in mm
const LEAST_SUPPORTED_GAP: f64 = 6.0;

/// A part may be larger than the bed by this much, which rounding takes, in mm
const SLACK: f64 = 1e-6;

/// Every answer that depends on where the parts lie: whether each part is on its bed, and whether
/// those on one plate have room between them
pub(crate) fn check_layout<'l>(
    filed: &FiledSet<'_>,
    plates: impl ExactSizeIterator<Item = &'l [Laid]>,
    area: PrintArea,
) -> Vec<Answer> {
    let count = plates.len();
    let mut answers = Vec::new();
    for on_it in plates {
        let mut there = Vec::new();
        for &Laid { piece, spot } in on_it {
            let f = &filed.printed()[piece];
            match f.lying.moved(spot.map()) {
                Ok(solid) => {
                    let part = f.standing(solid.bounds(), spot.map());
                    answers.push(f.check_bed(part, Some(spot), area));
                    there.push(OnPlate {
                        name: &f.piece.name,
                        options: &f.piece.options,
                        bounds: solid.bounds(),
                        solid,
                    });
                }
                Err(e) => {
                    let text = format!("it cannot be put on plate {}: {e}", spot.plate);
                    answers.push(unclear(Subject::Bed, &[&f.piece.name], text));
                }
            }
        }
        if let Some(first) = on_it.first() {
            check_plate(first.spot.plate, &there, &mut answers);
        }
    }
    let word = if count == 1 { "plate" } else { "plates" };
    let text = format!("the parts take {count} {word}");
    answers.push(Answer::new(
        Subject::Plates,
        Verdict::Holds(Basis::Exhaustive),
        text,
    ));
    answers
}

/// The answers without a layout. Each part is looked at as if it lay in the middle of the
/// room that the margins of the bed leave
pub(crate) fn check_without_layout(
    filed: &FiledSet<'_>,
    why: &Fault,
    area: PrintArea,
) -> Vec<Answer> {
    let verdict = match why.code {
        FaultCode::OverBudget | FaultCode::NotVerified => Verdict::NotClear,
        // The packer tries a finite set of layouts and may miss a better one.
        FaultCode::NoRoom | FaultCode::TooLarge => Verdict::Fails(Basis::Sampled),
        _ => Verdict::Fails(Basis::Exhaustive),
    };
    let refused = Answer::new(Subject::Plates, verdict, why.to_string());
    let alone = filed.printed().iter().map(|f| f.check_alone(area));
    alone.chain([refused]).collect()
}

/// How far a box reaches over the space of a printer inside of the margins, in mm. Below zero, it has
/// that much room
fn over_the_edge(b: Bounds, area: PrintArea) -> f64 {
    let sides = over_the_sides(b, area).map(|(_, by)| by);
    let above = b.high.z - area.bed.height.in_mm();
    sides.into_iter().fold(above, f64::max)
}

/// How far a box reaches over each side of the room inside of the margins, in mm
fn over_the_sides(b: Bounds, area: PrintArea) -> [(BedEdge, f64); 4] {
    let (low, high) = (area.low(), area.high());
    [
        (BedEdge::Left, low.x - b.low.x),
        (BedEdge::Right, b.high.x - high.x),
        (BedEdge::Front, low.y - b.low.y),
        (BedEdge::Back, b.high.y - high.y),
    ]
}

/// An edge of the bed that a margin runs along
#[derive(Clone, Copy)]
enum BedEdge {
    Left,
    Right,
    Front,
    Back,
}

impl BedEdge {
    fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Front => "front",
            Self::Back => "back",
        }
    }

    /// How wide the margin along it is
    fn margin(self, of: BedMargin) -> Length {
        match self {
            Self::Left => of.left(),
            Self::Right => of.right(),
            Self::Front => of.front(),
            Self::Back => of.back(),
        }
    }
}

/// How far a part reaches into the margin of the bed that it reaches into the most
#[derive(Clone, Copy)]
struct Intrusion {
    edge: BedEdge,
    /// In mm, and always above `TOUCH`
    by: f64,
}

impl Intrusion {
    /// None for a box that is in no margin. What hangs over an edge without one is not in a margin,
    /// however far it does
    fn of(b: Bounds, area: PrintArea) -> Option<Self> {
        let sides = over_the_sides(b, area).into_iter();
        let into = sides
            .filter(|&(edge, by)| edge.margin(area.margin) > Length::ZERO && by > TOUCH)
            .map(|(edge, by)| Self { edge, by });
        // the first of two that are the same
        into.reduce(|most, next| if next.by > most.by { next } else { most })
    }
}

impl Filed<'_> {
    /// The better of both turns, in the middle of the room inside of the margins
    fn check_alone(&self, area: PrintArea) -> Answer {
        let b = self.lying.bounds();
        let middle = area.middle();
        let to_zero = Affine::shift(v3(-b.center().x, -b.center().y, 0.0));
        let to_middle = Affine::shift(v3(middle.x, middle.y, 0.0));
        let quarter = Affine {
            x: v3(0.0, 1.0, 0.0),
            y: v3(-1.0, 0.0, 0.0),
            ..Affine::IDENTITY
        };
        let half = b.size() * 0.5;
        let centered = |x: f64, y: f64| Bounds {
            low: v3(middle.x - x, middle.y - y, 0.0),
            high: v3(middle.x + x, middle.y + y, b.high.z),
        };
        let as_it_is = (centered(half.x, half.y), to_zero.then(to_middle));
        let turned = (
            centered(half.y, half.x),
            to_zero.then(quarter).then(to_middle),
        );
        let is_better = over_the_edge(turned.0, area) < over_the_edge(as_it_is.0, area);
        let (there, map) = if is_better { turned } else { as_it_is };
        self.check_bed(self.standing(there, map), None, area)
    }

    /// The part where it stands on a plate, with the box around it there and the map to there
    fn standing(&self, there: Bounds, map: Affine) -> Standing {
        // only the solid as made knows which of its faces are from a grid
        let made = &self.piece.lying;
        let at_most = (made.most_grid_error() > 0.0).then(|| {
            let Bounds { low, high } = Reach::of(made, map).most;
            // it lies on the bed with the lowest place it has
            Bounds {
                low: v3(low.x, low.y, 0.0),
                high: v3(high.x, high.y, high.z - low.z),
            }
        });
        Standing { there, at_most }
    }

    /// How far the part sticks out of the space of the printer, as it lies on its plate, or else into
    /// a margin of the bed
    fn check_bed(&self, part: Standing, spot: Option<Spot>, area: PrintArea) -> Answer {
        let Standing { there, at_most } = part;
        let PrintArea { bed, margin } = area;
        let whole = PrintArea {
            margin: BedMargin::ZERO,
            ..area
        };
        let at_most = at_most.unwrap_or(there);
        let over = over_the_edge(there, whole);
        let over_at_most = over_the_edge(at_most, whole);
        let into = Intrusion::of(there, area);
        let into_at_most = Intrusion::of(at_most, area);
        let is_off = over > TOUCH || into.is_some();
        let help = if is_off { self.advice(area) } else { "" };
        let on_plate = spot.map_or(String::new(), |s| format!(" on plate {}", s.plate));
        let [width, depth, height] = [bed.width, bed.depth, bed.height].map(|x| plain(x.in_mm()));
        let size = size_text(there.size());
        let free = if margin.is_zero() {
            String::new()
        } else {
            format!(", which keeps {margin} free")
        };
        let text = format!(
            "over the edge. The part is {size}{on_plate}, and the bed {width} x {depth} mm, {height} mm high{free}{help}"
        );
        let into_text = |edge: BedEdge| {
            format!(
                "into the margin of {} mm along the {} edge of the bed. The part is {size}{on_plate}, and the bed {width} x {depth} mm{free}{help}",
                plain(edge.margin(margin).in_mm()),
                edge.as_str()
            )
        };
        let rounded = |text: String, more: &str| {
            format!(
                "{text}. A grid or fewer triangles rounded some of its faces, so it may be {more}"
            )
        };
        let parts = [&self.piece.name];
        let (answer, measured) = if over > TOUCH {
            (
                Outcome::Failed.answer(Basis::Bounded, Subject::Bed, &parts, text),
                over,
            )
        } else if let Some(into) = into {
            let text = into_text(into.edge);
            (
                Outcome::Failed.answer(Basis::Bounded, Subject::Bed, &parts, text),
                into.by,
            )
        } else if over_at_most > TOUCH {
            let text = rounded(text, &format!("{} mm over", settled(over_at_most)));
            (unclear(Subject::Bed, &parts, text), over)
        } else if let Some(at_most) = into_at_most {
            let text = into_text(at_most.edge);
            let text = rounded(text, &format!("{} mm into it", settled(at_most.by)));
            (unclear(Subject::Bed, &parts, text), 0.0)
        } else if let Some(brim) = self.brim_in_margin(there, area) {
            let text = format!(
                "into the margin along the {} edge of the bed, with the brim that the part asks for. The part is {size}{on_plate}, and the bed {width} x {depth} mm{free}",
                brim.edge.as_str()
            );
            (
                Outcome::Warned.answer(Basis::Bounded, Subject::Bed, &parts, text),
                brim.by,
            )
        } else {
            (
                Outcome::Passed.answer(Basis::Bounded, Subject::Bed, &parts, text),
                over,
            )
        };
        Answer {
            measured: Some(mm(settled(measured.max(0.0)))),
            limits: Some(Limits::AtMost(mm(0.0))),
            ..answer
        }
    }

    /// How far a brim of a chosen width reaches into a margin, if it does. The slicer lays any other
    /// brim as it likes, so nothing is known about that
    fn brim_in_margin(&self, there: Bounds, area: PrintArea) -> Option<Intrusion> {
        let Some(Brim::Width(wide)) = self.piece.options.brim else {
            return None;
        };
        let around = v3(wide.in_mm(), wide.in_mm(), 0.0);
        let with_brim = Bounds {
            low: there.low - around,
            high: there.high + around,
        };
        Intrusion::of(with_brim, area)
    }

    /// What to do about a part that hangs over the bed, or nothing when another place on the plate
    /// is enough
    fn advice(&self, area: PrintArea) -> &'static str {
        let size = self.lying.bounds().size();
        let (room, height) = (area.size(), area.bed.height.in_mm());
        let fits = |x: f64, y: f64, slack: f64| x <= room.x + slack && y <= room.y + slack;
        let lies = |x: f64, y: f64, slack: f64| fits(x, y, slack) || fits(y, x, slack);
        if size.z <= height + SLACK && lies(size.x, size.y, SLACK) {
            return "";
        }
        // width, depth and height after the part tips over to one side or to the front
        let tipped = [(size.z, size.y, size.x), (size.x, size.z, size.y)];
        if tipped
            .iter()
            .any(|&(x, y, z)| z <= height && lies(x, y, 0.0))
        {
            ". It has room another way up, which `print` gives it"
        } else {
            ". It has no room along the sides of the bed, whichever side is down. A `split` part is cut into pieces"
        }
    }
}

/// Where a part stands on a plate
struct Standing {
    /// The box around it
    there: Bounds,
    /// The box that it cannot leave when a grid rounded some of its faces
    at_most: Option<Bounds>,
}

/// A part that lies on a plate
struct OnPlate<'a> {
    name: &'a Name,
    options: &'a PartOptions,
    solid: Solid,
    bounds: Bounds,
}

/// Why two parts on a plate need a gap
#[derive(Clone, Copy)]
enum PlateNeed {
    Apart,
    /// The supports of both must not run into each other
    Supports,
    /// Room for the brims, in mm
    Brims(f64),
}

impl PlateNeed {
    fn of(a: &PartOptions, b: &PartOptions) -> Self {
        let asks =
            |o: &PartOptions| matches!(o.supports, Some(Supports::Everywhere | Supports::FromBed));
        let brim = |o: &PartOptions| match o.brim {
            Some(Brim::Width(wide)) => wide.in_mm(),
            Some(Brim::Auto | Brim::Off) | None => 0.0,
        };
        let most = if asks(a) && asks(b) {
            Self::Supports
        } else {
            Self::Apart
        };
        let brims = settled(brim(a) + brim(b));
        if brims > most.gap() {
            Self::Brims(brims)
        } else {
            most
        }
    }

    /// In mm
    fn gap(self) -> f64 {
        match self {
            Self::Apart => LEAST_PLATE_GAP,
            Self::Supports => LEAST_SUPPORTED_GAP,
            Self::Brims(mm) => mm,
        }
    }

    fn why(self) -> &'static str {
        match self {
            Self::Apart => "They may stick together when they are too close",
            Self::Supports => {
                "Both ask for supports, whose lines may run into each other there. A slicer then refuses the plate"
            }
            Self::Brims(_) => {
                "The brims that they ask for need that much. One ends where the next part or its brim begins, and then holds less"
            }
        }
    }
}

/// Two parts of a plate with a gap between them
#[derive(Clone, Copy)]
struct Neighbors<'a> {
    gap: f64,
    need: PlateNeed,
    parts: [&'a Name; 2],
}

impl Neighbors<'_> {
    /// Whether this pair is the one to tell about. Two parts that touch print as one, which is worse
    /// than any lack of room between two that do not
    fn is_worse_than(&self, other: &Self) -> bool {
        let rank = |n: &Self| (n.gap > TOUCH, n.spare());
        rank(self) < rank(other)
    }

    /// How much wider the gap is than it has to be, in mm
    fn spare(&self) -> f64 {
        self.gap - self.need.gap()
    }
}

/// Compares the parts on one plate, and tells about the two with the least room to spare
fn check_plate(plate: usize, all: &[OnPlate<'_>], answers: &mut Vec<Answer>) {
    let mut closest: Option<Neighbors<'_>> = None;
    // two parts that touch are told at once, and the search goes on for more of them
    let mut is_touching = false;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let need = PlateNeed::of(a.options, b.options);
            let near = box_gap(a.bounds, b.bounds);
            // boxes that are in each other say nothing about a gap, so such parts are always compared.
            // Parts whose boxes only touch may touch as well, which is told before any lack of room,
            // unless others do already. Half of `TOUCH` leaves room for how exact that comparison is, so
            // that the order of the parts decides nothing
            let is_far = near > -TOUCH / 2.0
                && closest.is_some_and(|c| {
                    (near > TOUCH || c.gap <= TOUCH) && near.max(0.0) - need.gap() >= c.spare()
                });
            if is_touching && near >= 0.0 || is_far {
                continue;
            }
            let parts = [a.name, b.name];
            let found: Result<Relation, ShapeError> = Relation::of(&a.solid, &b.solid);
            match found {
                Ok(Relation::Apart { gap }) => {
                    let next = Neighbors { gap, need, parts };
                    if !is_touching && closest.is_none_or(|c| next.is_worse_than(&c)) {
                        closest = Some(next);
                    }
                }
                Ok(met) => {
                    is_touching = true;
                    closest = None;
                    let place = format!(
                        "on plate {plate}. Without `plate` or a spot, a part goes where there is room"
                    );
                    answers.extend(met.fault(Subject::PlateGap, parts, &place));
                }
                Err(e) => {
                    is_touching = true;
                    closest = None;
                    let text = format!("the two cannot be compared on plate {plate}: {e}");
                    answers.push(unclear(Subject::PlateGap, &parts, text));
                }
            }
        }
    }
    let Some(Neighbors { gap, need, parts }) = closest else {
        return;
    };
    let outcome = if settled(gap) >= need.gap() {
        Outcome::Passed
    } else if gap > TOUCH {
        Outcome::Warned
    } else {
        Outcome::Failed
    };
    let text = format!(
        "between the two closest parts on plate {plate}. {}",
        need.why()
    );
    answers.push(Answer {
        measured: Some(mm(settled(gap))),
        limits: Some(Limits::AtLeast(mm(need.gap()))),
        ..outcome.answer(Basis::Bounded, Subject::PlateGap, &parts, text)
    });
}

#[cfg(kani)]
mod proofs;
