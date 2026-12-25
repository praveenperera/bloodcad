//! The bodies of a file at their places, with those together that are alike

use std::collections::HashMap;

use feruscad_kernel::{
    Affine, Bounds, InspectError, Placement, ShapeError, Solid, Topology, V3, v3,
};

use super::faces::{Extent, FaceMark, are_same, flat_facts, free_told, marks_of};
use super::rounds::round_facts;
use super::words::{SAME, tidy};
use super::{BodyNumber, Fact};
use crate::step::{StepBody, StepFault, StepModel};

/// Ways round that are compared face by face
const MOST_TURNS: usize = 8;

/// A body as it is told: the first of those that are alike, with all their numbers and names
pub(super) struct Shown {
    pub(super) named: Vec<Named>,
    /// Where each one is that looks like the first one. At least one
    pub(super) boxes: Vec<Bounds>,
    /// The others
    pub(super) turned: Vec<Turned>,
    pub(super) volume: f64,
    area: f64,
    marks: Vec<FaceMark>,
    /// Its holes and shafts, the largest first
    pub(super) rounds: Vec<Fact>,
    /// Its flat faces, the largest first
    pub(super) flats: Vec<Fact>,
    /// What is no plane and nothing round
    pub(super) free: Option<String>,
}

/// The number and the name of a body
#[derive(Clone)]
pub(super) struct Named {
    pub(super) number: usize,
    pub(super) name: String,
}

/// Copies of a body that lie another way round than the first one, all of them alike
pub(super) struct Turned {
    pub(super) by: Affine,
    pub(super) boxes: Vec<Bounds>,
}

/// A body without a shape
pub(super) struct Lost {
    pub(super) named: Named,
    pub(super) fault: Unlisted,
    pub(super) boxes: Vec<Bounds>,
}

/// Why a listing does not tell about a body
pub(super) enum Unlisted {
    /// The reader gave no solid
    Unread(StepFault),
    /// The solid has no faces that can be told apart
    Unseen(InspectError),
}

impl From<StepFault> for Unlisted {
    fn from(fault: StepFault) -> Self {
        Self::Unread(fault)
    }
}

/// The bodies that a listing tells about, the largest first
pub(super) struct Sorted {
    pub(super) shown: Vec<Shown>,
    pub(super) missing: Vec<Lost>,
}

/// The room that a body takes, as a thin shell matters as much as a full block
fn room_of(boxes: &[Bounds]) -> f64 {
    boxes.first().map_or(0.0, |b| {
        let V3 { x, y, z } = b.size();
        (x + 0.1) * (y + 0.1) * (z + 0.1)
    })
}

/// The box around a box after a move
fn moved_box(b: Bounds, by: Placement) -> Bounds {
    let corners = (0..8).map(|k| {
        let pick = |bit: u8, low: f64, high: f64| if k & bit == 0 { low } else { high };
        by.point(v3(
            pick(1, b.low.x, b.high.x),
            pick(2, b.low.y, b.high.y),
            pick(4, b.low.z, b.high.z),
        ))
    });
    let corners = corners.map(|p| Bounds { low: p, high: p });
    corners.reduce(Bounds::join).expect("a box has corners")
}

/// Puts each body where the assembly has it. `only` picks one
pub(super) fn sorted(model: &StepModel, only: Option<BodyNumber>) -> Sorted {
    let mut out = Sorted {
        shown: Vec::new(),
        missing: Vec::new(),
    };
    for (i, body) in model.bodies.iter().enumerate() {
        if only.is_some_and(|n| n.row() != i) {
            continue;
        }
        let named = Named {
            number: i + 1,
            name: tidy(&body.name),
        };
        if let Err(fault) = out.take(body, named.clone()) {
            let at = |&place: &Placement| body.span.map(|b| moved_box(b, place));
            out.missing.push(Lost {
                named,
                fault,
                boxes: body.places.iter().filter_map(at).collect(),
            });
        }
    }
    // the larger ones first, and then in the order of the file
    out.shown
        .sort_by(|a, b| room_of(&b.boxes).total_cmp(&room_of(&a.boxes)));
    out.missing
        .sort_by(|a, b| room_of(&b.boxes).total_cmp(&room_of(&a.boxes)));
    out
}

