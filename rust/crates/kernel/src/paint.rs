//! Solids with a color on each face

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use crate::affine::Affine;
use crate::boolean::{Look, Operation};
use crate::bounds::Bounds;
use crate::chosen::ChosenFaces;
use crate::error::{ShapeError, ShapeErrorKind::Mismatch};
use crate::faces::FaceNumber;
use crate::faces::names::NamePlace;
use crate::ids::{Id, Table, Triangle, id};
use crate::mesh::Mesh;
use crate::nearest::closest_on_triangle;
use crate::solid::Solid;
use crate::topology::Face;
use crate::tree::BoxTree;
use crate::vector::V3;

/// A color as screens and 3MF files take it, with 0 to 255 per part
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[expect(missing_docs, reason = "the names say it")]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

/// Why a color, a tag or a face to paint is refused
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintError {
    /// A text or shares that are no color
    BadColor,
    /// A tag or the key of a note without a letter
    BadTag,
    /// A face that was picked on another solid
    Foreign,
    /// Nothing has this color or tag
    NotFound,
    /// The face has more than one color
    Several,
}

impl fmt::Display for PaintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadColor => "a color looks like #1E90FF or #18F",
            Self::BadTag => "a tag and the key of a note need at least one letter",
            Self::Foreign => "a face belongs to another solid",
            Self::NotFound => "no face has this color or tag",
            Self::Several => "the face has more than one color",
        })
    }
}

impl std::error::Error for PaintError {}

impl FromStr for Color {
    type Err = PaintError;

    /// Reads `#rgb` or `#rrggbb`, in capital or small letters
    fn from_str(text: &str) -> Result<Self, PaintError> {
        let digit = |b: &u8| char::from(*b).to_digit(16).map(|d| d as u8);
        let digits: Option<Vec<u8>> = text
            .strip_prefix('#')
            .and_then(|d| d.as_bytes().iter().map(digit).collect());
        let [red, green, blue] = match digits.as_deref() {
            // a single digit stands for two equal ones
            Some(&[r, g, b]) => [17 * r, 17 * g, 17 * b],
            Some(&[r, r1, g, g1, b, b1]) => [16 * r + r1, 16 * g + g1, 16 * b + b1],
            _ => return Err(PaintError::BadColor),
        };
        Ok(Self { red, green, blue })
    }
}

impl fmt::Display for Color {
    /// As `#RRGGBB`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.red, self.green, self.blue)
    }
}

impl Color {
    /// From the share of each part, from 0 to 1
    pub fn from_shares(shares: [f64; 3]) -> Result<Self, PaintError> {
        if !shares.iter().all(|x| (0.0..=1.0).contains(x)) {
            return Err(PaintError::BadColor);
        }
        let [red, green, blue] = shares.map(|x| (x * 255.0).round() as u8);
        Ok(Self { red, green, blue })
    }
}

/// A note on a tag, such as the material of a grip
#[derive(Clone, Debug, PartialEq, Eq)]
struct TagNote {
    tag: Arc<str>,
    key: Arc<str>,
    value: Arc<str>,
}

/// A solid with a color of its own, and colors and tags on its faces
///
/// A tag is a name of the solid, as [`Solid::with_faces_named`] gives it, and every name is a tag.
/// Moves and Booleans carry both along. Every change gives a new value and leaves the old one as it
/// was. [`triangle_colors`](Self::triangle_colors) gives one color per triangle for a file writer
///
/// Each face number of the solid has one color of its own, or none. When only a part of a face gets
/// a color or a tag, that part gets a face number of its own, behind all others and with the same
/// surface
#[derive(Clone, Debug)]
pub struct Painted {
    solid: Solid,
    base: Option<Color>,
    /// One for each face number
    colors: Table<FaceNumber, Option<Color>>,
    notes: Vec<TagNote>,
    unsure: f64,
}

/// How far a triangle may lie off the faces that it got its paint from, in mm
const PAINT_REACH: f64 = 1e-4;

id! {
    /// Faces with the same color and names have the same look
    Paint
}

impl Solid {
    /// The solid without any color yet
    pub fn painted(&self) -> Painted {
        Painted {
            solid: self.clone(),
            base: None,
            colors: Table::filled(self.face_count(), None),
            notes: Vec::new(),
            unsure: 0.0,
        }
    }
}

