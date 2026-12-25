//! What prints as one object: a whole part, or a piece or a loose pin of a split one

use std::fmt;

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;

/// One object that prints, for a fit: a whole part, or one piece or loose pin of a split part, which
/// [`Part::piece`] and [`Part::pin`] name
///
/// It is no more than a name, so a design takes it for that of its own part
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartItem {
    part: Name,
    which: Which,
}

/// Which object of a part it is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    /// All of a part that is not split
    Whole,
    /// The piece with this number, counting from 1
    Piece(usize),
    /// The loose pin with this number, counting from 1
    Pin(usize),
}

impl PartItem {
    pub(crate) fn whole(part: Name) -> Self {
        Self {
            part,
            which: Which::Whole,
        }
    }

    pub(crate) fn numbered(part: Name, which: Which) -> Result<Self> {
        let item = Self { part, which };
        // check the numbered file name up front so it can never fail later or fall back to `part`
        if !matches!(which, Which::Whole) {
            Name::new(&item.to_string())?;
        }
        Ok(item)
    }

    /// The name of the part
    pub fn part(&self) -> &Name {
        &self.part
    }

    pub(crate) fn which(&self) -> Which {
        self.which
    }

    /// Its name in the files and the report, such as `beam-1` or `beam-pin-1`
    pub(crate) fn name(&self) -> Name {
        match self.which {
            Which::Whole => self.part.clone(),
            Which::Piece(_) | Which::Pin(_) => {
                Name::new(&self.to_string()).expect("PartItem checks its name when created")
            }
        }
    }

    /// The same for a part of a design, which may not be split any more
    pub(crate) fn of(&self, part: &Part) -> Result<Self> {
        match self.which {
            Which::Whole => Ok(self.clone()),
            Which::Piece(number) => part.piece(number),
            Which::Pin(number) => part.pin(number),
        }
    }
}

impl fmt::Display for PartItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let part = &self.part;
        match self.which {
            Which::Whole => write!(f, "{part}"),
            Which::Piece(number) => write!(f, "{part}-{number}"),
            Which::Pin(number) => write!(f, "{part}-pin-{number}"),
        }
    }
}

impl From<&Part> for PartItem {
    fn from(part: &Part) -> Self {
        Self::whole(part.name().clone())
    }
}

impl From<&Self> for PartItem {
    fn from(item: &Self) -> Self {
        item.clone()
    }
}

impl Digested for PartItem {
    fn digest_into(&self, d: &mut Digester) {
        let Self { part, which } = self;
        // a whole part has the digest that it had before a fit could name a piece, and no part has a
        // name with a space
        match which {
            Which::Whole => part.digest_into(d),
            Which::Piece(number) => {
                d.text("piece of");
                d.all(&[part, number]);
            }
            Which::Pin(number) => {
                d.text("pin of");
                d.all(&[part, number]);
            }
        }
    }
}

impl Part {
    /// One piece of a [`split`](Part::split) part, for a fit. The first one has the number 1 and
    /// `name-1` as its name in the files
    ///
    /// A number that is larger than the count of pieces fails when the design is judged, as only the
    /// cut tells how many there are
    ///
    /// ```
    /// use feruscad::{Direction, Fit, Joint, Part, PartFit, Point3, Seam, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let block = |x: f64, z: f64, long: f64| {
    ///     Solid::block(mm(long), mm(20.0), mm(10.0), Point3::new(mm(x), mm(0.0), mm(z)))
    /// };
    /// let whole = block(0.0, 0.0, 400.0)?;
    /// let beam = Part::split("beam", &whole, Seam::evenly(&whole, Direction::X, 2, Joint::Flat)?)?;
    /// let clip = Part::new("clip", &block(100.0, 10.0, 30.0)?)?;
    /// // the clip lies on the second half of the beam
    /// PartFit::rests_on(&clip, beam.piece(2)?)?;
    /// PartFit::clearance(&clip, beam.piece(2)?, Fit::Sliding)?;
    /// // a part that is not split has no pieces
    /// assert!(clip.piece(1).is_err());
    /// # Ok(())
    /// # }
    /// ```
    pub fn piece(&self, number: usize) -> Result<PartItem> {
        self.item("piece", number, Which::Piece(number))
    }

    /// One loose pin of a [`split`](Part::split) part, for a fit. The first one has the number 1 and
    /// `name-pin-1` as its name in the files
    ///
    /// [`Pins::fixed`](crate::Pins) pins belong to a piece and have no number
    pub fn pin(&self, number: usize) -> Result<PartItem> {
        self.item("pin", number, Which::Pin(number))
    }

    fn item(&self, what: &str, number: usize, which: Which) -> Result<PartItem> {
        let fault = |code, reason| Fault::new(code, format!("part {}", self.name()), reason);
        if self.cut().is_none() {
            let reason = format!("it is one piece without a seam, so it has no {what} {number}");
            let fault = fault(FaultCode::BadOptions, reason);
            return Err(fault.hint("name the part itself"));
        }
        if number == 0 {
            let reason = format!("each {what} has a number, and the first one is 1");
            return Err(fault(FaultCode::OutOfRange, reason));
        }
        PartItem::numbered(self.name().clone(), which)
    }
}
