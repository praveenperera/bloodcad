//! A part as it goes into the files, looked at with code that shares nothing with the kernel

use std::sync::Arc;

use bloodcad_check::{
    self as check, InsideOut, Limits, NamedMesh, Pairs, Point, overlapping, read_bytes,
};
use bloodcad_kernel::{Limit, Mesh as Triangles, ShapeError, Solid, V3, outside_budget, v3};
use bloodcad_units::Volume;

use super::{Outcome, count, unclear};
use crate::fault::FaultCode;
use crate::part::Body;
use crate::piece::Piece;
use crate::plates::Spot;
use crate::print::{self, Pose};
use crate::report::{Answer, Limits as Allowed, Subject};
use crate::text::point_text;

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
        let single = |p: V3| {
            let [x, y, z] = [p.x, p.y, p.z].map(|x| f64::from(x as f32));
            v3(x, y, z)
        };
        // points that became one take the triangle between them along
        let places: Vec<[V3; 3]> = piece
            .lying
            .places()
            .map(|t| t.map(single))
            .filter(|&[a, b, c]| a != b && b != c && c != a)
            .collect();
        let lying = Triangles::from_places(&places)?.to_solid()?;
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
            // a part of one body needs no name for it
            let of = if piece.bodies.len() == 1 {
                String::new()
            } else {
                format!("body \"{}\": ", b.name())
            };
            let Some((printed, mesh)) = check_body(piece, b, &of, answers)? else {
                // no file can hold the part, so there is nothing rounded to look at
                return Ok(Self::unrounded(piece));
            };
            bodies.push(printed);
            meshes.push(mesh);
        }
        let filed = Self::rounded(piece).unwrap_or_else(|e| {
            // each body has a file of its own, so bodies of one part may meet there where all of
            // them in one give no solid. A gap to another part is then off by the rounding of its
            // points
            if bodies.len() == 1 {
                let text = format!(
                    "in a file, its rounded points give no solid: {e}. A wall or gap may be too thin"
                );
                answers.push(Outcome::Failed.answer(Subject::Closed, &[&piece.name], text));
            }
            Self::unrounded(piece)
        });
        check_overlap(piece, bodies, &sharing_bodies(&meshes)?, answers);
        Ok(filed)
    }
}

/// Whether the triangles of a body are a sound surface in its file, which two proofs have to say that
/// share no code. None when no file can hold them, or nobody can read it back
fn check_body(
    piece: &Piece,
    b: &Body,
    of: &str,
    answers: &mut Vec<Answer>,
) -> Result<Option<(print::Body, NamedMesh)>, Limit> {
    let parts = [&piece.name];
    let mut fail = |text| answers.push(Outcome::Failed.answer(Subject::Closed, &parts, text));
    let printed = match piece.body_for_file(b) {
        Ok(printed) => printed,
        Err(e) => {
            fail(format!("{of}{}", e.reason));
            return Ok(None);
        }
    };
    let read = judged(&printed.mesh().to_stl(), piece, of, answers)?;
    Ok(read.map(|mesh| (printed, mesh)))
}

