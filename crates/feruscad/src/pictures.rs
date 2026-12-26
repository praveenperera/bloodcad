//! Pictures of a design: finished, on its plates, each part alone, and all of it at a glance

mod look;

pub use look::{Look, LookError, LookFrom, Looked, LookedPart};

use feruscad_kernel::{self as kernel, Affine, ShapeErrorKind, in_parallel};
use feruscad_view::{
    Bed, Drawing, Mesh, MeshError, NARROWEST, Part, Picture, Sheet, SheetError, View, Viewer,
    ViewerPart, stacked,
};

use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::filament::Color;
use crate::motion::playback::tracks_of;
use crate::piece::AssemblyPiece;
use crate::piece::{Colors, PLAIN_COLOR, Piece, PieceSet};
use crate::plates::{Laid, Plates};
use crate::print::File;
use crate::verify::Verified;

/// The one picture that shows everything, for a first look
const OVERVIEW: &str = "pictures/overview.png";
/// The interactive 3D viewer for a browser
pub(crate) const VIEWER: &str = "viewer.html";
/// The folder with a picture of each part
const PARTS: &str = "pictures/parts/";
/// Width of pictures that have a whole row of the overview
const FULL_ROW: usize = 1500;
/// Up to so many parts have a whole row of it
const FULL_ROWS: usize = 4;
/// Up to so many have a place in it, since more would be too small to see. All of them have a
/// picture of their own
const MOST_IN_ROWS: usize = 12;
/// Pictures that are drawn at the same time, as each takes about 200 MB until it is done
const AT_ONCE: usize = 4;

/// Pictures of a design as files, and what they show that somebody should look at
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Pictures {
    /// PNG files in the folder `pictures`
    pub files: Vec<File>,
    /// What the headings say is wrong, each with the path of its picture
    ///
    /// It changes no result, as the checks alone decide that. A part that is pressed into another
    /// one, for example, shows as a collision
    pub notes: Vec<String>,
}

impl Verified {
    /// Draws the design as PNG files
    ///
    /// - `pictures/overview.png` has all parts that print in one picture, up to twelve of them
    /// - `pictures/assembled.png` has the finished object, from six sides and cut open. The
    ///   [reference](crate::Part::reference) parts are in this one, and so on top of the overview
    /// - `pictures/plate-1.png` and so on have each plate on its bed
    /// - `pictures/parts/` has each part the way it prints, with its overhangs marked
    ///
    /// Parts have the colors of their filaments. The same design gives the same bytes. A picture
    /// that cannot be drawn is left out, with a note that says why. Only a spent
    /// [`Budget`](crate::Budget) stops them all
    pub fn pictures(&self) -> Result<Pictures> {
        self.pictures_on(&self.plates.clone()?)
    }

    /// Builds the self-contained, offline interactive 3D HTML viewer for a browser
    ///
    /// Parts have the colors of their filaments and can be switched between their assembled
    /// positions and their build plates. [Reference](crate::Part::reference) parts are marked as such and
    /// can be hidden together. It plays each motion that the design asks something of, and
    /// each [`AssemblyOrder`](crate::AssemblyOrder). The same design gives the same bytes
    pub fn viewer(&self) -> Result<File> {
        self.viewer_on(&self.plates.clone()?)
    }

    /// The interactive 3D viewer for another layout than the one that `verify` looked at
    pub(crate) fn viewer_on(&self, plates: &Plates) -> Result<File> {
        self.viewer_page(plates).map(File::spare)
    }

