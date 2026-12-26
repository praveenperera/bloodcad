//! Files for slicers

mod diff;
mod files_in;
mod report;
mod step;

pub use diff::{Change, DesignDelta, PartDelta, ReportFile, diff_reports};
pub use files_in::FilesIn;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use feruscad_kernel::{Affine, check_budget};

use crate::checks::check_layout;
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::part::Body;
use crate::pictures::Pictures;
use crate::piece::{Bought, Piece, PieceSet};
use crate::plates::{Laid, Order, Plates, Spot};
use crate::print::{self, Extras, File, Leftovers, Lock, Mesh, PartId, Pose, Project, Saved};
use crate::printer::Bed;
use crate::report::{Report, Subject, Verdict};
use crate::text::tidy;
use crate::verify::Verified;

/// An export whose files are all made, for a folder that they may go into
///
/// Whoever has several of these knows that none of them is refused, so the files of all go out or none do. Only a disk that
/// fails can still get in between. No other export can write into the folder as long as this is there
#[must_use = "nothing is written yet"]
pub struct ReadyExport {
    lock: Lock<'static>,
    folder: PathBuf,
    files: Vec<File>,
    leftovers: Leftovers,
    notes: Vec<String>,
    delta: Option<DesignDelta>,
}

impl ReadyExport {
    /// The files as they will be, for somebody who looks at them first
    pub fn files(&self) -> &[File] {
        &self.files
    }

    /// What this changes in the size of the design, as in [`Export::delta`]
    pub fn delta(&self) -> Option<&DesignDelta> {
        self.delta.as_ref()
    }

    /// Writes the files, as [`Verified::export`] does
    pub fn write(self) -> Result<Export> {
        let Self {
            lock,
            folder,
            files,
            leftovers,
            mut notes,
            delta,
        } = self;
        let mut paths: Vec<String> = files.iter().map(|f| f.path().into()).collect();
        let saved = lock.save(&files, leftovers)?;
        paths.retain(|path| !saved.skipped.iter().any(|s| s.path == *path));
        let skipped = saved.skipped.iter();
        notes.extend(skipped.map(|s| format!("{}: it was not written, as {}", s.path, s.reason)));
        Ok(Export {
            files: paths.iter().map(|path| folder.join(path)).collect(),
            saved,
            notes,
            delta,
        })
    }
}

/// What an export did with the files of a folder
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Export {
    /// All files of the design, in the order they were made
    pub files: Vec<PathBuf>,
    /// Which of them are new, and what else is in the folder, with paths inside of it
    pub saved: Saved,
    /// What the pictures show that somebody should look at, as in [`Pictures::notes`], and which
    /// pictures or viewer files were not written. Also why there is no [`delta`](Self::delta) where the
    /// report of the export before cannot be read
    pub notes: Vec<String>,
    /// How the parts, their sizes and the volume differ from the export that was in the folder. None
    /// where it had no report
    ///
    /// It is not in `report.json`, as the same design gives the same bytes whatever was there before
    pub delta: Option<DesignDelta>,
}

impl PieceSet {
    /// Refuses to go on while a part is missing, as files would lack it too
    fn check_whole(&self) -> Result<()> {
        let is_missing = |a: &&crate::report::Answer| {
            a.subject == Subject::Pieces && a.verdict != Verdict::Holds
        };
        if let Some(missing) = self.answers.iter().find(is_missing) {
            let reason = format!(
                "a part is missing, and files without it would not be this design: {}",
                missing.text
            );
            return Err(Fault::new(FaultCode::NotVerified, missing.id(), reason));
        }
        Ok(())
    }

    /// Lays the pieces on plates. Refused while one is missing
    pub(crate) fn plates(&self, bed: Bed, before: &Order) -> Result<Plates> {
        self.check_whole()?;
        Plates::of(&self.pieces, bed, before)
    }
}

