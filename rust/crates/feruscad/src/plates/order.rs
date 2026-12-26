//! The order of the parts in the files of a folder, which has to stay

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use feruscad_kernel::{REACH, v2};
use serde::{Deserialize, Serialize};

use super::pack::{Home, Parcel};
use super::{Plates, Spot, Turn};
use crate::fault::{Fault, FaultCode, Result};
use crate::json::pretty;
use crate::piece::Piece;
use crate::print::{File, MOST_PLATES, Settings, Tuned};
use crate::text::{plain, settled, tidy};
use feruscad_units::Length;

/// The file that remembers every part that a folder ever had, also those that a later version left
/// out
const ORDER: &str = "part-order.json";

const FORMAT: &str = "kit-part-order";

/// How to go on when a part needs another plate, or the design has another order
pub(crate) const REPACK_HINT: &str = "export with the layout repack, which lays all parts out again and keeps the place and the slicer settings of each one in the files";

/// Where a part lies on the plates of an export
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct PartPlace {
    /// Its plate, from 1
    pub plate: usize,
    /// How far its origin is from the middle of the bed, along the width and the depth, to a millionth
    /// of a millimeter. None when an earlier program left only the plate
    pub spot: Option<[Length; 2]>,
    /// Whether it stands a quarter turn away from what its part asks for
    pub is_turned: bool,
}

/// Such as `plate 2 at (12, -30) mm`
impl fmt::Display for PartPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "plate {}", self.plate)?;
        if let Some([x, y]) = self
            .spot
            .map(|spot| spot.map(|x| plain(settled(x.in_mm()))))
        {
            write!(f, " at ({x}, {y}) mm")?;
        }
        if self.is_turned {
            f.write_str(", turned by 90 degrees")?;
        }
        Ok(())
    }
}

/// A part that an export put into another place than the files before had it in
///
/// It still is the same part in the files, with its id and its place in their list
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct MovedPart {
    /// Its name in the files
    pub part: String,
    /// Its place in the list of the files, from 1, which never changes
    pub slot: usize,
    /// Where it was
    pub from: PartPlace,
    /// Where it is now
    pub to: PartPlace,
}

/// Such as `part lid (number 2 in the list): from plate 1 at (0, 0) mm to plate 2 at (12, -30) mm`
impl fmt::Display for MovedPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            part,
            slot,
            from,
            to,
        } = self;
        write!(
            f,
            "part {part} (number {slot} in the list): from {from} to {to}"
        )
    }
}

/// A part that files list, with the plate that it was on
#[derive(Clone, Debug, PartialEq)]
struct Known {
    id: String,
    plate: usize,
    /// Missing when only `parts.json` tells the plates
    spot: Option<Spot>,
}

impl Known {
    fn place(&self) -> PartPlace {
        PartPlace {
            plate: self.plate,
            spot: self
                .spot
                .map(|s| [s.to.x, s.to.y].map(|x| Length::mm(tidy(x)))),
            is_turned: self.spot.is_some_and(|s| s.turn == Turn::Quarter),
        }
    }

    /// Whether the other one lies somewhere else, as far as both places are known
    fn is_elsewhere(&self, other: &Self) -> bool {
        let is_off = |a: Spot, b: Spot| {
            let by = a.to - b.to;
            a.turn != b.turn || by.x.abs().max(by.y.abs()) > SAME_SPOT
        };
        self.plate != other.plate || self.spot.zip(other.spot).is_some_and(|(a, b)| is_off(a, b))
    }
}

/// Two spots that are this close are the same one, in mm
const SAME_SPOT: f64 = 1e-6;

/// The parts of a folder by plate, as the files list them. A new folder has none
///
/// OrcaSlicer reloads a part by the name of its file and its place in the list. With another order,
/// a part would silently get the settings of another one, also when that one is long gone from the
/// files
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Order {
    parts: Vec<Known>,
    /// The parts lie in the order of this list, which is not that of the design. A layout that was
    /// packed again leaves this, since it keeps the list and not the plates
    is_repacked: bool,
    /// What somebody chose in the slicer, by the id of the part
    tuned: BTreeMap<String, Tuned>,
}

