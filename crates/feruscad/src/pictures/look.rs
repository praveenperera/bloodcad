//! One picture of a design as somebody asks for it, before any check

use std::fmt;

use feruscad_kernel::{Affine, Bounds, in_parallel};
use feruscad_view::{Cut, Sheet, Side, View, apart, part_color};

use super::{Album, refused};
use crate::bounds::Bounds3;
use crate::design::Design;
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::piece::Piece;
use crate::place::Plane;

/// Where a [`Look`] looks from
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LookFrom {
    /// Six views on one picture. With a cut, two of them show it
    #[default]
    Everywhere,
    /// From -y
    Front,
    /// From +y
    Back,
    /// From -x
    Left,
    /// From +x
    Right,
    /// From +z
    Top,
    /// From -z
    Bottom,
    /// From above, over the corner between the front and the right side
    Corner,
}

impl LookFrom {
    fn side(self) -> Option<Side> {
        Some(match self {
            Self::Everywhere => return None,
            Self::Front => Side::Front,
            Self::Back => Side::Back,
            Self::Left => Side::Left,
            Self::Right => Side::Right,
            Self::Top => Side::Top,
            Self::Bottom => Side::Bottom,
            Self::Corner => Side::Corner,
        })
    }

    /// The views of the picture, or none for the usual ones
    fn views(self, cut: Option<Cut>) -> Option<Vec<View>> {
        match (self.side(), cut) {
            (None, None) => None,
            (None, Some(cut)) => Some(vec![
                View::Top,
                View::Corner,
                View::Opened(cut),
                View::Front,
                View::Right,
                View::Cut(cut),
            ]),
            (Some(side), None) => Some(vec![side.view()]),
            (Some(side), Some(cut)) => Some(vec![side.section(cut)]),
        }
    }
}

/// What a picture of a design shows, for [`Design::look`]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// Where it looks from
    pub from: LookFrom,
    /// Cuts all parts open here. The side that the plane faces goes away. From a single side it is the half
    /// in front of the viewer
    pub cut: Option<Plane>,
    /// Moves the parts away from each other: 0 leaves them in place, and 1 is as far as they go. A cut stays
    /// where it is, so it goes through the parts as they are then
    pub explode: f64,
    /// Parts to leave out, by their names. The name of a split part stands for all of its pieces
    pub hide: Vec<String>,
}

/// A part on a picture of [`Design::look`]
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct LookedPart {
    /// Its name in the files
    pub name: Name,
    /// The box around it where the picture shows it, before a cut
    pub bounds: Bounds3,
}

/// A picture of [`Design::look`]
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Looked {
    /// The bytes of a PNG file. The same look at the same design gives the same ones
    pub png: Vec<u8>,
    /// In pixels
    pub width: usize,
    /// In pixels
    pub height: usize,
    /// The parts that it shows
    pub parts: Vec<LookedPart>,
    /// The parts that somebody left out
    pub hidden: Vec<Name>,
    /// What its heading says is wrong, and which parts have no shape to draw. No check is behind it
    pub notes: Vec<String>,
}

/// Why a picture of a design could not be drawn
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum LookError {
    /// The hide list left no pieces to draw
    AllHidden(Fault),
    /// Any other fault while preparing or drawing the picture
    Fault(Fault),
}

impl LookError {
    /// The diagnostic to show for this refusal
    pub fn fault(&self) -> &Fault {
        match self {
            Self::AllHidden(fault) | Self::Fault(fault) => fault,
        }
    }
}

impl fmt::Display for LookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fault().fmt(f)
    }
}

impl std::error::Error for LookError {}

impl From<Fault> for LookError {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

impl From<LookError> for Fault {
    fn from(error: LookError) -> Self {
        match error {
            LookError::AllHidden(fault) | LookError::Fault(fault) => fault,
        }
    }
}

impl Design {
    /// Draws the finished object for a quick look, also where a check would refuse it
    ///
    /// Nothing is judged, so a design that looks right may still fail in [`verify`](Self::verify)
    ///
    /// ```
    /// use feruscad::{Design, Direction, Look, LookFrom, Part, Plane, Point3, Printer, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let post = Solid::cylinder(mm(20.0), mm(12.0), Point3::ORIGIN)?;
    /// let design = Design::new(&Printer::unmeasured(), vec![Part::new("post", &post)?], vec![], vec![])?;
    /// let cut = Plane::facing((mm(0.0), mm(0.0), mm(5.0)), Direction::Z)?;
    /// let look = Look { from: LookFrom::Corner, cut: Some(cut), ..Look::default() };
    /// let looked = design.look(&look)?;
    /// assert!(looked.png.starts_with(b"\x89PNG"));
    /// assert_eq!(looked.parts[0].name.as_str(), "post");
    /// # Ok(())
    /// # }
    /// ```
    pub fn look(&self, look: &Look) -> Result<Looked> {
        self.look_with_cause(look).map_err(Fault::from)
    }

