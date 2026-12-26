//! What goes into a STEP file, and the choice of its form

use std::ptr;

use feruscad_kernel::{
    Color, FaceNumber, InspectError, InspectErrorKind, Limit, Painted, Placement,
    ShapeErrorKind::OverBudget, Solid, Table, V3, in_parallel,
};
use thiserror::Error;

use super::exact::{ExactBody, Rounds};
use super::flat::{FlatBody, FlatFace};
use super::lines::Lines;
use crate::PartName;

/// Most bytes of a file that describes its faces by their edges. The next larger ones get the short
/// form
const MOST_LONG: usize = 45_000_000;

/// Fewest bytes that a face takes in the long form
const LONG_FACE: usize = 400;

/// Why a shape cannot be written as a STEP file
#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum StepWriteError {
    /// No part to write, or only groups without any
    #[error("there is no part to write")]
    Empty,
    /// An edge, a wall or a slit at this place is thinner than about 0.0000003 mm. Programs that
    /// read STEP files take places so close to each other for one
    #[error(
        "a wall, a slit or an edge is too thin for a STEP file, near ({}, {}, {})",
        .0.x, .0.y, .0.z
    )]
    TooThin(V3),
    /// The faces of a part cannot be told
    #[error(transparent)]
    Faces(InspectError),
    /// The budget is used up
    #[error(transparent)]
    OverBudget(#[from] Limit),
}

impl From<InspectError> for StepWriteError {
    fn from(e: InspectError) -> Self {
        match e.kind {
            InspectErrorKind::Shape(OverBudget(limit)) => Self::OverBudget(limit),
            _ => Self::Faces(e),
        }
    }
}

/// What becomes of the round faces of a solid in a STEP file
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoundFaces {
    /// Cylinders, cones, balls and rings, wherever their borders allow it
    #[default]
    Exact,
    /// The flat facets of the solid
    Facets,
}

/// How many curved surfaces of the solids a STEP file has in each way
///
/// A surface counts once for every piece of it that hangs together and has one color. The faces of
/// a solid from a mesh have no known surface, so they are not among them
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CurvedFaces {
    /// Exact cylinders, cones, balls and rings, with the radius of the solid
    pub exact: usize,
    /// The ones that are flat facets, as fine as the tolerance of the solid
    pub facets: usize,
}

/// How a STEP file describes the flat faces of a body
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepForm {
    /// Every face with its edges and corners, as `MANIFOLD_SOLID_BREP`. All CAD programs read it
    Edges,
    /// Every face as a row of corners, as `FACETED_BREP`, or `BREP_WITH_VOIDS` around a hollow. It
    /// takes less than half of the space, so it is there for parts with so many facets that the
    /// other form would have more than 45 MB
    Corners,
}

/// A finished STEP file, and what is in it
///
/// A round hole is a cylinder in the file where its edges can be exact too, and else a ring of narrow
/// flat faces, just as in the solid. `curved` counts both
#[derive(Clone, Debug)]
pub struct StepFile {
    pub(super) text: String,
    /// How the faces are described
    pub form: StepForm,
    /// Bodies in the file. A part with several places counts once
    pub bodies: usize,
    /// Faces of all bodies. Triangles that lie in one plane and have one color are one face
    pub faces: usize,
    /// What became of the curved surfaces
    pub curved: CurvedFaces,
    /// How far an edge is from the faces beside it at most, in mm, or in a body without exact round
    /// faces a corner of the solid from the faces and edges. It is never more than 0.0000001 mm
    pub off: f64,
}

impl StepFile {
    /// The contents, for a file that ends in `.step`
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The same as [`text`](Self::text), without a copy
    pub fn into_text(self) -> String {
        self.text
    }
}

/// A part with its name and colors, and the places where it goes
///
/// A part with several places is in the file once, and programs show it as so many copies. So are
/// several parts that borrow the same `shape`: each copy has the name of its own part, and the solid
/// has that of the first one. Without any place, it is not in the file
#[derive(Clone, Debug)]
pub struct StepPart<'a> {
    /// The name that programs show
    pub name: PartName,
    /// The solid with its colors
    pub shape: &'a Painted,
    /// Where copies of it go
    pub places: Vec<Placement>,
}

/// Parts and other groups that belong together
#[derive(Clone, Debug, Default)]
pub struct StepGroup<'a> {
    /// The name that programs show
    pub name: PartName,
    /// What is in the group, in this order
    pub children: Vec<StepChild<'a>>,
}

/// Something in a group
#[derive(Clone, Debug)]
pub enum StepChild<'a> {
    /// A part at all of its places
    Part(StepPart<'a>),
    /// Another group, which goes to one place
    Group(StepGroup<'a>, Placement),
}

/// A shape that some place of the file shows
pub(super) struct Shape<'a> {
    pub(super) name: PartName,
    pub(super) paint: &'a Painted,
    pub(super) bodies: Vec<Body>,
}