#[derive(Serialize, Deserialize)]
struct RawOrder {
    format: String,
    version: u64,
    /// The order on the plates is that of `parts`, and not that of the design
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_repacked: bool,
    parts: Vec<RawKnown>,
}

#[derive(Serialize, Deserialize)]
struct RawKnown {
    id: String,
    plate: usize,
    place: Option<RawPlace>,
    /// What somebody chose for the part in the slicer
    #[serde(default, skip_serializing_if = "Settings::is_empty")]
    settings: Settings,
    /// The same for its bodies
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    body_settings: BTreeMap<String, Settings>,
}

#[derive(Serialize, Deserialize)]
struct RawPlace {
    turn: f64,
    x: f64,
    y: f64,
}

/// The fields of `parts.json` that say where a part is
#[derive(Deserialize)]
struct RawList {
    plates: Vec<RawPlate>,
}

#[derive(Deserialize)]
struct RawPlate {
    number: usize,
    parts: Vec<String>,
}

fn stray(path: &Path) -> Fault {
    let reason = "it is not a list of parts that this program wrote. Nothing was replaced. Write to another folder";
    Fault::new(FaultCode::NotOurs, path.display().to_string(), reason)
}

/// The JSON of a file, or nothing when it is not there
fn read_if_there<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>> {
    let unread = |e: std::io::Error| {
        let reason = format!("could not read the order of the parts in it: {e}");
        Fault::new(FaultCode::File, path.display().to_string(), reason)
    };
    if !path.try_exists().map_err(unread)? {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).map_err(unread)?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|_| stray(path))
}

impl RawKnown {
    fn new(id: String, plate: usize) -> Self {
        Self {
            id,
            plate,
            place: None,
            settings: Settings::new(),
            body_settings: BTreeMap::new(),
        }
    }

    /// Nothing for a place that the packer never gives, and for settings that no export writes
    fn checked(self) -> Option<(Known, Tuned)> {
        let Self {
            id,
            plate,
            place,
            settings,
            body_settings,
        } = self;
        let tuned = Tuned {
            part: settings,
            bodies: body_settings,
        };
        if !(1..=MOST_PLATES).contains(&plate) || !tuned.is_plain() {
            return None;
        }
        let spot = match place {
            None => None,
            Some(RawPlace { turn, x, y }) => {
                let turns = [Turn::None, Turn::Quarter];
                let turn = turns.into_iter().find(|t| t.degrees() == turn)?;
                let is_near = x.abs() <= REACH && y.abs() <= REACH;
                Some(is_near.then_some(Spot {
                    plate,
                    turn,
                    to: v2(x, y),
                })?)
            }
        };
        Some((Known { id, plate, spot }, tuned))
    }
}

impl Order {
    /// What an earlier export left in a folder. One of another program has only `parts.json`
    pub(crate) fn read(folder: &Path) -> Result<Self> {
        let path = folder.join(ORDER);
        if let Some(raw) = read_if_there::<RawOrder>(&path)? {
            let is_known = raw.format == FORMAT && raw.version == 1;
            let found = Self::checked(raw.parts).filter(|_| is_known);
            return found
                .map(|own| Self {
                    is_repacked: raw.is_repacked,
                    ..own
                })
                .ok_or_else(|| stray(&path));
        }
        let path = folder.join("parts.json");
        let list = read_if_there::<RawList>(&path)?;
        let plates = list.map_or_else(Vec::new, |list| list.plates);
        let known = plates.into_iter().flat_map(|p| {
            let plate = p.number;
            let parts = p.parts.into_iter();
            parts.map(move |id| RawKnown::new(id, plate))
        });
        Self::checked(known).ok_or_else(|| stray(&path))
    }

    fn checked(parts: impl IntoIterator<Item = RawKnown>) -> Option<Self> {
        let mut order = Self::default();
        for raw in parts {
            let (known, tuned) = raw.checked()?;
            if !tuned.is_empty() {
                order.tuned.insert(known.id.clone(), tuned);
            }
            order.parts.push(known);
        }
        Some(order)
    }

