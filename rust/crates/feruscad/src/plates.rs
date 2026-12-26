//! Which piece lies on which plate, and where

mod deck;
mod order;
mod pack;

use feruscad_kernel::{Affine, V2, v2, v3};
use feruscad_units::Length;

pub(crate) use order::Order;

use crate::fault::{Fault, FaultCode, Result};
use crate::part::{Berth, Brim, Supports};
use crate::piece::Piece;
use crate::print::MOST_PLATES;
use crate::printer::Bed;
use deck::Patch;
use pack::{Home, Packed, Parcel, WAYS};

/// How far supports may reach beyond the part that they hold, in mm
///
/// Two parts that both have them need 5.25 to 6 mm between each other with the usual settings of
/// OrcaSlicer 2.5.4, or it finds that their lines meet and refuses to slice
const REACH: f64 = 2.5;

/// Whether a piece lies on the bed as its part asks, or a quarter turn away from that
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    None,
    Quarter,
}

impl Turn {
    fn degrees(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Quarter => 90.0,
        }
    }
}

/// Where a piece lies: its plate, counting from 1, a turn around its origin, and then a move from
/// the middle of the bed
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub(crate) plate: usize,
    pub(crate) turn: Turn,
    pub(crate) to: V2,
}

impl Spot {
    /// The middle of the bed, for a piece that only has to be somewhere
    pub(crate) const MIDDLE: Self = Self {
        plate: 1,
        turn: Turn::None,
        to: V2 { x: 0.0, y: 0.0 },
    };

    /// Takes [`Piece::lying`] to its place on the plate, where x = y = 0 is the middle of the bed
    pub(crate) fn map(self) -> Affine {
        let to = v3(self.to.x, self.to.y, 0.0);
        Affine::turn_z(self.turn.degrees()).then(Affine::shift(to))
    }
}

/// A piece with its place
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Laid {
    /// Its number in the list of pieces that the plates were made for
    pub(crate) piece: usize,
    pub(crate) spot: Spot,
}

/// All pieces of a design on plates, each on one of them
///
/// No plate is empty, and the order on a plate is that of the pieces, as in files. Pieces keep
/// 5 mm between them as far as their boxes tell, with the room for their brims and supports.
/// A piece that is larger than the bed has a plate for itself, and hangs over
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plates(Vec<Vec<Laid>>);

impl Plates {
    /// Spreads pieces over as few plates as it finds
    ///
    /// `before` has the parts of an earlier version of the same files. They stay where they were
    /// while they have room there, or at least on their plates, because a saved OrcaSlicer project
    /// knows a part by its place in the list
    pub(crate) fn of(pieces: &[Piece], bed: Bed, before: &Order) -> Result<Self> {
        let refused = |reason: String| Fault::new(FaultCode::TooLarge, "design", reason);
        if pieces.is_empty() {
            return Err(Fault::new(FaultCode::BadCount, "design", "it has no parts"));
        }
        let room = v2(bed.width.in_mm(), bed.depth.in_mm());
        let parcels: Vec<Parcel> = pieces.iter().map(|p| Parcel::of(p, room)).collect();
        let kept = || {
            let mut ways = [true, false].into_iter();
            ways.find_map(|still| pack_after(&before.homes(pieces, &parcels, still), room))
        };
        let earlier = if before.is_empty() { None } else { kept() };
        let packed = earlier.unwrap_or_else(|| pack_anew(&parcels, room));
        if packed.plates > MOST_PLATES {
            let count = packed.plates;
            return Err(refused(format!(
                "the layout uses {count} plates, and a project has up to {MOST_PLATES}"
            )));
        }
        if let Some(&crowded) = packed.crowded.first() {
            let subject = format!("part {}", pieces[crowded].name);
            let plate = packed.spots[crowded].plate;
            let reason = format!("it has no room on plate {plate}, which the design puts it on");
            let fault = Fault::new(FaultCode::NoRoom, subject, reason);
            return Err(fault.hint("give it another plate, or none"));
        }
        let mut plates = vec![Vec::new(); packed.plates];
        for (piece, &spot) in packed.spots.iter().enumerate() {
            plates[spot.plate - 1].push(Laid { piece, spot });
        }
        if let Some(empty) = plates.iter().position(Vec::is_empty) {
            let subject = format!("plate {}", empty + 1);
            let reason = "it has no parts, and a later plate has some";
            return Err(Fault::new(FaultCode::BadCount, subject, reason));
        }
        Ok(Self(plates))
    }

    /// The pieces on each plate, from the first one on
    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = &[Laid]> {
        self.0.iter().map(Vec::as_slice)
    }
}

/// The layout that takes the fewest plates, after the one that crowds the fewest parts
fn pack_anew(parcels: &[Parcel], bed: V2) -> Packed {
    let [first, rest @ ..] = WAYS;
    rest.iter().fold(first.pack(parcels, bed), |best, way| {
        let next = way.pack(parcels, bed);
        let rank = |p: &Packed| (p.crowded.len(), p.plates);
        if rank(&next) < rank(&best) {
            next
        } else {
            best
        }
    })
}

/// The layout with the fewest plates. None when a part has no room, or a plate no part
fn pack_after(parcels: &[Parcel], bed: V2) -> Option<Packed> {
    let mut best: Option<Packed> = None;
    for way in WAYS {
        let next = way.pack(parcels, bed);
        let is_better = best.as_ref().is_none_or(|b| next.plates < b.plates);
        if next.crowded.is_empty() && !next.has_gap() && is_better {
            best = Some(next);
        }
    }
    best
}

impl Parcel {
    /// The room for a piece as it lies on the bed, and after a quarter turn. Its supports and its
    /// brim are in it, as far as the bed has room
    fn of(piece: &Piece, bed: V2) -> Self {
        let b = piece.lying.bounds();
        let turns = [
            (Turn::None, v2(b.low.x, b.low.y), v2(b.high.x, b.high.y)),
            (
                Turn::Quarter,
                v2(-b.high.y, b.low.x),
                v2(-b.low.y, b.high.x),
            ),
        ];
        // a brim ends where the next part, its brim or the edge of the bed begins, and would hold
        // less than it should
        let brim = match piece.options.brim {
            Some(Brim::Width(wide)) => wide,
            Some(Brim::Auto | Brim::Off) | None => Length::mm(0.0),
        };
        let supports = match piece.options.supports {
            Some(Supports::Everywhere | Supports::FromBed) => REACH,
            Some(Supports::Off) | None => 0.0,
        };
        let around = brim.in_mm().max(supports);
        let reach = |bed: f64, size: f64| around.min(((bed - size) / 2.0).max(0.0));
        Self {
            home: match piece.options.berth {
                Berth::Anywhere => Home::Anywhere,
                Berth::On(plate) => Home::On(plate),
                Berth::At { plate, spot } => Home::At(Spot {
                    plate,
                    turn: Turn::None,
                    to: spot.into(),
                }),
            },
            shapes: turns.map(|(turn, low, high)| {
                let size = high - low;
                let more = if around == 0.0 {
                    v2(0.0, 0.0)
                } else {
                    v2(reach(bed.x, size.x), reach(bed.y, size.y))
                };
                pack::Shape {
                    turn,
                    patch: Patch {
                        low: low - more,
                        high: high + more,
                    },
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests;
