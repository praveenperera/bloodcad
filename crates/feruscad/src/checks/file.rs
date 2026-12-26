//! A part as it goes into the files, looked at with code that shares nothing with the kernel

use std::sync::Arc;

use feruscad_check::{
    self as check, InsideOut, Limits, NamedMesh, Pairs, Point, overlapping, read_bytes,
};
use feruscad_kernel::{
    Limit, Mesh as Triangles, PlaceOrder, ShapeError, Solid, V3, outside_budget, v3,
};
use feruscad_units::Volume;

use super::{Outcome, count, unclear, unless_limited};
use crate::fault::FaultCode;
use crate::name::Name;
use crate::part::Body;
use crate::piece::Piece;
use crate::plates::Spot;
use crate::print::{self, Pose};
use crate::report::{Answer, Basis, Detail, Limits as Allowed, Subject};
use crate::text::point_text;

/// Every piece of a set as files hold it, in the order of the set. So the number of a piece on a plate
/// always finds one here
pub(crate) struct FiledSet<'a> {
    assembly: Vec<Filed<'a>>,
    printed: usize,
}

impl<'a> FiledSet<'a> {
    pub(super) fn new(
        printed: Vec<Filed<'a>>,
        references: impl IntoIterator<Item = Filed<'a>>,
    ) -> Self {
        let mut assembly = printed;
        let printed = assembly.len();
        assembly.extend(references);
        Self { assembly, printed }
    }

    pub(super) fn printed(&self) -> &[Filed<'a>] {
        &self.assembly[..self.printed]
    }

    pub(super) fn assembly(&self) -> &[Filed<'a>] {
        &self.assembly
    }
}

/// A piece with its points in single precision, as files have them
pub(crate) struct Filed<'a> {
    pub(super) piece: &'a Piece,
    /// The way it prints
    pub(super) lying: Arc<Solid>,
    /// Where it goes in the finished object
    pub(super) placed: Arc<Solid>,
}

impl<'a> Filed<'a> {
    fn unrounded(piece: &'a Piece) -> Self {
        Self {
            lying: piece.lying.clone(),
            placed: piece.placed.clone(),
            piece,
        }
    }

    fn rounded(piece: &'a Piece) -> Result<Self, ShapeError> {
        // points that became one take the triangle between them along
        let made = piece.lying.joined_in_file(PlaceOrder::Used);
        let lying = Triangles::new(made.points, made.triangles)?.to_solid()?;
        // a turn and a move change nothing about the shape, so what was just proven about it still
        // holds. The files have the numbers of the pose, and what no pose is never gets there
        let to_place = Pose::of(piece.assemble).map_or(piece.assemble, Pose::map);
        Ok(Self {
            placed: Arc::new(lying.moved(to_place)?),
            lying: Arc::new(lying),
            piece,
        })
    }

    /// The piece as files have it, or as it was made when it cannot be in one. A check of the file
    /// has told that then
    pub(crate) fn of(piece: &'a Piece) -> Self {
        Self::rounded(piece).unwrap_or_else(|_| Self::unrounded(piece))
    }

    /// The same, with the answers about its file. Fails only when the budget is used up
    pub(super) fn checked(piece: &'a Piece, answers: &mut Vec<Answer>) -> Result<Self, Limit> {
        let (mut bodies, mut meshes) = (Vec::new(), Vec::new());
        for b in &piece.bodies {
            let of = OfFile::new(piece, b);
            let Some((printed, mesh)) = check_body(piece, b, of, answers)? else {
                // no file can hold the part, so there is nothing rounded to look at
                return Ok(Self::unrounded(piece));
            };
            bodies.push(printed);
            meshes.push(mesh);
        }
        let filed = match (unless_limited(Self::rounded(piece))?, &piece.bodies[..]) {
            (Ok(filed), _) => filed,
            (Err(e), [only]) => {
                OfFile::new(piece, only).refute(no_solid(&e), answers);
                Self::unrounded(piece)
            }
            // each body has a file of its own and has answered for it above, so they may meet where all
            // of them in one give no solid. A gap to another part is then off by the rounding of its
            // points
            (Err(_), _) => Self::unrounded(piece),
        };
        check_overlap(piece, bodies, &sharing_bodies(&meshes)?, answers)?;
        Ok(filed)
    }