/// Compares the report among new files with the one that is in the folder
fn delta_to(folder: &Path, files: &[File]) -> Result<Option<DesignDelta>> {
    let new = files.iter().find(|file| file.path() == report::PATH);
    let (Some(new), Some(old)) = (new, ReportFile::in_folder(folder)?) else {
        return Ok(None);
    };
    let new = ReportFile::parse(new.bytes())?;
    Ok(Some(diff_reports(&old, &new)))
}

/// Checks the folder before comparing its report with the one about to be written.
fn checked_delta(
    lock: &Lock<'_>,
    files: &[File],
    leftovers: Leftovers,
    notes: &mut Vec<String>,
    compare: impl FnOnce() -> Result<Option<DesignDelta>>,
) -> Result<Option<DesignDelta>> {
    lock.check(files, leftovers)?;
    let delta = match compare() {
        Ok(delta) => delta,
        Err(e) => {
            notes.push(format!(
                "report.json: nobody can tell what changed since the last export. {e}"
            ));
            None
        }
    };
    Ok(delta)
}

impl Verified {
    /// Writes 3MF files, an STL file for each body, and the report with the digest into a folder
    ///
    /// - `<design>.3mf` has all plates, for OrcaSlicer
    /// - `plate-1.3mf` and so on have one plate each, for any slicer
    /// - `assembly.3mf` has the finished object, to look at
    /// - `parts/` has the bodies the way they print, and `assembled/` where they go in the finished
    ///   object. A [reference](crate::Part::reference) part is only in `assembled/` and `assembly.3mf`
    /// - `parts.json` says which file is which part and where it goes, `report.json` what the
    ///   checks found, and `part-order.json` which parts the folder ever had
    /// - `pictures/` has what [`pictures`](Self::pictures) draws
    /// - `viewer.html` has the self-contained offline interactive 3D viewer from
    ///   [`viewer`](Self::viewer)
    ///
    /// Neither a picture nor `viewer.html` stands in the way of the other files. One that cannot be
    /// built or written is in [`Export::notes`], and one that somebody changed stays.
    ///
    /// All files are made before the first one is written, so a refusal changes none. The parts
    /// stay on the plates of the files that this replaces, and new ones follow at the end, since
    /// OrcaSlicer knows a part by its place in the list. Another order is refused with
    /// [`FaultCode::OrderChanged`], and a file that somebody changed with [`FaultCode::NotOurs`].
    /// Files that this design no longer has stay
    pub fn export(&self, folder: &Path) -> Result<Export> {
        self.ready_export(folder, Leftovers::Keep)?.write()
    }

    /// The same as the first export of a folder: the parts go on any plates, in any order, and
    /// files of parts that are gone are taken away
    ///
    /// One of those that somebody changed stays, since it may be work, and [`Saved::leftover`] names
    /// it. It belongs to the layout before: the numbers of parts in it no longer fit the new order,
    /// so do not reload parts of this export into it
    ///
    /// Only for a folder whose files no OrcaSlicer project uses
    ///
    /// When it is cut off, files of two designs can be there, and [`Self::export`] refuses the folder
    /// with [`FaultCode::OrderChanged`] until this has come to its end
    pub fn export_anew(&self, folder: &Path) -> Result<Export> {
        self.ready_export(folder, Leftovers::Remove)?.write()
    }

    /// Makes all files of an export and looks whether the folder takes them, without writing any
    ///
    /// This is for designs that belong together, such as the sizes of one product: make all of them ready, and write them
    /// then. [`Leftovers::Keep`] is what [`export`](Self::export) does, and [`Leftovers::Remove`] what
    /// [`export_anew`](Self::export_anew) does. The folder is made if it is not there
    pub fn ready_export(&self, folder: &Path, leftovers: Leftovers) -> Result<ReadyExport> {
        self.ready_drawn(folder, leftovers, Self::pictures_on)
    }