    /// The order in which files list the pieces
    pub(crate) fn of(plates: &Plates, pieces: &[Piece]) -> Self {
        let laid = plates.iter().flatten().map(|l| Known {
            id: pieces[l.piece].name.as_str().into(),
            plate: l.spot.plate,
            spot: Some(l.spot),
        });
        Self {
            parts: laid.collect(),
            ..Self::default()
        }
    }

    /// The ids of all parts that the folder ever had, in their order
    pub(crate) fn ids(&self) -> Vec<&str> {
        self.parts.iter().map(|k| k.id.as_str()).collect()
    }

    /// What somebody chose for a part in the slicer
    pub(crate) fn tuned(&self, id: &str) -> Tuned {
        self.tuned.get(id).cloned().unwrap_or_default()
    }

    /// The same with the settings of a project that somebody saved, in place of those from before
    pub(crate) fn with_tuned(self, parts: BTreeMap<String, Tuned>) -> Self {
        // a part that the project left out keeps what is known about it
        let mut tuned = self.tuned;
        tuned.extend(parts);
        tuned.retain(|_, own| !own.is_empty());
        Self { tuned, ..self }
    }

    /// The numbers of the pieces as files list them on one plate after the other. That is the order
    /// of the design, unless a layout was packed again
    pub(super) fn listing(&self, pieces: &[Piece]) -> Vec<usize> {
        if self.is_repacked {
            self.by_rank(pieces)
        } else {
            (0..pieces.len()).collect()
        }
    }

    /// The numbers of the pieces in the order that keeps the place of each one in the list: the known
    /// ones as they were, and then the new ones as the design has them
    pub(super) fn by_rank(&self, pieces: &[Piece]) -> Vec<usize> {
        let ids: Vec<&str> = pieces.iter().map(|p| p.name.as_str()).collect();
        self.ranked(&ids)
    }

    fn ranked(&self, ids: &[&str]) -> Vec<usize> {
        let rank = |&i: &usize| {
            let known = self.parts.iter().rposition(|k| k.id == ids[i]);
            known.unwrap_or(self.parts.len())
        };
        let mut all: Vec<usize> = (0..ids.len()).collect();
        // equal ones stay in the order of the design
        all.sort_by_key(rank);
        all
    }

    /// Whether some order of these parts keeps the place of each one in the list. One that is gone
    /// may only be followed by others that are gone, and never by a new one
    fn has_places_for(&self, ids: &[&str]) -> bool {
        let ranked = self.ranked(ids);
        ranked.iter().zip(&self.parts).all(|(&i, k)| k.id == ids[i])
    }