    /// The same for somebody who wants nothing but the viewer, so that it is no spare file
    pub(crate) fn viewer_page(&self, plates: &Plates) -> Result<File> {
        let bed = self.design().printer().bed();
        let bed =
            Bed::new(bed.width.in_mm(), bed.depth.in_mm()).map_err(refused_viewer("the bed"))?;
        let album = Album {
            title: self.design().name().as_str(),
            set: &self.set,
            first: self.set.first_color(),
            hanging: self.design().printer().max_overhang().in_degrees(),
        };
        let scene = self.set.scene();
        let mut spots = vec![None; self.set.printed_pieces().len()];
        for (i, laid) in plates.iter().enumerate() {
            for one in laid {
                spots[one.piece] = Some((i + 1, one.spot.map()));
            }
        }
        let parts = in_parallel(&scene.entries, |entry| {
            let piece = entry.piece();
            album.part(piece, &piece.lying, Affine::IDENTITY)
        });
        let mut viewer_parts = Vec::with_capacity(parts.len());
        for (i, (entry, part)) in scene.entries.iter().zip(parts).enumerate() {
            let part = ViewerPart::assembled(part?);
            viewer_parts.push(match entry {
                AssemblyPiece::Printed(piece) => {
                    let part = part.with_assembled(piece.assemble);
                    match spots[i] {
                        Some((plate, by)) => part.with_plate(plate, by),
                        None => part,
                    }
                }
                AssemblyPiece::Reference(_) => part.as_reference(),
            });
        }
        let html = Viewer::new(self.design().name().as_str(), viewer_parts)
            .with_bed(bed)
            .with_tracks(tracks_of(self.design().requirements(), &scene))
            .render()
            .map_err(refused_viewer(VIEWER))?;
        File::new(VIEWER, html.into_bytes())
    }

    /// The same for another layout than the one that `verify` looked at
    pub(crate) fn pictures_on(&self, plates: &Plates) -> Result<Pictures> {
        let bed = self.design().printer().bed();
        let bed = Bed::new(bed.width.in_mm(), bed.depth.in_mm()).map_err(refused("the bed"));
        let album = Album {
            title: self.design().name().as_str(),
            set: &self.set,
            first: self.set.first_color(),
            hanging: self.design().printer().max_overhang().in_degrees(),
        };
        let assembled = album.assembled();
        let single = in_parallel(&self.set.pieces, |p| album.single(p));

        let mut all = vec![("assembled".to_owned(), assembled.clone())];
        for (i, laid) in plates.iter().enumerate() {
            let sheet = bed.clone();
            let sheet = sheet.and_then(|bed| album.plate(i + 1, plates.iter().len(), laid, bed));
            all.push((format!("plate-{}", i + 1), sheet));
        }
        let parts = self.set.pieces.iter().zip(&single);
        all.extend(parts.map(|(p, sheet)| (format!("parts/{}", p.name), sheet.clone())));

        let mut out = Pictures {
            files: Vec::with_capacity(all.len() + 1),
            notes: Vec::new(),
        };
        let drawn = drawn(&all, |(name, sheet)| {
            let Drawing {
                picture, problems, ..
            } = sheet.clone()?.draw().map_err(refused(name.as_str()))?;
            Ok((picture.to_png(), problems))
        });
        for ((name, _), drawn) in all.iter().zip(drawn) {
            let path = format!("pictures/{name}.png");
            let drawn = drawn.map(|(bytes, problems)| {
                let said = problems.iter().map(|p| format!("{path}: {p}"));
                out.notes.extend(said);
                bytes
            });
            out.add(path, drawn)?;
        }
        let overview = out.overview(assembled, single, self.set.references.is_empty());
        out.add(OVERVIEW.into(), overview)?;
        Ok(out)
    }
}

impl Pictures {
    /// Adds a picture, or a note about why there is none. A run that was told to stop ends here
    fn add(&mut self, path: String, drawn: Result<Vec<u8>>) -> Result<()> {
        match drawn {
            Ok(bytes) => self.files.push(File::new(path, bytes)?.spare()),
            Err(e) if e.code == FaultCode::OverBudget => return Err(e),
            Err(e) => self.notes.push(format!("{path}: there is no picture. {e}")),
        }
        Ok(())
    }