    /// Makes `viewer.html` and `report.json` alone, for a look at a design while it still changes
    ///
    /// The design is verified all the same, and what takes long after that is left out: files for a slicer, STL files, pictures and
    /// the search for thin walls. The parts lie on the plates of a first export, whatever `part-order.json` says, and that file is
    /// neither read nor written. The report says that it is of a preview, so [`Design::files_in`](crate::Design::files_in) takes no
    /// older files in the folder for those of this design. The next [`export`](Self::export) goes on from the one before the preview
    pub fn ready_preview(&self, folder: &Path) -> Result<ReadyExport> {
        let lock = Lock::of(folder)?;
        let plates = self.plates.clone()?;
        let report = report::preview(self, self.report(), &self.project(&plates)?)?;
        let files = vec![self.viewer_page(&plates)?, report];
        lock.check(&files, Leftovers::Keep)?;
        Ok(ReadyExport {
            lock,
            folder: folder.into(),
            files,
            leftovers: Leftovers::Keep,
            notes: Vec::new(),
        })
    }

    /// An export that is ready, with the pictures that `draw` gives for its layout
    pub(crate) fn ready_drawn(
        &self,
        folder: &Path,
        leftovers: Leftovers,
        draw: impl FnOnce(&Self, &Plates) -> Result<Pictures>,
    ) -> Result<ReadyExport> {
        // the order of the parts is read while nobody else can write there, so it is still true for
        // the last file
        let lock = Lock::of(folder)?;
        let before = match leftovers {
            Leftovers::Keep => Order::read(folder)?,
            Leftovers::Remove => Order::default(),
        };
        let (plates, report) = if before.is_empty() {
            (self.plates.clone()?, Cow::Borrowed(self.report()))
        } else {
            let bed = self.design().printer().bed();
            let plates = self.set.plates(bed, &before)?;
            let report = self.report_on(plates.iter())?;
            (plates, Cow::Owned(report))
        };
        let order = before.followed_by(Order::of(&plates, &self.set.pieces), folder)?;
        let mut files = self.files_on(&plates, &order, &report)?;
        let Pictures {
            files: pictures,
            mut notes,
        } = draw(self, &plates)?;
        files.extend(pictures);
        match self.viewer_on(&plates) {
            Ok(viewer) => files.push(viewer),
            Err(e) if e.code == FaultCode::OverBudget => return Err(e),
            Err(e) => notes.push(format!("viewer.html: there is no viewer. {e}")),
        }
        let delta = checked_delta(&lock, &files, leftovers, &mut notes, || {
            delta_to(folder, &files)
        })?;
        Ok(ReadyExport {
            lock,
            folder: folder.into(),
            files,
            leftovers,
            notes,
            delta,
        })
    }

    /// The files of the first export of a folder, without writing them. The same design gives the
    /// same bytes
    pub fn files(&self) -> Result<Vec<File>> {
        let plates = self.plates.clone()?;
        let order = Order::of(&plates, &self.set.pieces);
        let mut files = self.files_on(&plates, &order, self.report())?;
        files.extend(self.pictures_on(&plates)?.files);
        match self.viewer_on(&plates) {
            Ok(viewer) => files.push(viewer),
            Err(e) if e.code == FaultCode::OverBudget => return Err(e),
            Err(_) => {}
        }
        Ok(files)
    }

