//! The faces of a body with their outlines and edges

use std::collections::{HashMap, HashSet};

use feruscad_kernel::ShapeErrorKind::TooFine;
use feruscad_kernel::{
    Bounds, CornerNumber, EdgeCurve, EdgeNumber, EdgeUse, Tolerance, TrimmedBody, TrimmedEdge, V3,
};

use super::book::{Book, FACES, Id, Record};
use super::fault::StepFault;
use super::tree::plain_word;
use super::units::Units;
use crate::error::{
    ImportError,
    ImportErrorKind::{BadSyntax, Cycle, Shape, Unsupported},
};

/// A body whose splines are more work than this is refused, as many faces can name one surface, and
/// a small file could ask for a lot. It is enough for a million controls of cubic ones, and a
/// detailed housing has some ten thousand
const MOST_WORK: usize = 400_000_000;
/// How much work a place on an edge is, next to that of a control
const PLACE_WORK: usize = 40;
/// Shells and curves that stand for each other
pub(super) const MOST_STEPS: usize = 8;
/// Kinds of unknown surfaces that a fault names one by one
const MOST_KINDS: usize = 8;

/// Why a part of a body is not there
pub(super) enum Unread {
    /// The name of a kind that the reader does not know
    Strange(Box<str>),
    Damaged(ImportError),
}

impl From<ImportError> for Unread {
    fn from(e: ImportError) -> Self {
        Self::Damaged(e)
    }
}

/// The faces of a body while they are read, in millimeters
pub(super) struct Drawing<'b> {
    pub(super) book: &'b Book<'b>,
    pub(super) units: Units,
    body: TrimmedBody,
    corner_of: HashMap<Id, CornerNumber>,
    edge_of: HashMap<Id, EdgeNumber>,
    /// The edges of faces that only name their corners
    side_of: HashMap<[CornerNumber; 2], EdgeNumber>,
    /// The kinds of surfaces that nobody can read here, with the number of their faces
    strange: Vec<(Box<str>, usize)>,
    strange_curve: Option<Box<str>>,
    /// Some edges are not here, or only their corners
    is_partial: bool,
    /// How much there is to do for the splines of all edges and faces
    pub(super) work: usize,
}

/// What was read of a body
pub(super) struct Drawn {
    pub(super) body: TrimmedBody,
    pub(super) fault: Option<StepFault>,
    /// The box around its edges, unless some of them are not there
    pub(super) span: Option<Bounds>,
}

impl<'b> Drawing<'b> {
    /// Reads the shells of a body as far as they can be read
    pub(super) fn of(book: &'b Book<'_>, id: Id, units: Units) -> Drawn {
        let mut d = Drawing {
            book,
            units,
            body: TrimmedBody::default(),
            corner_of: HashMap::new(),
            edge_of: HashMap::new(),
            side_of: HashMap::new(),
            strange: Vec::new(),
            strange_curve: None,
            is_partial: false,
            work: 0,
        };
        let damage = d.shells(id).err();
        // the box around some of the edges would pass for that of the body
        let is_whole = !d.is_partial && damage.is_none();
        let span = if is_whole { d.body.span() } else { None };
        Drawn {
            span,
            fault: damage.map(StepFault::Damaged).or(d.unknown()),
            body: d.body,
        }
    }

    /// Why the body cannot be made from what was read
    fn unknown(&mut self) -> Option<StepFault> {
        if self.strange.is_empty() {
            let kind = self.strange_curve.take()?;
            return Some(StepFault::Curve { kind });
        }
        let kinds: Vec<&str> = self.strange.iter().map(|(kind, _)| &**kind).collect();
        Some(StepFault::Surface {
            kind: kinds.join(", ").into(),
            faces: self.strange.iter().map(|(_, faces)| faces).sum(),
        })
    }

    fn shells(&mut self, id: Id) -> Result<(), ImportError> {
        let r = self.book.record(id)?;
        match r.word() {
            "MANIFOLD_SOLID_BREP" | "FACETED_BREP" => self.shell(r.id(1)?, false, 0),
            "BREP_WITH_VOIDS" => {
                self.shell(r.id(1)?, false, 0)?;
                for hollow in r.ids(2)? {
                    self.shell(hollow, false, 0)?;
                }
                Ok(())
            }
            _ => self.shell(id, false, 0),
        }
    }

    /// `flip` turns the whole shell inside out
    fn shell(&mut self, id: Id, flip: bool, depth: usize) -> Result<(), ImportError> {
        if depth > MOST_STEPS {
            return Err(self.book.fault(id, Cycle));
        }
        let r = self.book.record(id)?;
        match r.word() {
            "ORIENTED_CLOSED_SHELL" => self.shell(r.id(2)?, flip == r.is_true(3)?, depth + 1),
            "CLOSED_SHELL" => {
                for face in r.ids(1)? {
                    self.face(face, flip)?;
                }
                Ok(())
            }
            _ => Err(r.fault(BadSyntax)),
        }
    }

    fn face(&mut self, id: Id, flip: bool) -> Result<(), ImportError> {
        let r = self.book.record(id)?;
        if !FACES.contains(&r.word()) {
            self.note(plain_word(r.word()));
            self.is_partial = true;
            return Ok(());
        }
        self.book.count_face(id)?;
        let outward = r.is_true(3)? != flip;
        let (surface, bounds) = (r.id(2)?, r.ids(1)?);
        let mut face = match self.surface(surface, outward, &bounds) {
            Ok(face) => face,
            Err(Unread::Damaged(e)) => return Err(e),
            Err(Unread::Strange(kind)) => {
                self.note(kind);
                // its edges still tell how far the body reaches
                for bound in bounds {
                    self.is_partial |= self.outline(bound).is_err();
                }
                return Ok(());
            }
        };
        for bound in bounds {
            let mut row = self.outline(bound)?;
            // seen from the outside of a shell that is turned inside out, everything runs the other
            // way
            if self.book.record(bound)?.is_true(2)? == flip {
                row = row.into_iter().rev().map(EdgeUse::turned).collect();
            }
            if !row.is_empty() {
                face.outlines.push(row);
            }
        }
        self.body.faces.push(face);
        Ok(())
    }

