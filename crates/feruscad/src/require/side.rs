//! What a fit is about: a whole part, a piece or a loose pin of a split one, or one body of a part
//! that prints in place

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::item::{PartItem, Which};
use crate::name::Name;
use crate::part::Part;
use crate::point::Point3;
use crate::text::point_text;

/// How deep in a body the point that names it has to be, in mm. The numbers of a file move the
/// surface by less, so the point is in the same body there
const WELL_INSIDE: f64 = 0.001;

/// One of the two things that meet in a fit: a part, a piece or a loose pin of a split one, which
/// [`Part::piece`] and [`Part::pin`] name, or one body of a part that prints in place, which
/// [`Part::body_at`] names
///
/// It is no more than a name, so a design takes it for its own part of that name
#[derive(Clone, Debug, PartialEq)]
pub struct FitSide {
    pub(crate) item: PartItem,
    pub(crate) body: Option<BodyPoint>,
}

/// One body among several of a part
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BodyPoint {
    /// Well inside of it, where the part goes in the finished object
    pub(crate) inside: Point3,
    /// Its row among the bodies of the part that made this
    row: usize,
}

impl FitSide {
    /// The name of the part
    pub fn part(&self) -> &Name {
        self.item.part()
    }

    /// What it is, or what the body is one of
    pub fn item(&self) -> &PartItem {
        &self.item
    }

    /// The point that names the body, or none for all of it
    pub fn inside(&self) -> Option<Point3> {
        self.body.map(|body| body.inside)
    }

    /// Whether it is more than the name of a part, so that only the part can tell what it is
    pub(super) fn is_inside_part(&self) -> bool {
        self.body.is_some() || self.item.which() != Which::Whole
    }

    /// Which body of the part this is, or none for the whole part
    pub(super) fn row(&self) -> Option<usize> {
        self.body.map(|body| body.row)
    }
    /// The same for a part of a design, whose body may be another one than when the side was made
    pub(super) fn of(&self, part: &Part) -> Result<Self> {
        match self.body {
            None => self.item.of(part).map(Self::from),
            Some(body) => part.body_at(body.inside),
        }
    }

    /// Fails for two that are the same thing, or a thing and a part of it
    pub(super) fn differs_from(&self, other: &Self) -> Result<()> {
        if self.part() != other.part() {
            return Ok(());
        }
        let is_cut = |side: &Self| side.item.which() != Which::Whole;
        let reason = match (self.body, other.body) {
            (Some(one), Some(two)) if one.row != two.row => return Ok(()),
            (Some(_), Some(_)) => "both points are in the same body",
            _ if is_cut(self) && is_cut(other) => {
                if self.item != other.item {
                    return Ok(());
                }
                "both sides are the same piece or pin"
            }
            _ => {
                "a fit is between two different parts, two bodies of one part that prints in place, which `body_at` names, or two pieces or loose pins of a split one, which `piece` and `pin` name"
            }
        };
        let subject = format!("part {}", self.part());
        Err(Fault::new(FaultCode::BadOptions, subject, reason))
    }
}

impl From<&Part> for FitSide {
    fn from(part: &Part) -> Self {
        PartItem::from(part).into()
    }
}

impl From<PartItem> for FitSide {
    fn from(item: PartItem) -> Self {
        Self { item, body: None }
    }
}

impl From<&PartItem> for FitSide {
    fn from(item: &PartItem) -> Self {
        item.clone().into()
    }
}

impl From<&Self> for FitSide {
    fn from(side: &Self) -> Self {
        side.clone()
    }
}

impl Digested for FitSide {
    fn digest_into(&self, d: &mut Digester) {
        let Self { item, body } = self;
        match body {
            // a side without a body has the digest that it had before a fit could name one
            None => item.digest_into(d),
            // no part has a name with a space. The row follows from the part and the point
            Some(BodyPoint { inside, row: _ }) => {
                d.text("body at");
                d.all(&[item, inside]);
            }
        }
    }
}

impl Part {
    /// One body of a part that prints in place, such as a leaf of a hinge, for a fit
    ///
    /// The point lies 0.001 mm or deeper in that body, where the part goes in the finished object.
    /// Bodies that lie on each other print as one
    ///
    /// ```
    /// use feruscad::{Clearance, Part, PartFit, Point3, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let at = |x: f64| Point3::new(mm(x), mm(0.0), mm(0.0));
    /// let leaf = |x: f64| Solid::block(mm(20.0), mm(10.0), mm(4.0), at(x));
    /// let hinge = Part::new("hinge", &leaf(-10.2)?.join(&leaf(10.2)?)?)?.with_pieces(2)?;
    /// let (left, right) = (hinge.body_at(at(-10.0))?, hinge.body_at(at(10.0))?);
    /// PartFit::clearance(left, right, Clearance::new(mm(0.4))?)?;
    /// // nothing is in the middle
    /// assert!(hinge.body_at(at(0.0)).is_err());
    /// # Ok(())
    /// # }
    /// ```
    pub fn body_at(&self, inside: impl Into<Point3>) -> Result<FitSide> {
        let inside = inside.into();
        let bodies = self.placed_bodies()?;
        let is_in = |body: &feruscad_kernel::Solid| {
            let at = inside.into();
            body.contains(at) && body.distance_to(at) >= WELL_INSIDE
        };
        let rows: Vec<usize> = (0..bodies.len())
            .filter(|&row| is_in(&bodies[row]))
            .collect();
        let [row] = rows[..] else {
            let reason = format!(
                "{} of its {} bodies have the point {} in them",
                rows.len(),
                bodies.len(),
                point_text(inside.into())
            );
            let subject = format!("part {}", self.name());
            let fault = Fault::new(FaultCode::NotFound, subject, reason);
            return Err(fault.hint(
                "give a point well inside of one body, where the part goes in the finished object",
            ));
        };
        Ok(FitSide {
            item: self.into(),
            body: Some(BodyPoint { inside, row }),
        })
    }
}