    /// The report about another layout than the one that `verify` looked at. Refused when something
    /// is wrong with it
    fn report_on<'l>(&self, plates: impl ExactSizeIterator<Item = &'l [Laid]>) -> Result<Report> {
        let found = check_layout(&self.set.filed(), plates, self.design().printer().bed());
        let report = self.report().with_layout(found);
        let open: Vec<String> = report.open().map(ToString::to_string).collect();
        if open.is_empty() {
            return Ok(report);
        }
        // what nobody could measure in time says nothing about the layout
        check_budget().step("export")?;
        let reason = format!(
            "the parts lie in the order of the files in the folder, and that layout is not good: {}",
            open.join("; ")
        );
        let fault = Fault::new(FaultCode::NotVerified, "design", reason);
        Err(fault.hint("export anew, which lays them out as for the first export"))
    }

    fn files_on(&self, plates: &Plates, order: &Order, report: &Report) -> Result<Vec<File>> {
        let project = self.project(plates)?;
        let mut files = project.threemf_files()?;
        let counts = report::counts(self.design().parts());
        files.extend(project.parts_files_with_printed_count(counts.printed)?);
        files.push(order.file()?);
        // it lists all others, so it comes last. Pictures follow it, since one that is not written
        // would make it wrong
        files.push(report::file(self, report, &project, &files, counts)?);
        Ok(files)
    }

    fn project(&self, plates: &Plates) -> Result<Project> {
        let part = |l: &Laid| self.set.pieces[l.piece].part(l.spot);
        let plates = plates.iter().enumerate().map(|(i, on_it)| {
            let parts = on_it.iter().map(part).collect::<Result<_>>()?;
            print::Plate::of_parts(i + 1, parts)
        });
        let bed = self.design().printer().bed();
        let bed = print::Bed::new(bed.width.in_mm(), bed.depth.in_mm())?;
        let id = PartId::from(self.design().name());
        let bought = self.set.references.iter().map(Bought::for_file);
        let project = Project::new(id, bed, plates.collect::<Result<_>>()?)?;
        let overlaps = self.overlaps.iter().map(|own| {
            let [one, two] = &own.parts;
            print::Overlap::new([one.into(), two.into()], tidy(own.most.in_mm()))
        });
        project
            .with_references(bought.collect::<Result<_>>()?)?
            .with_overlaps(overlaps.collect::<Result<_>>()?)
    }
}

impl Piece {
    /// The piece for files, at its place on a plate
    fn part(&self, spot: Spot) -> Result<print::Part> {
        let bodies = self.bodies.iter().map(|b| self.body_for_file(b));
        self.part_for_file(bodies.collect::<Result<_>>()?, spot)
    }

    /// One of its bodies as triangles in single precision
    pub(crate) fn body_for_file(&self, b: &Body) -> Result<print::Body> {
        // how many pieces each of several bodies has is not known, so the file of one leaves it out
        let pieces = match &self.bodies[..] {
            [_] => self.options.pieces.try_into().ok(),
            _ => None,
        };
        let solid = b.solid().kernel();
        let made = match b.by_filament() {
            Some(sorted) => print::Body::painted(b.name().into(), solid, &sorted, pieces),
            None => Mesh::of(solid).map(|mesh| {
                let material = b.filament().map(Into::into);
                print::Body::new(b.name().into(), mesh, material, pieces)
            }),
        };
        made.map_err(|e| self.not_in_file(b, e))
    }

    /// Why no file can hold one of its bodies
    fn not_in_file(&self, b: &Body, e: Fault) -> Fault {
        if e.code == FaultCode::OverBudget {
            return e;
        }
        let reason = format!(
            "in a file, {}. A wall or gap may be too thin, or two surfaces touch along an edge",
            e.reason
        );
        let subject = format!("part {}, body {}", self.name, b.name());
        Fault::new(e.code, subject, reason)
    }

    /// Its bodies as one part of a project
    pub(crate) fn part_for_file(
        &self,
        bodies: Vec<print::Body>,
        spot: Spot,
    ) -> Result<print::Part> {
        let pose = |m: Affine| Pose::of(m).map_err(|e| e.about(format!("part {}", self.name)));
        print::Part::new(
            PartId::from(&self.name),
            bodies,
            pose(spot.map())?,
            pose(self.assemble)?,
            Extras::new(self.options.supports, self.options.brim)?,
        )
    }
}

impl Bought {
    /// The part for files, where it goes in the finished object
    fn for_file(&self) -> Result<print::Reference> {
        let Self { piece, color } = self;
        let mesh = |b: &Body| {
            let mesh = Mesh::of(b.solid().kernel()).map_err(|e| piece.not_in_file(b, e))?;
            Ok((b.name().into(), mesh))
        };
        let meshes = piece.bodies.iter().map(mesh).collect::<Result<_>>()?;
        print::Reference::new(PartId::from(&piece.name), meshes, *color)
    }
}

#[cfg(test)]
mod tests;