/// A body in the ways that the file can describe it
pub(super) struct Body {
    flat: FlatBody,
    rounds: Rounds,
}

/// The way that one form of the file describes a body
pub(super) enum Shown<'a> {
    Flat(&'a FlatBody),
    Exact(&'a ExactBody),
}

/// What goes to a place: a shape by its number, or a group with something in it
pub(super) enum Node {
    Shape(usize),
    Group {
        name: PartName,
        children: Vec<Placed>,
    },
}

/// A copy of something
pub(super) struct Placed {
    pub(super) name: PartName,
    pub(super) place: Placement,
    pub(super) node: Node,
}

/// A solid as a STEP file in millimeters, to open it in a CAD program
///
/// Every separate body is a solid of its own in the file, and hollows stay hollow. Several parts, or one at several places, make an
/// assembly called like the group. A single part that stays where it is needs none. Groups without
/// any part are left out. Fails with `Empty` when nothing is left, and with `TooThin` for a solid
/// that programs could not read right
pub fn write_step(group: &StepGroup, round: RoundFaces) -> Result<StepFile, StepWriteError> {
    write_within(group, round, MOST_LONG)
}

/// The same with `most` bytes for the long form
fn write_within(
    group: &StepGroup,
    round: RoundFaces,
    most: usize,
) -> Result<StepFile, StepWriteError> {
    let mut shapes: Vec<Shape> = Vec::new();
    let mut root = node_of(group, round, &mut shapes)?.ok_or(StepWriteError::Empty)?;
    // a single part needs no assembly around it, unless it goes somewhere else
    if let Node::Group { children, .. } = &root
        && let [
            Placed {
                place,
                node: Node::Shape(0),
                ..
            },
        ] = children.as_slice()
        && *place == Placement::STILL
    {
        root = Node::Shape(0);
    }
    let bodies = || shapes.iter().flat_map(|s: &Shape| &s.bodies);
    let faces = |form| -> usize { bodies().map(|b| b.shown(form).face_count()).sum() };
    let mut form = StepForm::Edges;
    let mut text = None;
    if faces(form) * LONG_FACE <= most {
        text = Some(Lines::write(&shapes, &root, form)).filter(|t| t.len() <= most);
    }
    let text = text.unwrap_or_else(|| {
        form = StepForm::Corners;
        Lines::write(&shapes, &root, form)
    });
    Ok(StepFile {
        text,
        form,
        bodies: bodies().count(),
        faces: faces(form),
        curved: bodies().fold(CurvedFaces::default(), |sum, b| {
            let own = b.curved(form);
            CurvedFaces {
                exact: sum.exact + own.exact,
                facets: sum.facets + own.facets,
            }
        }),
        off: bodies().fold(0.0, |most, b| most.max(b.shown(form).off())),
    })
}

/// The group with everything in it, or nothing where no part is
fn node_of<'a>(
    group: &StepGroup<'a>,
    round: RoundFaces,
    shapes: &mut Vec<Shape<'a>>,
) -> Result<Option<Node>, StepWriteError> {
    let mut children = Vec::new();
    for child in &group.children {
        match child {
            StepChild::Part(part) if part.places.is_empty() => {}
            StepChild::Part(part) => {
                let known = shapes.iter().position(|s| ptr::eq(s.paint, part.shape));
                let shape = known.unwrap_or(shapes.len());
                if known.is_none() {
                    shapes.push(Shape {
                        name: part.name.clone(),
                        paint: part.shape,
                        bodies: bodies_of(part.shape, round)?,
                    });
                }
                children.extend(part.places.iter().map(|&place| Placed {
                    name: part.name.clone(),
                    place,
                    node: Node::Shape(shape),
                }));
            }
            StepChild::Group(group, place) => {
                children.extend(node_of(group, round, shapes)?.map(|node| Placed {
                    name: group.name.clone(),
                    place: *place,
                    node,
                }));
            }
        }
    }
    let name = group.name.clone();
    Ok((!children.is_empty()).then_some(Node::Group { name, children }))
}

fn bodies_of(paint: &Painted, round: RoundFaces) -> Result<Vec<Body>, StepWriteError> {
    let solid = paint.solid();
    // the bodies of a solid keep the numbers of its faces
    let mut colors: Table<FaceNumber, Option<Color>> = Table::filled(solid.face_count(), None);
    let shown = paint.triangle_colors();
    for (t, &face) in solid.face_numbers().numbered() {
        colors[face] = shown[t];
    }
    in_parallel(&solid.bodies()?, |body| Body::of(body, &colors, round))
        .into_iter()
        .collect()
}

