//! The order of the parts in the files of a folder, which has to stay

use std::path::Path;

use feruscad_kernel::{REACH, v2};
use serde::{Deserialize, Serialize};

use super::pack::{Home, Parcel};
use super::{Plates, Spot, Turn};
use crate::fault::{Fault, FaultCode, Result};
use crate::json::pretty;
use crate::piece::Piece;
use crate::print::{File, MOST_PLATES};

/// The file that remembers every part that a folder ever had, also those that a later version left
/// out
const ORDER: &str = "part-order.json";

const FORMAT: &str = "kit-part-order";

/// A part that files list, with the plate that it was on
#[derive(Clone, Debug, PartialEq)]
struct Known {
    id: String,
    plate: usize,
    /// Missing when only `parts.json` tells the plates
    spot: Option<Spot>,
}

/// The parts of a folder by plate, as the files list them. A new folder has none
///
/// OrcaSlicer reloads a part by the name of its file and its place in the list. With another order,
/// a part would silently get the settings of another one, also when that one is long gone from the
/// files
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Order(Vec<Known>);

#[derive(Serialize, Deserialize)]
struct RawOrder {
    format: String,
    version: u64,
    parts: Vec<RawKnown>,
}

#[derive(Serialize, Deserialize)]
struct RawKnown {
    id: String,
    plate: usize,
    place: Option<RawPlace>,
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
    /// Nothing for a place that the packer never gives
    fn checked(self) -> Option<Known> {
        let Self { id, plate, place } = self;
        if !(1..=MOST_PLATES).contains(&plate) {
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
        Some(Known { id, plate, spot })
    }
}

impl Order {
    /// What an earlier export left in a folder. One of another program has only `parts.json`
    pub(crate) fn read(folder: &Path) -> Result<Self> {
        let path = folder.join(ORDER);
        if let Some(raw) = read_if_there::<RawOrder>(&path)? {
            let parts: Option<Vec<Known>> = raw.parts.into_iter().map(RawKnown::checked).collect();
            let is_known = raw.format == FORMAT && raw.version == 1;
            return parts
                .filter(|_| is_known)
                .map(Self)
                .ok_or_else(|| stray(&path));
        }
        let path = folder.join("parts.json");
        let list = read_if_there::<RawList>(&path)?;
        let plates = list.map_or_else(Vec::new, |list| list.plates);
        let known = plates.into_iter().flat_map(|p| {
            let plate = p.number;
            p.parts.into_iter().map(move |id| RawKnown {
                id,
                plate,
                place: None,
            })
        });
        let parts: Option<Vec<Known>> = known.map(RawKnown::checked).collect();
        parts.map(Self).ok_or_else(|| stray(&path))
    }

    /// The order in which files list the pieces
    pub(crate) fn of(plates: &Plates, pieces: &[Piece]) -> Self {
        let laid = plates.iter().flatten().map(|l| Known {
            id: pieces[l.piece].name.as_str().into(),
            plate: l.spot.plate,
            spot: Some(l.spot),
        });
        Self(laid.collect())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Where the parts may go next to the files of this order
    ///
    /// Keeps every part on its plate from before, and new ones off all plates before the last,
    /// since they may only follow the old ones. With `still`, the old ones also keep their places
    pub(super) fn homes(&self, pieces: &[Piece], parcels: &[Parcel], still: bool) -> Vec<Parcel> {
        let last = self.0.iter().map(|k| k.plate).max().unwrap_or(1);
        let homes = pieces.iter().zip(parcels).map(|(piece, parcel)| {
            let old = self.0.iter().rfind(|k| k.id == piece.name.as_str());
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
        if !self.0.iter().zip(&now.0).all(is_same) {
            let reason = format!(
                "its files have or had {}, and this version lists {}. OrcaSlicer would give a part the settings of another one after a reload. Keep the order and add new parts at the end",
                self.listed(),
                now.listed()
            );
            let folder = folder.display().to_string();
            let hint = "if no OrcaSlicer project uses these files, as with those of a starter that you turned into your own part, export anew, which replaces all of them that nobody changed by hand";
            return Err(Fault::new(FaultCode::OrderChanged, folder, reason).hint(hint));
        }
        let mut all = now.0;
        all.extend(self.0.iter().skip(all.len()).cloned());
        Ok(Self(all))
    }

    fn listed(&self) -> String {
        let parts = self
            .0
            .iter()
            .map(|k| format!("{} (plate {})", k.id, k.plate));
        parts.collect::<Vec<_>>().join(", ")
    }

    pub(crate) fn file(&self) -> Result<File> {
        let parts = self.0.iter().map(|k| RawKnown {
            id: k.id.clone(),
            plate: k.plate,
            place: k.spot.map(|spot| RawPlace {
                turn: spot.turn.degrees(),
                x: spot.to.x,
                y: spot.to.y,
            }),
        });
        let raw = RawOrder {
            format: FORMAT.into(),
            version: 1,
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