/// What code that shares nothing with the kernel says about the triangles of a body in its STL file.
/// Returns them as it reads them, or none when it cannot
///
/// `bloodcad-check` has parallel steps of its own and knows nothing of budgets, so all of its work
/// goes outside of the one of this thread
pub(super) fn judged(
    file: &[u8],
    piece: &Piece,
    of: &str,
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
            let text = format!("{of}{why}");
            answers.push(Outcome::Failed.answer(Subject::Closed, &[&piece.name], text));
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
    answers.push(closed([edges, flat], inside_out, piece, of));
    answers.push(crossed([crossing, skins], folded, piece, of));
    answers.extend(sharing(shared, *pieces, piece, of));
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
    piece: &Piece,
    of: &str,
) -> Answer {
    let parts = [&piece.name];
    let (open, flat) = (known(edges, |&n| n), known(flat, |&n| n));
    // what was found is wrong, also when nobody looked at the rest. Which side is out cannot be told
    // of an open surface
    let sum = open.unwrap_or(0) + flat.unwrap_or(0);
    let inside_out = known(inside_out, |&what| Some(what));
    if sum == 0 && (open.is_err() || flat.is_err() || inside_out.is_err()) {
        let text = format!("{of}not all of its edges could be checked");
        return unclear(Subject::Closed, &parts, text);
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
    let text = format!("{of}open edges and flat triangles in the file{what}");
    Answer {
        measured: Some(count(sum as usize)),
        limits: Some(Allowed::AtMost(count(0))),
        ..outcome.answer(Subject::Closed, &parts, text)
    }
}

pub(super) fn crossed(
    [crossing, skins]: [&check::Answer<Pairs>; 2],
    folded: &check::Answer<u64>,
    piece: &Piece,
    of: &str,
) -> Answer {
    let parts = [&piece.name];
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
            let text = format!("{of}its triangles were not all compared, as {why}");
            return unclear(Subject::Crossing, &parts, text);
        }
    };
    let at = |a: &check::Answer<Pairs>| a.found().map(|p| place(p.at));
    let mut text =
        format!("{of}pairs of triangles that pass through each other or lie folded together");
    if let Some(at) = at(crossing) {
        text += &format!(", as at {} as it prints", point_text(at));
    }
    if let Some(at) = at(skins) {
        text += &format!(
            ". A wall has no thickness at {} as it prints",
            point_text(at)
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
        ..outcome.answer(Subject::Crossing, &parts, text)
    }
}

/// Whether two bodies in the file of one share material, which triangles that only touch or lie apart
/// do not show. None for a single piece, which has nothing to share with
pub(super) fn sharing(
    shared: &check::Answer<Point>,
    pieces: usize,
    piece: &Piece,
    of: &str,
) -> Option<Answer> {
    let parts = [&piece.name];
    match known(shared, |&at| Some(place(at))) {
        Ok(None) => (pieces > 1).then(|| {
            let text = format!("{of}no two pieces share material in the file");
            Outcome::Passed.answer(Subject::Overlap, &parts, text)
        }),
        Ok(Some(at)) => {
            let text = format!(
                "{of}two pieces share material in the file, as at {} as it prints",
                point_text(at)
            );
            Some(Answer {
                place: Some(at.into()),
                ..Outcome::Failed.answer(Subject::Overlap, &parts, text)
            })
        }
        Err(why) => {
            let text = format!("{of}nobody knows whether two pieces share material, as {why}");
            Some(unclear(Subject::Overlap, &parts, text))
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
) {
    let parts = [&piece.name];
    let several = bodies.len() > 1;
    for &(i, j) in sharing {
        let [one, other] = [i, j].map(|k| piece.bodies[k].name());
        let text = format!(
            "bodies \"{one}\" and \"{other}\" share material in the files. Cut one out of the other"
        );
        answers.push(Outcome::Failed.answer(Subject::Overlap, &parts, text));
    }
    match piece.part_for_file(bodies, Spot::MIDDLE) {
        Ok(_) if several && sharing.is_empty() => answers.push(Answer {
            measured: Some(Volume::ZERO.into()),
            limits: Some(Allowed::AtMost(Volume::ZERO.into())),
            ..Outcome::Passed.answer(
                Subject::Overlap,
                &parts,
                "no two bodies of the part share material".into(),
            )
        }),
        Ok(_) => {}
        Err(e) => {
            let text = format!("{}: {}", e.subject, e.reason);
            answers.push(match e.code {
                FaultCode::Overlap => Outcome::Failed.answer(Subject::Overlap, &parts, text),
                // too much to compare is no answer
                FaultCode::TooLarge => unclear(Subject::Overlap, &parts, text),
                _ => Outcome::Failed.answer(Subject::Closed, &parts, text),
            });
        }
    }
}