impl Mesh {
    /// Splits the mesh into bodies as [`Mesh::to_solids`] does. `colors` has one for each triangle
    /// of the mesh, and anything else fails with `Mismatch`
    ///
    /// A body whose triangles all have one color has it as a whole
    pub fn to_painted(self, colors: &[Option<Color>]) -> Result<Vec<Painted>, ShapeError> {
        if colors.len() != self.triangles().len() {
            return Err(Mismatch.into());
        }
        let bodies = Solid::traced_bodies_of(self.points(), self.triangles().to_vec())?;
        let paint = |(solid, from): (Solid, Vec<Triangle>)| {
            let own: Table<Triangle, _> = from.iter().map(|t| colors[t.row()]).collect();
            Painted::of_triangles(solid, &own)
        };
        Ok(bodies.into_iter().map(paint).collect())
    }
}

impl Painted {
    /// A solid with a color for each of its triangles
    fn of_triangles(solid: Solid, own: &Table<Triangle, Option<Color>>) -> Self {
        let mut p = solid.painted();
        let first = own[Triangle::new(0)];
        if own.iter().all(|&c| c == first) {
            p.base = first;
            return p;
        }
        // a face whose triangles have several colors is split. Its first color keeps the number of
        // the face
        let mut faces = p.solid.faces().clone();
        let mut is_reached = Table::filled(faces.face_count(), false);
        let mut split: HashMap<(FaceNumber, Option<Color>), FaceNumber> = HashMap::new();
        for (t, &color) in own.numbered() {
            let f = faces.of[t];
            if !is_reached[f] {
                is_reached[f] = true;
                p.colors[f] = color;
            }
            if p.colors[f] == color {
                continue;
            }
            let own = *split.entry((f, color)).or_insert_with(|| {
                p.colors.push(color);
                faces.sides = None;
                faces.add_geometry(faces.geometry(f).clone())
            });
            faces.give(t, own);
        }
        p.solid = p.solid.with_faces(faces);
        p
    }

    /// The solid without its colors
    pub fn solid(&self) -> &Solid {
        &self.solid
    }

    /// The color of the whole solid, if it has one. brepjs calls this `getShapeColor`
    pub fn color(&self) -> Option<Color> {
        self.base
    }

    /// Colors the whole solid. Faces with a color of their own keep it. brepjs calls this
    /// `colorShape`
    #[must_use]
    pub fn with_color(&self, color: Color) -> Self {
        Self {
            base: Some(color),
            ..self.clone()
        }
    }

    /// Colors some faces. brepjs calls this `colorFaces`
    pub fn with_face_color(&self, faces: &ChosenFaces, color: Color) -> Result<Self, PaintError> {
        let mut p = self.clone();
        for f in p.split_faces(faces)? {
            p.colors[f] = Some(color);
        }
        Ok(p)
    }

    /// Names some faces. A face can have several tags, and faces can join a tag later. brepjs calls
    /// this `tagFaces`
    pub fn with_tag(&self, faces: &ChosenFaces, tag: &str) -> Result<Self, PaintError> {
        if tag.is_empty() {
            return Err(PaintError::BadTag);
        }
        let mut p = self.clone();
        p.split_faces(faces)?;
        let triangles = p.triangles_of(faces)?.to_vec();
        p.solid = p.solid.tagged(&triangles, &tag.into());
        Ok(p)
    }

