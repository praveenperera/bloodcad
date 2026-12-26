//! Points, vectors and moves whose type says in which coordinate frame they are
//!
//! The same three lengths are one place in a part and another one in the finished object. Units cannot
//! tell them apart, and these types can: only a [`FrameMove`] leads from one frame to the other
//!
//! ```
//! use feruscad::{AssemblyFrame, Part, PartFrame, Point3, PointIn, Solid, mm};
//!
//! # fn main() -> feruscad::Result<()> {
//! let cube = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN)?;
//! let motor = Part::new("motor", &cube)?.with_place((mm(100.0), mm(0.0), mm(0.0)))?;
//! let shaft = PointIn::<PartFrame>::new((mm(0.0), mm(0.0), mm(5.0)));
//! let hole = PointIn::<AssemblyFrame>::new((mm(100.0), mm(0.0), mm(8.0)));
//! let gap = motor.to_assembly_frame().apply_point(shaft).distance_to(hole);
//! assert_eq!(gap, mm(3.0));
//! # Ok(())
//! # }
//! ```
//!
//! Points of two frames have no distance and no difference:
//!
//! ```compile_fail,E0308
//! # use feruscad::{AssemblyFrame, PartFrame, Point3, PointIn};
//! let shaft = PointIn::<PartFrame>::new(Point3::ORIGIN);
//! let hole = PointIn::<AssemblyFrame>::new(Point3::ORIGIN);
//! let gap = shaft.distance_to(hole);
//! ```
//!
//! ```compile_fail,E0277
//! # use feruscad::{AssemblyFrame, PartFrame, Point3, PointIn};
//! let shaft = PointIn::<PartFrame>::new(Point3::ORIGIN);
//! let hole = PointIn::<AssemblyFrame>::new(Point3::ORIGIN);
//! let way = hole - shaft;
//! ```
//!
//! A move goes on only from the frame where the one before it ends:
//!
//! ```compile_fail,E0308
//! # use feruscad::{AssemblyFrame, BedFrame, FrameMove, Move, PartFrame};
//! # fn main() -> feruscad::Result<()> {
//! let place = FrameMove::<PartFrame, AssemblyFrame>::new(Move::NONE)?;
//! let print = FrameMove::<PartFrame, BedFrame>::new(Move::NONE)?;
//! let both = place.then(print);
//! # Ok(())
//! # }
//! ```
//!
//! It takes only what is in the frame where it starts:
//!
//! ```compile_fail,E0308
//! # use feruscad::{AssemblyFrame, FrameMove, Move, PartFrame, Point3, PointIn};
//! # fn main() -> feruscad::Result<()> {
//! let place = FrameMove::<PartFrame, AssemblyFrame>::new(Move::NONE)?;
//! let hole = PointIn::<AssemblyFrame>::new(Point3::ORIGIN);
//! let twice = place.apply_point(hole);
//! # Ok(())
//! # }
//! ```
//!
//! And no point gets another frame by being wrapped again:
//!
//! ```compile_fail,E0277
//! # use feruscad::{AssemblyFrame, PartFrame, Point3, PointIn};
//! let shaft = PointIn::<PartFrame>::new(Point3::ORIGIN);
//! let hole = PointIn::<AssemblyFrame>::new(shaft);
//! ```

#[cfg(test)]
mod tests;

use std::any::type_name;
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Add, Mul, Neg, Sub};

use feruscad_kernel::{Affine, ORIGIN, Placement, PlacementError, V3};
use feruscad_units::{Area, Length, Typed};

use crate::assembly::Assembly;
use crate::fault::{Fault, FaultCode, Result};
use crate::part::Part;
use crate::piece::undone;
use crate::place::Move;
use crate::point::Point3;

/// A coordinate frame, as a type that no value needs
///
/// Give a part or a group a frame of its own, so that its points do not mix with those of another one:
///
/// ```
/// use feruscad::{Frame, Point3, PointIn};
///
/// struct MotorFrame;
/// impl Frame for MotorFrame {}
///
/// let shaft = PointIn::<MotorFrame>::new(Point3::ORIGIN);
/// ```
pub trait Frame {}