    /// The bytes of the picture that shows everything. `single` has what prints, and `is_all` tells
    /// whether the finished object has nothing else
    fn overview(
        &mut self,
        assembled: Result<Sheet>,
        single: Vec<Result<Sheet>>,
        is_all: bool,
    ) -> Result<Vec<u8>> {
        let count = single.len();
        let last = self.files.last().filter(|f| f.path().starts_with(PARTS));
        if let (true, [_], Some(only)) = (is_all, &single[..], last) {
            // the picture of the only part has everything
            return Ok(only.bytes().to_vec());
        }
        let is_full = count <= FULL_ROWS;
        let width = if is_full { FULL_ROW } else { 2 * NARROWEST };
        let mut sheets = vec![assembled?.with_width(width)];
        let width = if is_full { FULL_ROW } else { NARROWEST };
        let parts = single.into_iter().take(MOST_IN_ROWS);
        for sheet in parts {
            sheets.push(sheet?.with_width(width));
        }
        let pictures = drawn(&sheets, |sheet| {
            let brief = sheet.clone().brief().draw();
            Ok(brief.map_err(refused(OVERVIEW))?.picture)
        });
        let pictures: Vec<Picture> = pictures.into_iter().collect::<Result<_>>()?;
        let mut pictures = pictures.into_iter();
        // one below the other, or two parts beside each other when they are half as wide
        let mut rows: Vec<Vec<Picture>> = vec![pictures.by_ref().take(1).collect()];
        let in_row = if is_full { 1 } else { 2 };
        while pictures.len() > 0 {
            rows.push(pictures.by_ref().take(in_row).collect());
        }
        let whole = stacked(&rows).ok_or_else(|| refused(OVERVIEW)(SheetError::TooLarge))?;
        if count > MOST_IN_ROWS {
            self.notes.push(format!(
                "{OVERVIEW}: it has only the first {MOST_IN_ROWS} of {count} parts. The others are \
                 in pictures/parts"
            ));
        }
        Ok(whole.to_png())
    }
}

/// Does the work for each item, a few at a time. Each answer is in the place of its item
fn drawn<'a, T: Sync, R: Send>(
    items: &'a [T],
    work: impl Fn(&'a T) -> Result<R> + Sync,
) -> Vec<Result<R>> {
    let mut out = Vec::with_capacity(items.len());
    for some in items.chunks(AT_ONCE) {
        out.extend(in_parallel(some, &work));
    }
    out
}

/// What every picture of a design needs
struct Album<'a> {
    title: &'a str,
    set: &'a PieceSet,
    /// The color of the filament in slot 1, which OrcaSlicer takes where nobody chose one
    first: Option<Color>,
    /// From how many degrees to upright on a face shows as hanging, which is what the check counts
    hanging: f64,
}

impl Album<'_> {
    fn assembled(&self) -> Result<Sheet> {
        let all: Vec<&Piece> = self.set.finished().collect();
        let parts = in_parallel(&all, |p| self.part(p, &p.placed, Affine::IDENTITY));
        let parts = parts.into_iter().collect::<Result<_>>()?;
        Ok(Sheet::new(&format!("{}, assembled", self.title), parts))
    }

    fn single(&self, p: &Piece) -> Result<Sheet> {
        let title = format!("{}, the way it prints", p.name);
        Ok(Sheet::new(&title, vec![self.on_bed(p, Affine::IDENTITY)?]))
    }

    fn plate(&self, number: usize, count: usize, laid: &[Laid], bed: Bed) -> Result<Sheet> {
        let part = |l: &Laid| self.on_bed(&self.set.pieces[l.piece], l.spot.map());
        let parts = laid.iter().map(part).collect::<Result<_>>()?;
        let title = format!("{}, plate {number} of {count}", self.title);
        Ok(Sheet::new(&title, parts)
            .with_views(vec![View::Top, View::Corner])
            .on_bed(bed))
    }

    /// The piece the way it prints, with the overhangs that the check counts
    fn on_bed(&self, p: &Piece, by: Affine) -> Result<Part> {
        let part = self.part(p, &p.lying, by)?;
        let part = match &p.before {
            None => part.with_overhangs(self.hanging),
            Some(before) => {
                let whole = Mesh::of_solid_at(&before.lying, by).map_err(undrawn(p))?;
                part.with_overhangs_of(self.hanging, &whole)
            }
        };
        part.map_err(refused(format!("part {}", p.name)))
    }

    fn part(&self, p: &Piece, solid: &kernel::Solid, by: Affine) -> Result<Part> {
        let mesh = Mesh::of_solid_at(solid, by).and_then(|m| Part::new(p.name.as_str(), m));
        let part = mesh.map_err(undrawn(p))?;
        Ok(self.in_colors(part, &p.colors))
    }

    /// The part with a color for every triangle. Those without one look like the filament in slot 1
    ///
    /// A part keeps the color that its picture gives it when nobody chose a filament for it or for
    /// slot 1
    fn in_colors(&self, part: Part, colors: &Colors) -> Part {
        let shown = |c: Option<Color>| c.or(self.first).unwrap_or(PLAIN_COLOR).into();
        match colors {
            Colors::One(None) if self.first.is_none() => part,
            Colors::Each(each) if self.first.is_none() && each.iter().all(Option::is_none) => part,
            Colors::One(one) => part.with_color(shown(*one)),
            Colors::Each(each) => {
                // the name beside the picture has the color of the first triangle
                let mut out = part.with_color(shown(each[0]));
                let mut from = 0;
                for same in each.chunk_by(|a, b| a == b) {
                    out = out.with_face_color(from, same.len(), shown(same[0]));
                    from += same.len();
                }
                out
            }
        }
    }
}