/// The boxes of all copies, with those together that lie the same way round. The first one is at the
/// first place
fn turns_of(extent: &Extent<'_>, places: &[Placement]) -> Vec<Turned> {
    /// The box of a turn with its origin at zero
    struct AtZero(Bounds);
    let mut out: Vec<(AtZero, Turned)> = Vec::new();
    let mut known: HashMap<[i64; 6], usize> = HashMap::new();
    let Some(first) = places.first() else {
        return Vec::new();
    };
    let back = first.inverse();
    for &place in places {
        let [x, y, _, origin] = place.map().columns();
        // equal ones are found by their parts as whole numbers
        let key = [x.x, x.y, x.z, y.x, y.y, y.z].map(|v| (v * 1e6).round() as i64);
        let i = *known.entry(key).or_insert_with(|| {
            let b = extent.after(place.map());
            let at_zero = Bounds {
                low: b.low - origin,
                high: b.high - origin,
            };
            let turned = Turned {
                by: back.then(place).map(),
                boxes: Vec::new(),
            };
            out.push((AtZero(at_zero), turned));
            out.len() - 1
        });
        let (AtZero(b), turned) = &mut out[i];
        turned.boxes.push(Bounds {
            low: b.low + origin,
            high: b.high + origin,
        });
    }
    out.into_iter().map(|(_, turned)| turned).collect()
}

fn broken(e: ShapeError) -> StepFault {
    StepFault::Broken(e.into())
}

impl Sorted {
    /// Adds a body, or counts it to one that has the same faces at the same places
    fn take(&mut self, body: &StepBody, named: Named) -> Result<(), Unlisted> {
        let solid = match &body.shape {
            Ok(shape) => shape.painted.solid(),
            Err(fault) => return Err(fault.clone().into()),
        };
        let turns = turns_of(
            &Extent::of(&solid.topology().map_err(Unlisted::Unseen)?),
            &body.places,
        );
        let mut turns = turns.into_iter();
        let (Some(first), Some(place)) = (turns.next(), body.places.first()) else {
            return Ok(());
        };
        let solid = solid.moved(place.map()).map_err(broken)?;
        let topology = solid.topology().map_err(Unlisted::Unseen)?;
        let mut boxes = first.boxes;
        let (size, corner) = (boxes[0].size(), boxes[0].low);
        let marks = marks_of(&topology, corner);
        let mut turned: Vec<Turned> = Vec::new();
        for (i, turn) in turns.enumerate() {
            // a round pin looks the same after a turn around its axis
            let is_same = i < MOST_TURNS
                && (turn.boxes[0].size() - size).len() < SAME
                && looks_same(&solid, &turn, &marks);
            if is_same {
                boxes.extend(turn.boxes);
            } else {
                turned.push(turn);
            }
        }
        let (volume, area) = (solid.volume(), solid.area());
        let is_alike = |o: &&mut Shown| {
            (o.boxes[0].size() - size).len() < SAME
                && (o.volume - volume).abs() < 1e-5 * volume
                && (o.area - area).abs() < 1e-5 * area
                && are_same(&o.marks, &marks)
        };
        if let Some(o) = self.shown.iter_mut().find(is_alike) {
            o.named.push(named);
            o.boxes.extend(boxes);
            o.turned.extend(turned);
            return Ok(());
        }
        self.shown.push(Shown {
            named: vec![named],
            boxes,
            turned,
            volume,
            area,
            marks,
            rounds: by_worth(round_facts(&topology)),
            flats: by_worth(flat_facts(&topology)),
            free: free_told(&topology),
        });
        Ok(())
    }
}

/// Whether a body has the same faces after a turn
fn looks_same(solid: &Solid, turn: &Turned, marks: &[FaceMark]) -> bool {
    let Ok(moved) = solid.moved(turn.by) else {
        return false;
    };
    let topology: Result<Topology<'_>, _> = moved.topology();
    topology.is_ok_and(|t| are_same(marks, &marks_of(&t, turn.boxes[0].low)))
}

fn by_worth(mut facts: Vec<Fact>) -> Vec<Fact> {
    facts.sort_by(|a, b| b.worth.total_cmp(&a.worth));
    facts
}
