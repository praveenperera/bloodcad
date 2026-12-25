//! Solids with colors and tags on their faces

use std::sync::Arc;

use feruscad_kernel::{self as kernel, PaintError};
use feruscad_units::Area;

use crate::face::{Face, Faces};
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::filament::Color;
use crate::place::Move;
use crate::solid::Solid;

/// A solid with a color of its own, and colors and tags on its faces
///
/// Moves, joins and cuts carry both along. A tag is a name of a face as
/// [`Solid::with_faces_named`] gives it, but several faces can share one
#[derive(Clone, Debug)]
pub struct Painted(Arc<kernel::Painted>);

impl From<kernel::Painted> for Painted {
    fn from(painted: kernel::Painted) -> Self {
        Self(Arc::new(painted))
    }
}

impl From<&Solid> for Painted {
    /// The solid without any color
    fn from(solid: &Solid) -> Self {
        solid.painted()
    }
}

impl From<&Painted> for Painted {
    fn from(painted: &Painted) -> Self {
        painted.clone()
    }
}

impl From<Color> for kernel::Color {
    fn from(c: Color) -> Self {
        let Color { red, green, blue } = c;
        Self { red, green, blue }
    }
}

impl From<kernel::Color> for Color {
    fn from(c: kernel::Color) -> Self {
        Self::rgb(c.red, c.green, c.blue)
    }
}

impl Solid {
    /// The solid without any color yet
    pub fn painted(&self) -> Painted {
        self.0.painted().into()
    }
}

impl Painted {
    pub(crate) fn kernel(&self) -> &kernel::Painted {
        &self.0
    }

    /// The solid without its colors
    pub fn solid(&self) -> Solid {
        self.0.solid().clone().into()
    }

    /// The color of the whole solid, if it has one
    pub fn color(&self) -> Option<Color> {
        self.0.color().map(Color::from)
    }

    /// Colors the whole solid. Faces with a color of their own keep it
    #[must_use]
    pub fn with_color(&self, color: Color) -> Self {
        self.0.with_color(color.into()).into()
    }

    /// Colors some faces. Find them on [`Painted::solid`]
    pub fn with_face_color(&self, faces: impl Into<Faces>, color: Color) -> Result<Self> {
        let made = self.0.with_face_color(&faces.into().0, color.into());
        made.map(Self::from).map_err(|e| refused("face color", e))
    }

    /// Names some faces, which can have several tags. Find them on [`Painted::solid`]
    pub fn with_tag(&self, faces: impl Into<Faces>, tag: &str) -> Result<Self> {
        let made = self.0.with_tag(&faces.into().0, tag);
        made.map(Self::from).map_err(|e| refused("tag", e))
    }

    /// The color that a face has of its own. Fails with `several` when parts of it differ
    pub fn face_color(&self, face: &Face) -> Result<Option<Color>> {
        let color = self.0.face_color(&face.0);
        color
            .map(|c| c.map(Color::from))
            .map_err(|e| refused("face color", e))
    }

    /// The tags and names that a whole face has, in alphabetical order
    pub fn face_tags(&self, face: &Face) -> Result<Vec<String>> {
        let tags = self.0.face_tags(&face.0);
        let tags = tags.map_err(|e| refused("tag", e))?;
        Ok(tags.iter().map(|t| t.to_string()).collect())
    }

    /// The faces with a tag, for a step on [`Painted::solid`]
    pub fn faces_tagged(&self, tag: &str) -> Result<Faces> {
        let faces = self.0.faces_tagged(tag);
        faces
            .map(|f| Faces(Arc::new(f)))
            .map_err(|e| refused(&format!("tag {tag}"), e))
    }

    /// The faces that show a color, for a step on [`Painted::solid`]
    pub fn faces_colored(&self, color: Color) -> Result<Faces> {
        let faces = self.0.faces_colored(color.into());
        faces
            .map(|f| Faces(Arc::new(f)))
            .map_err(|e| refused(&format!("color {color}"), e))
    }

    /// Adds a note to a tag, such as its material, or replaces the one with the same key
    pub fn with_tag_note(&self, tag: &str, key: &str, value: &str) -> Result<Self> {
        let made = self.0.with_tag_note(tag, key, value);
        made.map(Self::from).map_err(|e| refused("tag", e))
    }

    /// The note of a tag under a key
    pub fn tag_note(&self, tag: &str, key: &str) -> Option<&str> {
        self.0.tag_note(tag, key)
    }

    /// The area of triangles that show their color past the border of their face, or zero
    ///
    /// The shape is right either way. It happens at most where flush faces were joined after a turn,
    /// so join first and turn afterward
    pub fn unsure_area(&self) -> Area {
        Area::mm2(self.0.unsure_area())
    }

    /// Moves, turns, mirrors or stretches it with its colors and tags
    pub fn moved(&self, by: impl Into<Move>) -> Result<Self> {
        self.0.moved(by.into().0).step("move").map(Self::from)
    }

    /// Everything in either solid. Every face keeps its look, and flush ones look like the first
    pub fn join(&self, other: &Self) -> Result<Self> {
        self.0.union(&other.0).step("join").map(Self::from)
    }

    /// What is left of it without the other. The new faces look like the tool
    pub fn cut(&self, tool: &Self) -> Result<Self> {
        self.0.cut(&tool.0).step("cut").map(Self::from)
    }

    /// Everything that is in both. Flush faces look like the first
    pub fn common(&self, other: &Self) -> Result<Self> {
        self.0
            .intersect(&other.0)
            .step("common part")
            .map(Self::from)
    }
}

fn refused(step: &str, e: PaintError) -> Fault {
    let (code, hint) = match e {
        PaintError::BadColor => (FaultCode::OutOfRange, "use a color such as #1E90FF"),
        PaintError::BadTag => (FaultCode::BadName, "use a tag with at least one letter"),
        PaintError::Foreign => (
            FaultCode::WrongSolid,
            "find the face on `solid()` of the painted solid",
        ),
        PaintError::NotFound => (
            FaultCode::NotFound,
            "look at the tags or colors of the faces first",
        ),
        PaintError::Several => (
            FaultCode::Several,
            "ask for `faces_colored` instead, or give the whole face one color",
        ),
    };
    Fault::new(code, step, e.to_string()).hint(hint)
}