    /// The same for a part that nobody prints, whose bodies may be in each other. No slicer has to tell
    /// them apart
    pub(super) fn checked_reference(
        piece: &'a Piece,
        answers: &mut Vec<Answer>,
    ) -> Result<Self, Limit> {
        for b in &piece.bodies {
            if check_body(piece, b, OfFile::of_reference(piece, b), answers)?.is_none() {
                return Ok(Self::unrounded(piece));
            }
        }
        match (unless_limited(Self::rounded(piece))?, &piece.bodies[..]) {
            (Ok(filed), _) => Ok(filed),
            (Err(e), [only]) => {
                OfFile::of_reference(piece, only).refute(no_solid(&e), answers);
                Ok(Self::unrounded(piece))
            }
            // each body has answered for its own file
            (Err(_), _) => Ok(Self::unrounded(piece)),
        }
    }
}

fn no_solid(e: &ShapeError) -> String {
    format!("in a file, its rounded points give no solid: {e}. A wall or gap may be too thin")
}

/// What an answer about a file is about: a part, or one of its bodies
#[derive(Clone, Copy)]
pub(super) struct OfFile<'a> {
    part: &'a Name,
    /// A part of one body needs no name for it
    body: Option<&'a Name>,
    /// How the part lies in the coordinates of the answer
    lies: &'static str,
}

impl<'a> OfFile<'a> {
    pub(super) fn new(piece: &'a Piece, body: &'a Body) -> Self {
        Self {
            body: (piece.bodies.len() > 1).then(|| body.name()),
            ..Self::whole(piece)
        }
    }

    fn whole(piece: &'a Piece) -> Self {
        Self {
            part: &piece.name,
            body: None,
            lies: "as it prints",
        }
    }

    /// The same for a part that nobody prints, whose file has it where it goes
    fn of_reference(piece: &'a Piece, body: &'a Body) -> Self {
        Self {
            lies: "in the finished object",
            ..Self::new(piece, body)
        }
    }

    /// Says which body it is about, if there are several
    fn told(self, answer: Answer) -> Answer {
        let Some(body) = self.body else {
            return answer;
        };
        Answer {
            detail: Some(Detail::Body(body.clone())),
            text: format!("body \"{body}\": {}", answer.text),
            ..answer
        }
    }

    fn answer(self, outcome: Outcome, subject: Subject, text: String) -> Answer {
        self.told(outcome.answer(Basis::Exhaustive, subject, &[self.part], text))
    }

    fn unclear(self, subject: Subject, text: String) -> Answer {
        self.told(unclear(subject, &[self.part], text))
    }

    /// Says that its file has no sound surface, also where one of the two proofs found nothing wrong
    /// with it. The report makes one answer of both, as they are about the same question
    fn refute(self, why: String, answers: &mut Vec<Answer>) {
        answers.push(self.answer(Outcome::Failed, Subject::Closed, why));
    }
}

/// Whether the triangles of a body are a sound surface in its file, which two proofs have to say that
/// share no code. None when no file can hold them, or nobody can read it back
fn check_body(
    piece: &Piece,
    b: &Body,
    of: OfFile<'_>,
    answers: &mut Vec<Answer>,
) -> Result<Option<(print::Body, NamedMesh)>, Limit> {
    let printed = match unless_limited(piece.body_for_file(b))? {
        Ok(printed) => printed,
        Err(e) => {
            answers.push(of.answer(Outcome::Failed, Subject::Closed, e.reason.clone()));
            return Ok(None);
        }
    };
    // the kernel proves a part of one body with all of its points. The whole of several says nothing
    // about a place where two of them meet, as it has no surface there
    if piece.bodies.len() > 1 {
        let places: Vec<[V3; 3]> = printed.mesh().places().collect();
        let made = Triangles::from_places(&places).and_then(Triangles::to_solid);
        if let Err(e) = unless_limited(made)? {
            of.refute(no_solid(&e), answers);
        }
    }
    let read = judged(&printed.mesh().to_stl(), of, answers)?;
    Ok(read.map(|mesh| (printed, mesh)))
}

