//! Putting parts on as few plates as possible

use std::cmp::Reverse;

use feruscad_kernel::V2;

use super::deck::{Deck, Patch};
use super::{Spot, Turn};

/// Rounding must not refuse a part of exactly the size of the bed
pub(super) const SLACK: f64 = 1e-6;

/// Where a part may go
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Home {
    /// Wherever there is room
    Anywhere,
    /// On this plate, where there is room
    On(usize),
    /// On this plate or a later one, where there is room
    From(usize),
    /// Where it was, or else on that plate where there is room
    Stay(Spot),
    /// There, also when it has no room
    At(Spot),
}

impl Home {
    /// The only plate for the part, if it has one
    pub(super) fn only(self) -> Option<usize> {
        match self {
            Self::On(plate) | Self::Stay(Spot { plate, .. }) | Self::At(Spot { plate, .. }) => {
                Some(plate)
            }
            Self::Anywhere | Self::From(_) => None,
        }
    }
}

/// The outline of a part after a turn
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    pub(super) turn: Turn,
    pub(super) patch: Patch,
}

/// A part for the packer, with its outline as it is and after a quarter turn
#[derive(Clone, Debug)]
pub(super) struct Parcel {
    pub(super) home: Home,
    pub(super) shapes: [Shape; 2],
}

impl Parcel {
    /// The turns that fit into the room of an empty bed. Unless it `may_turn`, a part only turns when it must
    fn allowed(&self, room: V2, may_turn: bool) -> Vec<Shape> {
        let fits = |s: &&Shape| {
            let size = s.patch.size();
            size.x <= room.x + SLACK && size.y <= room.y + SLACK
        };
        let most = if may_turn { self.shapes.len() } else { 1 };
        self.shapes
            .iter()
            .filter(fits)
            .take(most)
            .copied()
            .collect()
    }
}

/// In which order parts go onto the plates
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turns {
    /// As the design has them, and none goes back to an earlier plate. So the files list the parts
    /// in the order of the design, and a part that comes last there can come and go without moving
    /// another one in the list
    InOrder,
    /// As the design has them, each on the first plate with room
    FirstRoom,
    LargestFirst,
}

/// How parts go onto the plates, and whether they turn
#[derive(Clone, Copy)]
pub(super) struct Way {
    turns: Turns,
    may_turn: bool,
}

const fn way(turns: Turns, may_turn: bool) -> Way {
    Way { turns, may_turn }
}

/// Ways that leave more as the design has it come first, and win when another way saves no plate
pub(super) const WAYS: [Way; 6] = [
    way(Turns::InOrder, false),
    way(Turns::InOrder, true),
    way(Turns::FirstRoom, false),
    way(Turns::FirstRoom, true),
    way(Turns::LargestFirst, false),
    way(Turns::LargestFirst, true),
];

/// A finished layout
pub(super) struct Packed {
    /// The place of each part, in their order
    pub(super) spots: Vec<Spot>,
    pub(super) plates: usize,
    /// The parts that had to go where another one is
    pub(super) crowded: Vec<usize>,
}

impl Packed {
    pub(super) fn has_gap(&self) -> bool {
        let is_used = |plate| self.spots.iter().any(|s| s.plate == plate);
        !(1..=self.plates).all(is_used)
    }
}

/// A place that the packer found, with the room that the part takes there
///
/// Room that is not known keeps the part where it is when the others go to the middle
#[derive(Clone, Copy)]
struct Found {
    spot: Spot,
    room: Option<Patch>,
}

/// The plates while they fill up
struct Stack {
    room: Patch,
    decks: Vec<Deck>,
    found: Vec<Option<Found>>,
}

impl Stack {
    /// The plate with this number, after adding those that are missing
    fn deck(&mut self, plate: usize) -> &mut Deck {
        let count = self.decks.len().max(plate);
        self.decks.resize_with(count, || Deck::new(self.room));
        &mut self.decks[plate - 1]
    }

    fn is_empty(&self, plate: usize) -> bool {
        !self.found.iter().flatten().any(|f| f.spot.plate == plate)
    }

    /// Room for one of the shapes on the `only` plate, or on the first one from `least` on that has
    /// it. That may be a new one
    fn find(&mut self, shapes: &[Shape], only: Option<usize>, least: usize) -> Option<Chosen> {
        let new = self.decks.len() + 1;
        let plates = only.map_or(least.min(new)..=new, |plate| plate..=plate);
        for plate in plates {
            if let Some((shape, low)) = self.deck(plate).find(shapes) {
                return Some(Chosen { plate, shape, low });
            }
        }
        None
    }
}

/// A shape that goes to a plate with its lower left corner at a place
struct Chosen {
    plate: usize,
    shape: Shape,
    low: V2,
}