/// Where a part is modeled, before it moves to its place in the finished object or to the bed
///
/// All parts share this type. Where the points of several parts meet, a [`Frame`] for each one keeps them
/// apart, and [`FrameMove::for_part`] leads out of it
#[derive(Clone, Copy, Debug)]
pub enum PartFrame {}

/// The finished object, with each part in its place
#[derive(Clone, Copy, Debug)]
pub enum AssemblyFrame {}

/// A part the way it prints, with its lowest point on z = 0. The layout of the plate comes after this
///
/// Each part has its own, as two parts do not know where the other one prints
#[derive(Clone, Copy, Debug)]
pub enum BedFrame {}

impl Frame for PartFrame {}
impl Frame for AssemblyFrame {}
impl Frame for BedFrame {}

// Using each tag as both input and output keeps it invariant without owning it.
type InvariantPair<A, B> = PhantomData<fn(A, B) -> (A, B)>;

/// A place in the frame `F`
///
/// Even shortening a lifetime in the frame would change which points can mix:
///
/// ```compile_fail
/// use feruscad::{Frame, PointIn};
///
/// struct Scoped<'a>(&'a ());
/// impl Frame for Scoped<'_> {}
///
/// fn mix<'a: 'b, 'b>(point: PointIn<Scoped<'a>>, take: fn(PointIn<Scoped<'b>>)) {
///     take(point);
/// }
/// ```
pub struct PointIn<F: Frame> {
    at: V3,
    frame: PhantomData<fn(F) -> F>,
}

/// The way from one place to another in the frame `F`. It has a length and a direction, and no place
///
/// `Q` is what it measures along each axis. That is an area for the [`cross`](Self::cross) product of two
/// ways, and a length everywhere else
pub struct VectorIn<F: Frame, Q: Typed = Length> {
    by: V3,
    frame: InvariantPair<F, Q>,
}

/// The way from the frame `A` to the frame `B`. It only turns and moves, so all sizes stay
pub struct FrameMove<A: Frame, B: Frame> {
    map: Affine,
    frames: InvariantPair<A, B>,
}