/// What code that shares nothing with the kernel says about the triangles of a body in its STL file.
/// Returns them as it reads them, or none when it cannot
///
/// `feruscad-check` has parallel steps of its own and knows nothing of budgets, so all of its work
/// goes outside of the one of this thread
pub(super) fn judged(
    file: &[u8],
    of: OfFile<'_>,
    answers: &mut Vec<Answer>,
) -> Result<Option<NamedMesh>, Limit> {
    let found = outside_budget(|| {
        let mut read = read_bytes(file, "body.stl", &Limits::USUAL)
            .map_err(|e| format!("its triangles cannot be read back: {e}"))?;
        match (read.pop(), read.len()) {
            (Some(only), 0) => Ok((only.mesh.report(), only)),
            (_, more) => Err(format!("its file reads back as {} bodies", more + 1)),
        }
    })?;
    let (found, mesh) = match found {
        Ok(found) => found,
        Err(why) => {
            answers.push(of.answer(Outcome::Failed, Subject::Closed, why));
            return Ok(None);
        }
    };
    // taken apart without `..`, so that nothing new that the report tells can be forgotten here
    let check::Report {
        edges,
        flat,
        crossing,
        folded,
        skins,
        inside_out,
        shared,
        pieces,
        triangles: _,
        bounds: _,
        parts: _,
        hollows: _,
        euler: _,
        sum: _,
    } = &found;
    answers.push(closed([edges, flat], inside_out, of));
    answers.push(crossed([crossing, skins], folded, of));
    answers.extend(sharing(shared, *pieces, of));
    Ok(Some(mesh))
}

/// The numbers of two bodies of one part that share material in their files, for each such pair. This
/// too has nothing from the kernel
pub(super) fn sharing_bodies(meshes: &[NamedMesh]) -> Result<Vec<(usize, usize)>, Limit> {
    if meshes.len() < 2 {
        return Ok(Vec::new());
    }
    outside_budget(|| overlapping(meshes))
}

pub(super) fn closed(
    [edges, flat]: [&check::Answer<u64>; 2],
    inside_out: &check::Answer<InsideOut>,
    of: OfFile<'_>,
) -> Answer {
    let (open, flat) = (known(edges, |&n| n), known(flat, |&n| n));
    // what was found is wrong, also when nobody looked at the rest. Which side is out cannot be told
    // of an open surface
    let sum = open.unwrap_or(0) + flat.unwrap_or(0);
    let inside_out = known(inside_out, |&what| Some(what));
    if sum == 0 && (open.is_err() || flat.is_err() || inside_out.is_err()) {
        let text = "not all of its edges could be checked".into();
        return of.unclear(Subject::Closed, text);
    }
    let inside_out = inside_out.unwrap_or_default();
    let (outcome, what) = match (sum, inside_out) {
        (0, None) => (Outcome::Passed, ""),
        (0, Some(InsideOut::Whole)) => {
            (Outcome::Failed, ". Its material is outside of its surface")
        }
        (0, Some(InsideOut::Pieces(_))) => (
            Outcome::Failed,
            ". The material of a piece is outside of its surface",
        ),
        _ => (Outcome::Failed, ""),
    };
    let text = format!("open edges and flat triangles in the file{what}");
    Answer {
        measured: Some(count(sum as usize)),
        limits: Some(Allowed::AtMost(count(0))),
        ..of.answer(outcome, Subject::Closed, text)
    }
}

pub(super) fn crossed(
    [crossing, skins]: [&check::Answer<Pairs>; 2],
    folded: &check::Answer<u64>,
    of: OfFile<'_>,
) -> Answer {
    let pairs = |p: &Pairs| p.count;
    let numbers = (
        known(crossing, pairs),
        known(folded, |&n| n),
        known(skins, pairs),
    );
    // what was found is wrong, also when nobody looked at the rest
    let sum = match numbers {
        (Ok(a), Ok(b), Ok(c)) => Ok(a + b + c),
        (a, b, c) => {
            let sum = a.unwrap_or(0) + b.unwrap_or(0) + c.unwrap_or(0);
            let why = a.err().or(b.err()).or(c.err());
            why.filter(|_| sum == 0).map_or(Ok(sum), Err)
        }
    };
    let sum = match sum {
        Ok(sum) => sum,
        Err(why) => {
            let text = format!("its triangles were not all compared, as {why}");
            return of.unclear(Subject::Crossing, text);
        }
    };
    let at = |a: &check::Answer<Pairs>| a.found().map(|p| place(p.at));
    let mut text =
        String::from("pairs of triangles that pass through each other or lie folded together");
    if let Some(at) = at(crossing) {
        text += &format!(", as at {} {}", point_text(at), of.lies);
    }
    if let Some(at) = at(skins) {
        text += &format!(
            ". A wall has no thickness at {} {}",
            point_text(at),
            of.lies
        );
    }
    let outcome = if sum == 0 {
        Outcome::Passed
    } else {
        Outcome::Failed
    };
    Answer {
        measured: Some(count(sum as usize)),
        limits: Some(Allowed::AtMost(count(0))),
        place: at(crossing).or(at(skins)).map(Into::into),
        ..of.answer(outcome, Subject::Crossing, text)
    }
}