impl Way {
    /// Puts all parts into the `area` of each plate
    pub(super) fn pack(self, parcels: &[Parcel], area: Patch) -> Packed {
        let mut stack = Stack {
            room: area,
            decks: Vec::new(),
            found: vec![None; parcels.len()],
        };
        // plates that have a part with a place already
        let mut settled: Vec<usize> = Vec::new();
        // what the design puts somewhere goes first, and then what stays, so that the others find the
        // room that is left
        for (i, parcel) in parcels.iter().enumerate() {
            let Home::At(spot) = parcel.home else {
                continue;
            };
            let there = parcel.shapes.iter().filter(|s| s.turn == spot.turn);
            for shape in there {
                stack.deck(spot.plate).fill(shape.patch.moved(spot.to));
            }
            stack.found[i] = Some(Found { spot, room: None });
            settled.push(spot.plate);
        }
        for (i, parcel) in parcels.iter().enumerate() {
            let Home::Stay(spot) = parcel.home else {
                continue;
            };
            let deck = stack.deck(spot.plate);
            let same = parcel.shapes.iter().find(|s| s.turn == spot.turn);
            let there = same.map(|s| s.patch.moved(spot.to));
            if let Some(there) = there.filter(|&there| deck.has_room(there)) {
                deck.fill(there);
                stack.found[i] = Some(Found { spot, room: None });
                settled.push(spot.plate);
            }
        }
        let mut order: Vec<usize> = (0..parcels.len())
            .filter(|&i| stack.found[i].is_none())
            .collect();
        let footprint = |i: usize| {
            let size = parcels[i].shapes[0].patch.size();
            size.x * size.y
        };
        if self.turns == Turns::LargestFirst {
            order.sort_by(|&a, &b| footprint(b).total_cmp(&footprint(a)));
        }
        // parts with a plate of their own come first, and equal ones stay in the order of the
        // design
        order.sort_by_key(|&i| Reverse(parcels[i].home.only().is_some()));
        let mut crowded = Vec::new();
        // the first plate for the next part without a plate of its own
        let mut next = 1;
        for i in order {
            let parcel = &parcels[i];
            let shapes = parcel.allowed(area.size(), self.may_turn);
            let only = parcel.home.only();
            let least = match parcel.home {
                Home::From(plate) => plate.max(next),
                _ => next,
            };
            let plate = if shapes.is_empty() {
                // larger than the bed in every way, so the check of the bed tells about it. It
                // shares no plate, and takes an empty one if it can, since the error about an empty
                // plate would hide that check
                let count = stack.decks.len();
                let empty = (least..=count).find(|&k| stack.is_empty(k));
                let plate = only.or(empty).unwrap_or(count + 1);
                stack.deck(plate).close();
                let Shape { turn, patch } = parcel.shapes[0];
                let to = (patch.middle() - area.middle()) * -1.0;
                let spot = Spot { plate, turn, to };
                stack.found[i] = Some(Found { spot, room: None });
                plate
            } else {
                let chosen = stack.find(&shapes, only, least).unwrap_or_else(|| {
                    // no room on the plate that the design asks for
                    crowded.push(i);
                    let shape = shapes[0];
                    Chosen {
                        plate: only.unwrap_or(least),
                        shape,
                        low: area.middle() - shape.patch.size() * 0.5,
                    }
                });
                let Chosen { plate, shape, low } = chosen;
                let room = Patch {
                    low,
                    high: low + shape.patch.size(),
                };
                stack.deck(plate).fill(room);
                let to = low - shape.patch.low;
                let spot = Spot {
                    plate,
                    turn: shape.turn,
                    to,
                };
                stack.found[i] = Some(Found {
                    spot,
                    room: Some(room),
                });
                plate
            };
            if only.is_none() && self.turns == Turns::InOrder {
                next = plate;
            }
        }
        let plates = stack.decks.len();
        let mut found: Vec<Found> = stack.found.into_iter().flatten().collect();
        for plate in (1..=plates).filter(|plate| !settled.contains(plate)) {
            center(&mut found, plate, area.middle());
        }
        Packed {
            spots: found.into_iter().map(|f| f.spot).collect(),
            plates,
            crowded,
        }
    }
}

/// Moves the parts of a plate to the middle of its room
fn center(found: &mut [Found], plate: usize, middle: V2) {
    let on_it = |f: &&mut Found| f.spot.plate == plate && f.room.is_some();
    let all = found.iter_mut().filter(on_it).filter_map(|f| f.room);
    let Some(all) = all.reduce(Patch::join) else {
        return;
    };
    let by = all.middle() - middle;
    for f in found.iter_mut().filter(on_it) {
        f.spot.to = f.spot.to - by;
    }
}