/// Values that are copied and compared by their numbers. A derive would ask the same of the frame, which
/// is never there
macro_rules! by_numbers {
    ($($name:ident<$($tag:ident: $bound:ident),+>($numbers:ident);)+) => {$(
        impl<$($tag: $bound),+> Clone for $name<$($tag),+> {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<$($tag: $bound),+> Copy for $name<$($tag),+> {}

        impl<$($tag: $bound),+> PartialEq for $name<$($tag),+> {
            fn eq(&self, other: &Self) -> bool {
                self.$numbers == other.$numbers
            }
        }
    )+};
}

by_numbers! {
    PointIn<F: Frame>(at);
    VectorIn<F: Frame, Q: Typed>(by);
    FrameMove<A: Frame, B: Frame>(map);
}

impl<F: Frame> PointIn<F> {
    /// Where the axes of the frame meet
    pub const ORIGIN: Self = Self::of(ORIGIN);

    /// Says that a point is in this frame. Nothing checks that
    pub fn new(at: impl Into<Point3>) -> Self {
        Self::of(at.into().into())
    }

    const fn of(at: V3) -> Self {
        Self {
            at,
            frame: PhantomData,
        }
    }

    /// The point without its frame, for calls that take any
    pub fn point(self) -> Point3 {
        self.at.into()
    }

    /// The same as [`point`](Self::point), by the name that all three types have
    pub fn into_raw(self) -> Point3 {
        self.point()
    }

    /// The distance to another point of this frame
    pub fn distance_to(self, other: Self) -> Length {
        (self - other).len()
    }
}

impl<F: Frame> VectorIn<F> {
    /// Says that the way from the origin to a point is one in this frame. Nothing checks that
    pub fn new(by: impl Into<Point3>) -> Self {
        Self::of(by.into().into())
    }

    /// The vector without its frame, for calls that take any
    pub fn into_raw(self) -> Point3 {
        self.by.into()
    }

    /// The product of both lengths and the cosine between them
    pub fn dot(self, other: Self) -> Area {
        Area::from_stored(self.by.dot(other.by))
    }

    /// The vector at right angles to both, whose length is the area of the parallelogram between them.
    /// Seen from its tip, the turn from this one to the other is counterclockwise
    pub fn cross(self, other: Self) -> VectorIn<F, Area> {
        VectorIn::of(self.by.cross(other.by))
    }
}

impl<F: Frame, Q: Typed> VectorIn<F, Q> {
    const fn of(by: V3) -> Self {
        Self {
            by,
            frame: PhantomData,
        }
    }

    /// How much of it goes along x, y and z
    pub fn components(self) -> [Q; 3] {
        [self.by.x, self.by.y, self.by.z].map(Q::from_stored)
    }

    /// How long it is
    pub fn len(self) -> Q {
        Q::from_stored(self.by.len())
    }
}

impl<F: Frame> Sub for PointIn<F> {
    type Output = VectorIn<F>;
    fn sub(self, from: Self) -> VectorIn<F> {
        VectorIn::of(self.at - from.at)
    }
}

impl<F: Frame> Add<VectorIn<F>> for PointIn<F> {
    type Output = Self;
    fn add(self, by: VectorIn<F>) -> Self {
        Self::of(self.at + by.by)
    }
}

impl<F: Frame> Sub<VectorIn<F>> for PointIn<F> {
    type Output = Self;
    fn sub(self, by: VectorIn<F>) -> Self {
        Self::of(self.at - by.by)
    }
}

impl<F: Frame, Q: Typed> Add for VectorIn<F, Q> {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::of(self.by + other.by)
    }
}

impl<F: Frame, Q: Typed> Sub for VectorIn<F, Q> {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::of(self.by - other.by)
    }
}

impl<F: Frame, Q: Typed> Neg for VectorIn<F, Q> {
    type Output = Self;
    fn neg(self) -> Self {
        Self::of(-self.by)
    }
}

impl<F: Frame, Q: Typed> Mul<f64> for VectorIn<F, Q> {
    type Output = Self;
    fn mul(self, times: f64) -> Self {
        Self::of(self.by * times)
    }
}

impl<A: Frame, B: Frame> FrameMove<A, B> {
    /// Says that a move leads from `A` to `B`. It may only turn and move, and no farther than 1 km
    pub fn new(by: impl Into<Move>) -> Result<Self> {
        let place = Placement::new(by.into().0).map_err(|e| {
            let (code, hint) = match e {
                PlacementError::OutOfReach => (
                    FaultCode::OutOfReach,
                    "use finite coordinates within 1 km of the origin on each axis",
                ),
                PlacementError::NotRigid => (
                    FaultCode::BadPlace,
                    "mirror or stretch the solid first, with `moved`",
                ),
            };
            Fault::new(code, "frame", e.to_string()).hint(hint)
        })?;
        Ok(Self::of(place.map()))
    }

    const fn of(map: Affine) -> Self {
        Self {
            map,
            frames: PhantomData,
        }
    }

    /// The move without its frames, for calls such as [`Solid::moved`](crate::Solid::moved)
    pub fn into_raw(self) -> Move {
        Move(self.map)
    }

    /// This move first, and then one that starts where it ends
    #[must_use]
    pub fn then<C: Frame>(self, next: FrameMove<B, C>) -> FrameMove<A, C> {
        FrameMove::of(self.map.then(next.map))
    }

    /// The way back
    #[must_use]
    pub fn inverse(self) -> FrameMove<B, A> {
        FrameMove::of(undone(self.map))
    }

    /// Where a place of `A` is in `B`
    pub fn apply_point(self, at: PointIn<A>) -> PointIn<B> {
        PointIn::of(self.map.point(at.at))
    }