/// Why there is no picture of something
fn refused(subject: impl Into<String>) -> impl FnOnce(SheetError) -> Fault {
    let subject = subject.into();
    move |e| {
        if let SheetError::OverBudget(limit) = e {
            let over = ShapeErrorKind::OverBudget(limit).into();
            return Fault::of_shape("pictures", over).about(subject);
        }
        let code = match e {
            SheetError::BadBed => FaultCode::OutOfRange,
            SheetError::TooManyTriangles
            | SheetError::TooManyViewerTriangles
            | SheetError::TooLarge => FaultCode::TooLarge,
            _ => FaultCode::BadOptions,
        };
        Fault::new(code, subject, format!("its picture cannot be drawn: {e}"))
    }
}

/// Why there is no interactive 3D viewer of something
fn refused_viewer(subject: impl Into<String>) -> impl FnOnce(SheetError) -> Fault {
    let subject = subject.into();
    move |e| {
        if let SheetError::OverBudget(limit) = e {
            let over = ShapeErrorKind::OverBudget(limit).into();
            return Fault::of_shape("viewer", over).about(subject);
        }
        let code = match e {
            SheetError::BadBed => FaultCode::OutOfRange,
            SheetError::TooManyTriangles
            | SheetError::TooManyViewerTriangles
            | SheetError::TooLarge => FaultCode::TooLarge,
            _ => FaultCode::BadOptions,
        };
        Fault::new(code, subject, format!("its viewer cannot be built: {e}"))
    }
}

/// Why there is no picture of a part
fn undrawn(p: &Piece) -> impl FnOnce(MeshError) -> Fault {
    let subject = format!("part {}", p.name);
    move |e| {
        let (code, place) = match e {
            MeshError::Empty => (FaultCode::NothingLeft, None),
            MeshError::OutOfReach { .. } => (FaultCode::OutOfReach, None),
            MeshError::TooMany => (FaultCode::TooLarge, None),
            MeshError::Flat | MeshError::MissingPoint { .. } => (FaultCode::Degenerate, None),
            MeshError::Open { place, .. } | MeshError::InsideOut { place } => {
                (FaultCode::OpenSurface, Some(place))
            }
        };
        let fault = Fault::new(code, subject, format!("its picture cannot be drawn: {e}"));
        match place {
            Some(place) => fault.at(FaultPlace::Space(place.into())),
            None => fault,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Pictures {
        Pictures {
            files: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_picture_that_cannot_be_drawn_is_a_note_and_a_spent_budget_ends_the_run() {
        let mut all = none();
        let fault = |code| Err(Fault::new(code, "part lid", "too much"));
        let path = || "pictures/parts/lid.png".to_owned();
        all.add(path(), fault(FaultCode::TooLarge)).unwrap();
        assert_eq!(all.files, []);
        let said = "pictures/parts/lid.png: there is no picture. part lid: too much [too_large]";
        assert_eq!(all.notes, [said]);
        let spent = all.add(path(), fault(FaultCode::OverBudget)).unwrap_err();
        assert_eq!(spent.code, FaultCode::OverBudget);
    }

    #[test]
    fn the_overview_of_one_part_is_never_the_picture_of_something_else() {
        let mut all = none();
        let plate = File::new("pictures/plate-1.png", vec![1]).unwrap();
        all.files.push(plate);
        let fault = Fault::new(FaultCode::TooLarge, "part lid", "too much");
        let made = all.overview(Err(fault.clone()), vec![Err(fault.clone())], true);
        assert_eq!(made.unwrap_err(), fault);
        all.files
            .push(File::new("pictures/parts/lid.png", vec![2]).unwrap());
        assert_eq!(
            all.overview(Err(fault.clone()), vec![Err(fault.clone())], true)
                .unwrap(),
            [2]
        );
        // a bought part beside it is not in that picture
        let made = all.overview(Err(fault.clone()), vec![Err(fault.clone())], false);
        assert_eq!(made.unwrap_err(), fault);
    }
}