    fn note(&mut self, kind: Box<str>) {
        let kind = if self.strange.len() < MOST_KINDS {
            kind
        } else {
            "other surfaces".into()
        };
        match self.strange.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, faces)) => *faces += 1,
            None => self.strange.push((kind, 1)),
        }
    }

    /// Counts so many controls of a spline of these degrees. Every look at it takes a step for each
    /// control that has a share there, and the number of looks grows with the degree as well
    pub(super) fn count(
        &mut self,
        r: &Record<'_>,
        controls: usize,
        degrees: [usize; 2],
    ) -> Result<(), ImportError> {
        let [u, v] = degrees.map(|d| d.min(25) + 1);
        self.count_work(r, controls * (u * v).pow(2))
    }

    pub(super) fn count_work(&mut self, r: &Record<'_>, work: usize) -> Result<(), ImportError> {
        self.work += work;
        if self.work > MOST_WORK {
            return Err(r.fault(Shape(TooFine.into())));
        }
        Ok(())
    }

    /// Places on the edges of a face, which tell how much of a surface without ends it takes
    pub(super) fn reach(&mut self, bounds: &[Id]) -> Result<Vec<V3>, ImportError> {
        let mut out = Vec::new();
        // a seam is there twice, and a damaged outline can name an edge any number of times
        let mut seen = HashSet::new();
        for &bound in bounds {
            for EdgeUse { edge, .. } in self.outline(bound)? {
                if !seen.insert(edge) {
                    continue;
                }
                let edge = &self.body.edges[edge];
                // an edge that has no places is told when the body closes
                if let Ok(row) = edge.places(&self.body.corners, Tolerance::STANDARD) {
                    let r = self.book.record(bound)?;
                    self.count_work(&r, PLACE_WORK * row.len())?;
                    out.extend(row);
                }
            }
        }
        Ok(out)
    }

    /// The edges around a face or around a hole in it
    fn outline(&mut self, bound: Id) -> Result<Vec<EdgeUse>, ImportError> {
        let r = self.book.record(self.book.record(bound)?.id(1)?)?;
        match r.word() {
            // the tip of a cone or a point of a ball, which goes around nothing
            "VERTEX_LOOP" => Ok(Vec::new()),
            "EDGE_LOOP" => {
                let mut out = Vec::new();
                for id in r.ids(1)? {
                    let used = self.book.record(id)?;
                    let edge = self.edge(used.id(3)?)?;
                    let e = &self.body.edges[edge];
                    // a program may write the tip of a cone as an edge without length
                    if e.from != e.to || e.curve != EdgeCurve::Line {
                        let forward = used.is_true(4)?;
                        out.push(EdgeUse { edge, forward });
                    }
                }
                Ok(out)
            }
            "POLY_LOOP" => {
                let corners = r.ids(1)?.into_iter().map(|p| self.corner(p));
                let row = corners.collect::<Result<Vec<_>, _>>()?;
                let next = row.iter().cycle().skip(1);
                let sides = row.iter().zip(next).filter(|(from, to)| from != to);
                Ok(sides.map(|(&from, &to)| self.side(from, to)).collect())
            }
            _ => Err(r.fault(Unsupported)),
        }
    }

    /// The straight edge between two corners
    fn side(&mut self, from: CornerNumber, to: CornerNumber) -> EdgeUse {
        let forward = from < to;
        let ends = if forward { [from, to] } else { [to, from] };
        let edges = &mut self.body.edges;
        let edge = *self.side_of.entry(ends).or_insert_with(|| {
            edges.push(TrimmedEdge {
                from: ends[0],
                to: ends[1],
                curve: EdgeCurve::Line,
                reversed: false,
            })
        });
        EdgeUse { edge, forward }
    }

    /// The number of a corner, by the record of its vertex or point
    fn corner(&mut self, id: Id) -> Result<CornerNumber, ImportError> {
        if let Some(&corner) = self.corner_of.get(&id) {
            return Ok(corner);
        }
        let r = self.book.record(id)?;
        let point = if r.word() == "VERTEX_POINT" {
            r.id(1)?
        } else {
            id
        };
        let corner = self
            .body
            .corners
            .push(self.book.point(point, self.units.scale)?);
        self.corner_of.insert(id, corner);
        Ok(corner)
    }

    fn edge(&mut self, id: Id) -> Result<EdgeNumber, ImportError> {
        if let Some(&edge) = self.edge_of.get(&id) {
            return Ok(edge);
        }
        let r = self.book.record(id)?;
        if r.word() != "EDGE_CURVE" {
            return Err(r.fault(Unsupported));
        }
        let (from, to) = (self.corner(r.id(1)?)?, self.corner(r.id(2)?)?);
        let curve = match self.curve(r.id(3)?) {
            Ok(curve) => curve,
            Err(Unread::Damaged(e)) => return Err(e),
            Err(Unread::Strange(kind)) => {
                self.strange_curve = Some(kind);
                self.is_partial = true;
                EdgeCurve::Line
            }
        };
        let edge = self.body.edges.push(TrimmedEdge {
            from,
            to,
            curve,
            reversed: !r.is_true(4)?,
        });
        self.edge_of.insert(id, edge);
        Ok(edge)
    }
}