    /// The same way seen from `B`. It turns, and does not move, as it has no place
    pub fn apply_vector<Q: Typed>(self, by: VectorIn<A, Q>) -> VectorIn<B, Q> {
        VectorIn::of(self.map.vector(by.by))
    }
}

impl<B: Frame> FrameMove<PartFrame, B> {
    /// The same move for a part whose frame has a type of its own
    ///
    /// ```
    /// use feruscad::{AssemblyFrame, Frame, FrameMove, Part, Point3, Solid, mm};
    ///
    /// struct MotorFrame;
    /// impl Frame for MotorFrame {}
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let motor = Part::new("motor", &Solid::cylinder(mm(4.0), mm(10.0), Point3::ORIGIN)?)?;
    /// let place: FrameMove<MotorFrame, AssemblyFrame> = motor.to_assembly_frame().for_part();
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn for_part<F: Frame>(self) -> FrameMove<F, B> {
        FrameMove::of(self.map)
    }
}

/// The name of a frame without the modules around it, for a person who debugs
fn name_of<F: Frame>() -> &'static str {
    let full = type_name::<F>();
    let outer = full.split_once('<').map_or(full, |(name, _)| name);
    match outer.rfind("::") {
        Some(index) => &full[index + 2..],
        None => full,
    }
}

impl<F: Frame> fmt::Debug for PointIn<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PointIn<{}>{}", name_of::<F>(), self.point())
    }
}

impl<F: Frame, Q: Typed> fmt::Debug for VectorIn<F, Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x, y, z] = self.components();
        write!(f, "VectorIn<{}>({x}, {y}, {z})", name_of::<F>())
    }
}

impl<A: Frame, B: Frame> fmt::Debug for FrameMove<A, B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = format!("FrameMove<{}, {}>", name_of::<A>(), name_of::<B>());
        f.debug_tuple(&name).field(&self.map).finish()
    }
}

impl Part {
    /// The way from where it is modeled to its place in the finished object, which
    /// [`with_place`](Self::with_place) sets
    pub fn to_assembly_frame(&self) -> FrameMove<PartFrame, AssemblyFrame> {
        FrameMove::of(self.options().place.0)
    }

    /// The way from where it is modeled to the bed: the turn of [`with_print`](Self::with_print) or
    /// [`with_bed`](Self::with_bed), and then straight up or down until its lowest point is on z = 0
    ///
    /// It turns the whole part to find that point, so keep the answer. Each piece of a split part lies on
    /// the bed in its own way, so there is no one frame and this is refused
    pub fn to_bed_frame(&self) -> Result<FrameMove<PartFrame, BedFrame>> {
        if self.cut().is_some() {
            let reason = "each piece of a split part lies on the bed in its own way";
            let subject = format!("part {}, bed", self.name());
            let fault = Fault::new(FaultCode::BadOptions, subject, reason);
            return Err(fault.hint("ask a part that is not split"));
        }
        let to_bed = self.way_to_bed();
        to_bed
            .map(FrameMove::of)
            .map_err(|e| e.about(format!("part {}", self.name())))
    }

    /// The way from its place in the finished object to the bed. The same rules hold as for
    /// [`to_bed_frame`](Self::to_bed_frame)
    pub fn assembly_to_bed_frame(&self) -> Result<FrameMove<AssemblyFrame, BedFrame>> {
        Ok(self
            .to_assembly_frame()
            .inverse()
            .then(self.to_bed_frame()?))
    }
}

impl Assembly {
    /// The way from where a part or a group with this name is modeled to its place in the finished object
    ///
    /// It is that of [`place_of`](Self::place_of), and the parts of [`parts`](Self::parts) have the same
    pub fn to_assembly_frame(&self, name: &str) -> Result<FrameMove<PartFrame, AssemblyFrame>> {
        Ok(FrameMove::of(self.place_of(name)?.0))
    }
}