/// Whether two bodies in the file of one share material, which triangles that only touch or lie apart
/// do not show. None for a single piece, which has nothing to share with
pub(super) fn sharing(
    shared: &check::Answer<Point>,
    pieces: usize,
    of: OfFile<'_>,
) -> Option<Answer> {
    match known(shared, |&at| Some(place(at))) {
        Ok(None) => (pieces > 1).then(|| {
            let text = "no two pieces share material in the file".into();
            of.answer(Outcome::Passed, Subject::Overlap, text)
        }),
        Ok(Some(at)) => {
            let text = format!(
                "two pieces share material in the file, as at {} {}",
                point_text(at),
                of.lies
            );
            Some(Answer {
                place: Some(at.into()),
                ..of.answer(Outcome::Failed, Subject::Overlap, text)
            })
        }
        Err(why) => {
            let text = format!("nobody knows whether two pieces share material, as {why}");
            Some(of.unclear(Subject::Overlap, text))
        }
    }
}

/// How much was found, or why nobody looked
fn known<F, T: Default>(
    a: &check::Answer<F>,
    what: impl Fn(&F) -> T,
) -> Result<T, check::Unchecked> {
    match a {
        check::Answer::Passed => Ok(T::default()),
        check::Answer::Found(f) => Ok(what(f)),
        check::Answer::NotChecked(why) => Err(*why),
    }
}

fn place(p: Point) -> V3 {
    v3(p.x, p.y, p.z)
}

/// Whether the bodies go together into one part, which is where a slicer sees them all. `sharing` has
/// the pairs that share material, by the other proof
fn check_overlap(
    piece: &Piece,
    bodies: Vec<print::Body>,
    sharing: &[(usize, usize)],
    answers: &mut Vec<Answer>,
) -> Result<(), Limit> {
    let parts = [&piece.name];
    let several = bodies.len() > 1;
    for &(i, j) in sharing {
        let [one, other] = [i, j].map(|k| piece.bodies[k].name());
        let text = format!(
            "bodies \"{one}\" and \"{other}\" share material in the files. Cut one out of the other"
        );
        answers.push(Answer {
            detail: Some(Detail::Bodies([one.clone(), other.clone()])),
            ..Outcome::Failed.answer(Basis::Exhaustive, Subject::Overlap, &parts, text)
        });
    }
    match unless_limited(piece.part_for_file(bodies, Spot::MIDDLE))? {
        Ok(_) if several && sharing.is_empty() => answers.push(Answer {
            measured: Some(Volume::ZERO.into()),
            limits: Some(Allowed::AtMost(Volume::ZERO.into())),
            ..Outcome::Passed.answer(
                Basis::Exhaustive,
                Subject::Overlap,
                &parts,
                "no two bodies of the part share material".into(),
            )
        }),
        Ok(_) => {}
        Err(e) => {
            let text = format!("{}: {}", e.subject, e.reason);
            match e.code {
                FaultCode::Overlap => {
                    answers.push(Outcome::Failed.answer(
                        Basis::Exhaustive,
                        Subject::Overlap,
                        &parts,
                        text,
                    ));
                }
                // too much to compare is no answer
                FaultCode::TooLarge => answers.push(unclear(Subject::Overlap, &parts, text)),
                _ => OfFile::whole(piece).refute(text, answers),
            }
        }
    }
    Ok(())
}