    /// Draws like [`look`](Self::look) and distinguishes an empty picture caused by the hide list
    pub fn look_with_cause(&self, look: &Look) -> std::result::Result<Looked, LookError> {
        if !(0.0..=1.0).contains(&look.explode) {
            let reason = "parts are from 0 to 1 of the way apart";
            return Err(Fault::new(FaultCode::OutOfRange, "explode", reason).into());
        }
        let set = self.piece_set();
        let mut notes: Vec<String> = set
            .answers
            .iter()
            .map(|own| format!("there is no picture of {own}"))
            .collect();
        if set.pieces.is_empty() {
            let fault = Fault::new(
                FaultCode::NothingLeft,
                "picture",
                "the design has no part to draw",
            );
            return Err(match notes.into_iter().next() {
                Some(note) => fault.hint(note),
                None => fault,
            }
            .into());
        }
        for name in &look.hide {
            let is_it = |p: &Piece| *name == p.name.as_str() || *name == *p.item.part().as_str();
            if !set.pieces.iter().any(is_it) {
                let names: Vec<&str> = set.pieces.iter().map(|p| p.name.as_str()).collect();
                let reason = "there is no part of this name to hide";
                let fault = Fault::new(FaultCode::UnknownPart, format!("part {name}"), reason);
                return Err(fault
                    .hint(format!("the parts are {}", names.join(", ")))
                    .into());
            }
        }
        let is_hidden = |p: &Piece| {
            let mut names = look.hide.iter();
            names.any(|own| *own == p.name.as_str() || *own == *p.item.part().as_str())
        };
        let shown: Vec<usize> = (0..set.pieces.len())
            .filter(|&i| !is_hidden(&set.pieces[i]))
            .collect();
        if shown.is_empty() {
            let fault = Fault::new(FaultCode::NothingLeft, "picture", "no part is left to draw");
            return Err(LookError::AllHidden(fault.hint("hide fewer parts")));
        }

        let bounds: Vec<Bounds> = set.pieces.iter().map(|p| p.placed.bounds()).collect();
        if look.explode > 0.0 && bounds.len() == 1 {
            notes.push("there is only one part, so nothing moves apart".into());
        }
        let ways = apart(&bounds);
        let album = Album {
            title: self.name().as_str(),
            set: &set,
            first: set.first_color(),
            hanging: self.printer().max_overhang().in_degrees(),
        };
        let parts = in_parallel(&shown, |&i| {
            let by = Affine::shift(ways[i] * look.explode);
            let piece = &set.pieces[i];
            let part = album.part(piece, &piece.placed, by)?;
            // a part keeps its color when another one is hidden
            Ok(match part.color() {
                Some(_) => part,
                None => part.with_color(part_color(i)),
            })
        });
        let parts = parts.into_iter().collect::<Result<Vec<_>>>()?;
        let listed = shown.iter().zip(&parts).map(|(&i, part)| LookedPart {
            name: set.pieces[i].name.clone(),
            bounds: Bounds3(part.bounds()),
        });
        let listed: Vec<LookedPart> = listed.collect();

        let cut = look.cut.map(|own| {
            let (at, away) = (own.0.origin(), own.0.normal().vector());
            Cut::plane(at, away).map_err(refused("cut"))
        });
        let cut = cut.transpose()?;
        if let (Some(cut), Some(side)) = (cut, look.from.side())
            && side.is_edge_on(cut)
        {
            notes.push(
                "this view looks along the cut, so what it cuts through does not show".into(),
            );
        }
        let around = parts.iter().map(feruscad_view::Part::bounds);
        let around = Bounds3(around.fold(Bounds::NONE, Bounds::join));
        let title = if look.explode > 0.0 {
            format!("{}, moved apart", self.name())
        } else {
            self.name().to_string()
        };
        let mut sheet = Sheet::new(&title, parts);
        if let Some(views) = look.from.views(cut) {
            sheet = sheet.with_views(views);
        }
        let drawing = sheet.draw().map_err(|why| {
            let is_beside = matches!(why, feruscad_view::SheetError::CutMisses(_));
            let fault = refused("picture")(why);
            if is_beside {
                let (low, high) = (around.low(), around.high());
                return fault.hint(format!(
                    "the parts go from ({}, {}, {}) to ({}, {}, {})",
                    low.x, low.y, low.z, high.x, high.y, high.z
                ));
            }
            fault
        })?;
        notes.extend(drawing.problems);
        Ok(Looked {
            png: drawing.picture.to_png(),
            width: drawing.picture.width(),
            height: drawing.picture.height(),
            parts: listed,
            hidden: set
                .pieces
                .iter()
                .filter(|p| is_hidden(p))
                .map(|p| p.name.clone())
                .collect(),
            notes,
        })
    }
}