    /// The plate that each part was on, for those that the folder had
    pub(super) fn plate_of(&self, piece: &Piece) -> Option<usize> {
        let id = piece.name.as_str();
        self.parts.iter().rfind(|k| k.id == id).map(|k| k.plate)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The last plate that has or had a part
    pub(super) fn last_plate(&self) -> usize {
        self.parts.iter().map(|k| k.plate).max().unwrap_or(1)
    }

    /// Where the parts may go next to the files of this order
    ///
    /// Keeps every part on its plate from before, and new ones off all plates before the last,
    /// since they may only follow the old ones. With `still`, the old ones also keep their places
    pub(super) fn homes(&self, pieces: &[Piece], parcels: &[Parcel], still: bool) -> Vec<Parcel> {
        let last = self.last_plate();
        let homes = pieces.iter().zip(parcels).map(|(piece, parcel)| {
            let old = self.parts.iter().rfind(|k| k.id == piece.name.as_str());
            let home = match (old, parcel.home) {
                (None, Home::Anywhere) => Home::From(last),
                // a place of the design wins over the one from before
                (_, Home::At(_)) => parcel.home,
                // the design may have chosen another plate
                (Some(old), Home::On(plate)) if plate != old.plate => parcel.home,
                (Some(old), _) => match old.spot.filter(|_| still) {
                    Some(spot) => Home::Stay(spot),
                    None => Home::On(old.plate),
                },
                (None, home) => home,
            };
            Parcel {
                home,
                shapes: parcel.shapes,
            }
        });
        homes.collect()
    }

    /// Refuses an order of parts that does not go with this one of the same folder, where parts may
    /// only come and go at the end. Gives the longer one, with the new places
    pub(crate) fn followed_by(&self, now: Self, folder: &Path) -> Result<Self> {
        let is_same = |(a, b): (&Known, &Known)| a.id == b.id && a.plate == b.plate;
        if !self.parts.iter().zip(&now.parts).all(is_same) {
            return Err(self.changed(&now, folder));
        }
        let mut parts = now.parts;
        parts.extend(self.parts.iter().skip(parts.len()).cloned());
        Ok(Self {
            parts,
            is_repacked: self.is_repacked,
            tuned: self.tuned.clone(),
        })
    }

    /// The same for a layout that was packed again. Every part keeps its place in the list, and may
    /// go to another plate. `listing` has the pieces as that layout lists them
    pub(crate) fn repacked_by(&self, now: Self, listing: &[usize], folder: &Path) -> Result<Self> {
        let is_same = |(a, b): (&Known, &Known)| a.id == b.id;
        if !self.parts.iter().zip(&now.parts).all(is_same) {
            return Err(self.changed(&now, folder));
        }
        let mut parts = now.parts;
        // one that is gone waits behind all others, on a plate that surely is there
        let last = parts.last().map_or(1, |k| k.plate);
        let gone = self.parts.iter().skip(parts.len()).map(|k| Known {
            id: k.id.clone(),
            plate: last,
            spot: None,
        });
        parts.extend(gone);
        let is_design = listing.iter().enumerate().all(|(place, &i)| place == i);
        Ok(Self {
            parts,
            is_repacked: self.is_repacked || !is_design,
            tuned: self.tuned.clone(),
        })
    }

    fn changed(&self, now: &Self, folder: &Path) -> Fault {
        let reason = format!(
            "its files have or had {}, and this version lists {}. OrcaSlicer would give a part the settings of another one after a reload. Keep the order and add new parts at the end",
            self.listed(),
            now.listed()
        );
        let folder = folder.display().to_string();
        let hint = "if no OrcaSlicer project uses these files, as with those of a starter that you turned into your own part, export anew, which replaces all of them that nobody changed by hand";
        let fault = Fault::new(FaultCode::OrderChanged, folder, reason).hint(hint);
        if self.has_places_for(&now.ids()) {
            fault.hint(REPACK_HINT)
        } else {
            fault
        }
    }

    /// The parts that lie in another place than before, in the order of the files
    pub(crate) fn moved(&self, now: &Self) -> Vec<MovedPart> {
        let mut out = Vec::new();
        for (slot, new) in now.parts.iter().enumerate() {
            let old = self.parts.iter().rfind(|k| k.id == new.id);
            // without a spot it is gone now, and nothing of it lies anywhere
            let (Some(old), Some(_)) = (old, new.spot) else {
                continue;
            };
            if old.is_elsewhere(new) {
                out.push(MovedPart {
                    part: new.id.clone(),
                    slot: slot + 1,
                    from: old.place(),
                    to: new.place(),
                });
            }
        }
        out
    }

    fn listed(&self) -> String {
        let parts = self
            .parts
            .iter()
            .map(|k| format!("{} (plate {})", k.id, k.plate));
        parts.collect::<Vec<_>>().join(", ")
    }

    pub(crate) fn file(&self) -> Result<File> {
        let parts = self.parts.iter().map(|k| {
            let Tuned { part, bodies } = self.tuned(&k.id);
            RawKnown {
                place: k.spot.map(|spot| RawPlace {
                    turn: spot.turn.degrees(),
                    x: spot.to.x,
                    y: spot.to.y,
                }),
                settings: part,
                body_settings: bodies,
                ..RawKnown::new(k.id.clone(), k.plate)
            }
        });
        let raw = RawOrder {
            format: FORMAT.into(),
            version: 1,
            is_repacked: self.is_repacked,
            parts: parts.collect(),
        };
        let text = pretty(&raw)
            .map_err(|e| Fault::new(FaultCode::BadFile, ORDER, format!("it has no text: {e}")))?;
        // a project may never list a part that this file does not know, also when the export is cut off
        File::new(ORDER, text.into_bytes()).map(File::guarding)
    }
}

#[cfg(test)]
mod tests;