impl Body {
    fn of(
        solid: &Solid,
        colors: &Table<FaceNumber, Option<Color>>,
        round: RoundFaces,
    ) -> Result<Self, StepWriteError> {
        // the flat faces also tell a wall that is too thin, which no form of the file can have
        let flat = FlatBody::of(solid, colors)?;
        let rounds = Rounds::of(solid, colors, round)?;
        Ok(Self { flat, rounds })
    }

    pub(super) fn shown(&self, form: StepForm) -> Shown<'_> {
        match (&self.rounds, form) {
            (Rounds::Exact(body), StepForm::Edges) => Shown::Exact(body),
            _ => Shown::Flat(&self.flat),
        }
    }

    fn curved(&self, form: StepForm) -> CurvedFaces {
        match (&self.rounds, form) {
            (Rounds::Exact(body), StepForm::Edges) => body.curved,
            (Rounds::Exact(body), StepForm::Corners) => CurvedFaces {
                exact: 0,
                facets: body.curved.exact + body.curved.facets,
            },
            (&Rounds::Facets(facets), _) => CurvedFaces { exact: 0, facets },
        }
    }
}

impl Shown<'_> {
    fn face_count(&self) -> usize {
        match self {
            Self::Flat(b) => b.outside.len() + b.hollows.iter().map(Vec::len).sum::<usize>(),
            Self::Exact(b) => b.body.faces.len(),
        }
    }

    pub(super) fn has_hollows(&self) -> bool {
        match self {
            Self::Flat(b) => !b.hollows.is_empty(),
            Self::Exact(b) => b.shells.len() > 1,
        }
    }

    fn off(&self) -> f64 {
        match self {
            Self::Flat(b) => b.off,
            Self::Exact(b) => b.off,
        }
    }

    /// The color that all faces have, if they have one
    pub(super) fn only_color(&self) -> Option<Color> {
        fn only(mut colors: impl Iterator<Item = Option<Color>>) -> Option<Color> {
            let first = colors.next()??;
            colors.all(|c| c == Some(first)).then_some(first)
        }
        match self {
            Self::Flat(b) => {
                let faces = b.outside.iter().chain(b.hollows.iter().flatten());
                only(faces.map(|f: &FlatFace| f.color))
            }
            Self::Exact(b) => only(b.colors.iter().copied()),
        }
    }
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{BoxPosition, ORIGIN, RingOptions, block, sphere, v3};

    use super::*;

    fn written(name: &str, s: &Solid, most: usize) -> StepFile {
        let name: PartName = name.parse().unwrap();
        let shape = s.painted();
        let part = StepPart {
            name: name.clone(),
            shape: &shape,
            places: vec![Placement::STILL],
        };
        let children = vec![StepChild::Part(part)];
        write_within(&StepGroup { name, children }, RoundFaces::Facets, most).unwrap()
    }

    fn brick(x: f64, y: f64, z: f64, at: V3) -> Solid {
        block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
    }

    #[test]
    fn parts_with_very_many_facets_get_the_short_form() {
        let ball = sphere(5.0, RingOptions::default()).unwrap();
        let long = written("ball", &ball, MOST_LONG);
        let short = written("ball", &ball, long.text.len() - 1);
        assert_eq!(long.form, StepForm::Edges);
        assert_eq!(short.form, StepForm::Corners);
        assert_eq!(long.faces, short.faces);
        assert!(2 * short.text.len() < long.text.len());
    }

    #[test]
    fn the_short_form_of_a_box_is_a_text_that_other_programs_read_right() {
        let f = written("box", &brick(1.0, 2.0, 3.0, ORIGIN), 0);
        // Open CASCADE reads a solid of 6 mm³ from this text. Line 18 is the first after the units,
        // the product and the origin
        let lines: Vec<&str> = f.text().lines().skip(24).take(46).collect();
        let wanted = include_str!("write/short_box.txt");
        assert_eq!(lines, wanted.lines().collect::<Vec<_>>());
    }

    #[test]
    fn hollows_stay_hollow_in_the_short_form() {
        let inside = brick(8.0, 8.0, 8.0, v3(1.0, 1.0, 1.0));
        let shell = brick(10.0, 10.0, 10.0, ORIGIN).cut(&inside).unwrap();
        let f = written("shell", &shell, 0);
        // Open CASCADE reads a solid of 488 mm³ from these lines, and one of 1000 mm³ when
        // `FACETED_BREP` is among them
        for (kind, count) in [
            ("=POLY_LOOP(", 12),
            ("=CLOSED_SHELL(", 2),
            ("=ORIENTED_CLOSED_SHELL(", 1),
            ("=BREP_WITH_VOIDS(", 1),
            ("=SHAPE_REPRESENTATION(", 1),
            ("FACETED_BREP", 0),
        ] {
            assert_eq!(f.text().matches(kind).count(), count, "{kind}");
        }
    }
}