    fn triangles_of<'a>(&self, faces: &'a ChosenFaces) -> Result<&'a [Triangle], PaintError> {
        faces
            .triangles_on(&self.solid)
            .map_err(|_| PaintError::Foreign)
    }

    /// Gives chosen triangles face numbers of their own, which have the color of the face that they
    /// were part of
    fn split_faces(&mut self, chosen: &ChosenFaces) -> Result<Vec<FaceNumber>, PaintError> {
        let triangles = self.triangles_of(chosen)?;
        let mut faces = self.solid.faces().clone();
        let split = faces.split(triangles);
        for s in &split {
            if s.now != s.was {
                self.colors.push(self.colors[s.was]);
            }
        }
        self.solid = self.solid.clone().with_faces(faces);
        Ok(split.into_iter().map(|s| s.now).collect())
    }

    /// The color that each triangle shows: its own, or that of the whole solid
    pub fn triangle_colors(&self) -> Table<Triangle, Option<Color>> {
        self.solid.faces().of.map(|&f| self.shown(f))
    }

    fn shown(&self, f: FaceNumber) -> Option<Color> {
        self.colors[f].or(self.base)
    }

    /// The color of a face's own, if it has one. brepjs calls this `getFaceColor`
    ///
    /// Fails with `Several` when the face has more than one, as after joining two parts with flush
    /// faces
    pub fn face_color(&self, face: &Face) -> Result<Option<Color>, PaintError> {
        let numbers = self.numbers_of(face)?;
        let mut colors = numbers.into_iter().map(|f| self.colors[f]);
        let first = colors.next().flatten();
        if colors.all(|c| c == first) {
            Ok(first)
        } else {
            Err(PaintError::Several)
        }
    }

    /// The tags and names that the whole face has, in alphabetical order. brepjs calls this
    /// `getFaceTags`
    pub fn face_tags(&self, face: &Face) -> Result<Vec<Arc<str>>, PaintError> {
        Ok(self.solid.names_on(&self.numbers_of(face)?))
    }

    /// The face numbers of the triangles of a face
    fn numbers_of(&self, face: &Face) -> Result<Vec<FaceNumber>, PaintError> {
        let chosen = face.chosen();
        let of = &self.solid.faces().of;
        Ok(self.triangles_of(&chosen)?.iter().map(|&t| of[t]).collect())
    }

    /// The faces that have a tag as a whole, as [`face_tags`](Self::face_tags) lists them. Fails
    /// with `NotFound` when there are none. brepjs calls this `findFacesByTag`
    ///
    /// A tagged face that became one with an untagged neighbor does not count.
    /// [`Solid::choose_named`] fails when there is such a face
    pub fn faces_tagged(&self, tag: &str) -> Result<ChosenFaces, PaintError> {
        let mut has = Table::filled(self.solid.face_count(), false);
        for r in &self.solid.faces().names {
            if let NamePlace::Whole(n) = r.place
                && *r.feature == *tag
            {
                has[n] = true;
            }
        }
        self.faces_where(|f| has[f])
    }

    /// The faces that show a color. Fails with `NotFound` when there are none
    pub fn faces_colored(&self, color: Color) -> Result<ChosenFaces, PaintError> {
        self.faces_where(|f| self.shown(f) == Some(color))
    }

    fn faces_where(&self, fits: impl Fn(FaceNumber) -> bool) -> Result<ChosenFaces, PaintError> {
        let of = &self.solid.faces().of;
        let triangles: Vec<Triangle> = of
            .numbered()
            .filter(|&(_, &f)| fits(f))
            .map(|(t, _)| t)
            .collect();
        self.solid
            .choose_faces(&triangles)
            .map_err(|_| PaintError::NotFound)
    }

    /// Adds a note to a tag, or replaces the note with the same key. brepjs calls this
    /// `setTagMetadata`
    pub fn with_tag_note(&self, tag: &str, key: &str, value: &str) -> Result<Self, PaintError> {
        if tag.is_empty() || key.is_empty() {
            return Err(PaintError::BadTag);
        }
        let mut p = self.clone();
        p.notes.retain(|n| *n.tag != *tag || *n.key != *key);
        p.notes.push(TagNote {
            tag: tag.into(),
            key: key.into(),
            value: value.into(),
        });
        Ok(p)
    }

    /// The note of a tag under a key. brepjs calls this `getTagMetadata`
    pub fn tag_note(&self, tag: &str, key: &str) -> Option<&str> {
        let mut own = self.notes.iter();
        own.find(|n| *n.tag == *tag && *n.key == *key)
            .map(|n| &*n.value)
    }

    /// The area in mm² of triangles that reach past a face whose color or tags they have, or 0
    ///
    /// The shape is right then, but a triangle shows its color past the border. A Boolean does this
    /// at most where flat faces of both solids lie in one plane that has no exact numbers, such as
    /// after a turn. Join the parts first and turn them afterward to avoid it
    pub fn unsure_area(&self) -> f64 {
        self.unsure
    }

    /// Moves, turns, mirrors or stretches the solid with its colors and tags
    pub fn moved(&self, m: Affine) -> Result<Self, ShapeError> {
        // a transform keeps the numbers of the faces, even a mirror
        Ok(Self {
            solid: self.solid.moved(m)?,
            ..self.clone()
        })
    }

    /// Material in either solid. Every face keeps the color it showed and its tags
    ///
    /// The result has the color of the first solid as a whole, if there is one, and faces without
    /// any color take it. Where the first solid has none, its faces stay without
    ///
    /// Where flush faces of both lie on each other, the common part looks like the first solid. The
    /// border between two colors or tags stays in place inside a flat face
    pub fn union(&self, other: &Self) -> Result<Self, ShapeError> {
        self.combined(other, Operation::Union)
    }

    /// Material in the first solid and not in `tool`. The new faces look like the tool
    ///
    /// Where the tool has no color, they take the color of the whole solid
    pub fn cut(&self, tool: &Self) -> Result<Self, ShapeError> {
        self.combined(tool, Operation::Cut)
    }

    /// Material in both. Flush faces look like the first solid, as in [`union`](Self::union)
    pub fn intersect(&self, other: &Self) -> Result<Self, ShapeError> {
        self.combined(other, Operation::Intersect)
    }

    fn combined(&self, other: &Self, op: Operation) -> Result<Self, ShapeError> {
        // the face numbers of the second solid follow behind those of the first. It may show its
        // color only through its base, which the result does not have
        let theirs = other.colors.numbered().map(|(f, &own)| {
            let shown = other.shown(f);
            if shown == self.base { own } else { shown }
        });
        // the first solid has the last word on a note that both have
        let is_new = |n: &&TagNote| self.tag_note(&n.tag, &n.key).is_none();
        let mut out = Self {
            solid: self.solid.combine(&other.solid, op, Look::Changed)?,
            base: self.base,
            colors: self.colors.iter().copied().chain(theirs).collect(),
            notes: self
                .notes
                .iter()
                .chain(other.notes.iter().filter(is_new))
                .cloned()
                .collect(),
            unsure: self.unsure + other.unsure,
        };
        out.unsure += out.astray(self, other);
        Ok(out)
    }

    /// A number for each face number, equal for faces with the same color and names
    fn looks(&self) -> Table<FaceNumber, Paint> {
        let mut names: Table<FaceNumber, Vec<&str>> = Table::filled(self.colors.len(), Vec::new());
        for r in &self.solid.faces().names {
            if let Some(n) = r.place.number() {
                names[n].push(&r.feature);
            }
        }
        let mut known: HashMap<(Option<Color>, Vec<&str>), Paint> = HashMap::new();
        let looks = names.numbered().map(|(f, own)| {
            let mut own = own.clone();
            own.sort_unstable();
            own.dedup();
            let next = Paint::new(known.len());
            *known.entry((self.colors[f], own)).or_insert(next)
        });
        looks.collect()
    }

    /// The area of triangles that reach away from every face of `p` and `q` whose color and names
    /// they have
    fn astray(&self, p: &Self, q: &Self) -> f64 {
        let look = self.looks();
        let behind = |&f: &FaceNumber| look[f.behind(&p.solid)];
        let first = p.solid.faces().of.iter().map(|&f| look[f]);
        let paint: Vec<Paint> = first.chain(q.solid.faces().of.iter().map(behind)).collect();
        if paint.iter().all(|&x| x == paint[0]) {
            return 0.0;
        }
        let places: Vec<[V3; 3]> = p.solid.places().chain(q.solid.places()).collect();
        let boxes = places.iter().map(|t| Bounds::of(t).grown(PAINT_REACH));
        let tree = BoxTree::new(boxes.collect());
        let mut stack = Vec::new();
        let mut found = Vec::new();
        let mut area = 0.0;
        for (t, &f) in self.solid.faces().of.numbered() {
            let [a, b, c] = self.solid.triangle(t);
            let is_astray = [a, b, c, (a + b + c) * (1.0 / 3.0)].iter().any(|&at| {
                found.clear();
                tree.collect(Bounds::point(at), &mut stack, &mut found);
                !found.iter().map(|&k| k as usize).any(|k| {
                    let way = at - closest_on_triangle(at, places[k]);
                    paint[k] == look[f] && way.dot(way) <= PAINT_REACH * PAINT_REACH
                })
            });
            if is_astray {
                area += self.solid.normal(t).len() / 2.0;
            }
        }
        area
    }
}
