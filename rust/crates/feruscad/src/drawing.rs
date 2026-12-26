//! Closed outlines, and areas with holes

use std::sync::Arc;

use feruscad_kernel::{
    self as kernel, Affine2, CornerCut, CornerJoin, RectanglePosition, Tolerance, V2,
};
use feruscad_units::{Angle, Area, Length, Typed};

use crate::bounds::Bounds2;
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::place::{Axis, Plane};
use crate::point::Point2;
use crate::solid::Solid;
use crate::wire::Wire;

/// One closed outline that does not cross or touch itself
#[derive(Clone, Debug, PartialEq)]
pub struct Loop(pub(crate) Arc<kernel::Profile>);

impl Loop {
    pub(crate) fn of_kernel(outline: kernel::Loop, step: &str) -> Result<Self> {
        kernel::Profile::new(outline)
            .step(step)
            .map(|p| Self(Arc::new(p)))
    }

    /// Straight lines from corner to corner, in either direction
    pub fn polygon(corners: &[Point2]) -> Result<Self> {
        let corners: Vec<V2> = corners.iter().map(|&p| p.into()).collect();
        Self::of_kernel(kernel::Loop::polygon(&corners).step("polygon")?, "polygon")
    }

    /// A rectangle around the origin
    pub fn rectangle(width: Length, height: Length) -> Result<Self> {
        let made =
            kernel::Loop::rectangle(width.in_mm(), height.in_mm(), RectanglePosition::default());
        Self::of_kernel(made.step("rectangle")?, "rectangle")
    }

    /// A rectangle around the origin with round corners
    pub fn rounded_rectangle(width: Length, height: Length, radius: Length) -> Result<Self> {
        let made = kernel::Loop::rounded_rectangle(
            width.in_mm(),
            height.in_mm(),
            radius.in_mm(),
            RectanglePosition::default(),
        );
        Self::of_kernel(made.step("rounded rectangle")?, "rounded rectangle")
    }

    /// A circle around the origin
    pub fn circle(radius: Length) -> Result<Self> {
        Self::of_kernel(
            kernel::Loop::circle(radius.in_mm()).step("circle")?,
            "circle",
        )
    }

    /// An ellipse around the origin with its radii along x and y
    pub fn ellipse(x: Length, y: Length) -> Result<Self> {
        Self::of_kernel(
            kernel::Loop::ellipse(x.in_mm(), y.in_mm()).step("ellipse")?,
            "ellipse",
        )
    }

    /// Equal sides at equal angles around the origin, with a flat side below. `across` is the size
    /// from flat to flat, as of a nut or its wrench
    ///
    /// With an odd number of sides a corner lies above each flat, so there `across` is twice the way
    /// from the middle to a side: the size of the largest round rod that fits
    ///
    /// ```
    /// use feruscad::{Loop, mm};
    ///
    /// let nut = Loop::regular(6, mm(5.5))?;
    /// assert!((nut.bounds().height() - mm(5.5)).abs() < mm(1e-9));
    /// # Ok::<(), feruscad::Fault>(())
    /// ```
    pub fn regular(sides: usize, across: Length) -> Result<Self> {
        if sides < 3 {
            let reason = format!("an outline has at least 3 sides, not {sides}");
            return Err(Fault::new(FaultCode::BadCount, "regular outline", reason));
        }
        let made = kernel::Loop::regular(across.in_mm(), sides);
        Self::of_kernel(made.step("regular outline")?, "regular outline")
    }

    /// The area inside
    pub fn area(&self) -> Area {
        Area::mm2(self.0.area())
    }

    /// The smallest box around it
    pub fn bounds(&self) -> Bounds2 {
        Bounds2(self.0.bounds())
    }

    /// Lays it on a plane in space, as an outline of a loft or the loop of a patch
    pub fn on(&self, plane: Plane) -> Wire {
        Wire(self.0.loops()[0].on(plane.0))
    }

    /// The area inside as a drawing
    pub fn drawing(&self) -> Drawing {
        Drawing(Arc::new((*self.0).clone().into()))
    }

    /// The area inside without some holes, which lie apart from each other and from the outline
    pub fn with_holes(&self, holes: &[Self]) -> Result<Drawing> {
        let holes = holes.iter().map(|h| h.0.loops()[0].clone()).collect();
        let p = kernel::Profile::with_holes(self.0.loops()[0].clone(), holes).step("holes")?;
        Ok(Drawing(Arc::new(p.into())))
    }

    /// Moves it in its plane
    pub fn moved(&self, by: impl Into<Point2>) -> Result<Self> {
        let by: V2 = by.into().into();
        self.0
            .moved(Affine2::shift(by.x, by.y))
            .step("move")
            .map(|p| Self(Arc::new(p)))
    }

    /// Turns it counterclockwise around the origin
    pub fn turned(&self, angle: Angle) -> Result<Self> {
        self.0
            .moved(Affine2::turn(angle.in_degrees()))
            .step("turn")
            .map(|p| Self(Arc::new(p)))
    }

    /// The solid between the plane of the drawing and a height
    pub fn extrude(&self, height: Length) -> Result<Solid> {
        self.drawing().extrude(height)
    }
}

impl From<Loop> for Drawing {
    fn from(outline: Loop) -> Self {
        outline.drawing()
    }
}

/// One or more areas with holes that do not touch each other. A drawing is never empty
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing(pub(crate) Arc<kernel::Drawing>);

impl From<kernel::Drawing> for Drawing {
    fn from(drawing: kernel::Drawing) -> Self {
        Self(Arc::new(drawing))
    }
}

fn inner(drawings: &[Drawing]) -> Vec<&kernel::Drawing> {
    drawings.iter().map(|d| &*d.0).collect()
}

impl Drawing {
    fn made(
        made: std::result::Result<kernel::Drawing, kernel::ShapeError>,
        step: &str,
    ) -> Result<Self> {
        made.step(step).map(|d| Self(Arc::new(d)))
    }

    /// The area of material
    pub fn area(&self) -> Area {
        Area::mm2(self.0.area())
    }

    /// The length of all outlines and holes together
    pub fn edge_length(&self) -> Length {
        Length::mm(self.0.edge_length())
    }

    /// The smallest box around it
    pub fn bounds(&self) -> Bounds2 {
        Bounds2(self.0.bounds())
    }

    /// How many separate areas it has
    pub fn area_count(&self) -> usize {
        self.0.profiles().len()
    }

    /// The smallest distance to another drawing, which is zero where they touch or overlap
    pub fn distance_to(&self, other: &Self) -> Result<Length> {
        let found = self.0.distance(&other.0).step("measure a distance");
        found.map(Length::mm)
    }

    /// Moves it in its plane
    pub fn moved(&self, by: impl Into<Point2>) -> Result<Self> {
        let by: V2 = by.into().into();
        Self::made(self.0.moved(Affine2::shift(by.x, by.y)), "move")
    }

    /// Turns it counterclockwise around the origin
    pub fn turned(&self, angle: Angle) -> Result<Self> {
        Self::made(self.0.moved(Affine2::turn(angle.in_degrees())), "turn")
    }

    /// Mirrors it from left to right, so that x becomes -x
    pub fn mirrored(&self) -> Result<Self> {
        Self::made(self.0.moved(Affine2::scale(-1.0, 1.0)), "mirror")
    }

    /// Makes it so many times as large, seen from the origin
    pub fn scaled(&self, times: f64) -> Result<Self> {
        Self::made(self.0.moved(Affine2::scale(times, times)), "scale")
    }

    /// Moves the middle of its bounds to the origin
    pub fn centered(&self) -> Result<Self> {
        Self::made(self.0.centered(Point2::ORIGIN.into()), "center")
    }

    /// Everything in either drawing
    pub fn join(&self, other: &Self) -> Result<Self> {
        Self::made(self.0.join(&other.0), "join of drawings")
    }

    /// What is left of it without the other
    pub fn cut(&self, other: &Self) -> Result<Self> {
        Self::made(self.0.cut(&other.0), "cut of drawings")
    }

    /// Everything in any of the drawings, in one step. At least one is needed
    ///
    /// The areas can come in another order than after one join after the other. Only the whole must
    /// not touch itself in a point, so this also joins what would do so on the way
    pub fn join_all(drawings: &[Self]) -> Result<Self> {
        Self::made(
            kernel::Drawing::join_all(&inner(drawings)),
            "join of drawings",
        )
    }

    /// What is left of it without any of the others, in one step. No others leave it unchanged
    ///
    /// It differs from one cut after the other as `join_all` does
    pub fn cut_all(&self, others: &[Self]) -> Result<Self> {
        Self::made(self.0.cut_all(&inner(others)), "cut of drawings")
    }

    /// The same areas with holes, each inside the material of one area and apart from its edges and
    /// from every other hole. No holes leave it unchanged
    ///
    /// [`cut_all`](Self::cut_all) takes away whatever is there, and so hides a hole that slid over an
    /// edge or into its neighbor. Here that is refused: with [`FaultCode::CrossesItself`] where a hole
    /// meets an edge or another hole, with [`FaultCode::StrayHole`] where it lies outside of the
    /// material, and with [`FaultCode::LoosePiece`] where it is a ring, whose middle would fall out
    ///
    /// A drawing with several areas makes as many holes, such as the letters of a text
    ///
    /// ```
    /// use feruscad::{Loop, Point2, mm};
    ///
    /// let plate = Loop::rectangle(mm(40.0), mm(20.0))?.drawing().rounded(mm(3.0))?;
    /// let screw = Loop::circle(mm(2.0))?.drawing();
    /// let holes = [-15.0, 15.0].map(|x| screw.moved(Point2::new(mm(x), mm(0.0))));
    /// let holes = holes.into_iter().collect::<feruscad::Result<Vec<_>>>()?;
    /// assert_eq!(plate.with_holes(&holes)?.area_count(), 1);
    /// # Ok::<(), feruscad::Fault>(())
    /// ```
    pub fn with_holes(&self, holes: &[Self]) -> Result<Self> {
        let areas = || holes.iter().flat_map(|hole| hole.0.profiles());
        if let Some(ring) = areas().find(|area| area.loops().len() > 1) {
            let middle: Point2 = ring.loops()[1].curves()[0].at(0.0).into();
            let reason =
                "a hole has a hole of its own, so the material in its middle would hang on nothing";
            let fault = Fault::new(FaultCode::LoosePiece, "holes", reason);
            return Err(fault.at(FaultPlace::Drawing(middle)).hint(
                "leave out its inner outline, or use `cut` to keep the middle as an area of its own",
            ));
        }
        let outlines: Vec<kernel::Loop> = areas().map(|area| area.loops()[0].clone()).collect();
        Self::made(self.0.with_holes(&outlines), "holes")
    }

    /// Everything that is in both
    pub fn common(&self, other: &Self) -> Result<Self> {
        Self::made(self.0.common(&other.0), "common part of drawings")
    }

    /// Moves all edges outward, or inward by a negative distance. Corners become round
    pub fn offset(&self, distance: Length) -> Result<Self> {
        if distance == Length::from_stored(0.0) {
            return Ok(self.clone());
        }
        Self::made(self.0.offset(distance.in_mm(), CornerJoin::Round), "offset")
    }

    /// Rounds all corners. A radius of zero leaves them sharp
    pub fn rounded(&self, radius: Length) -> Result<Self> {
        Self::made(
            self.0
                .cut_corners(CornerCut::Round(radius.in_mm()), |_| true),
            "round",
        )
    }

    /// Cuts all corners straight, between the points where an arc of the radius would touch
    pub fn beveled(&self, radius: Length) -> Result<Self> {
        Self::made(
            self.0
                .cut_corners(CornerCut::Bevel(radius.in_mm()), |_| true),
            "bevel",
        )
    }

    /// The solid between the plane of the drawing and a height, which may be below zero
    pub fn extrude(&self, height: Length) -> Result<Solid> {
        self.extrude_on(Plane::ground(), height)
    }

    /// The same from a plane in space, along the side that it faces
    pub fn extrude_on(&self, plane: Plane, height: Length) -> Result<Solid> {
        let sheet = (*self.0).clone().on(plane.0);
        Solid::made(
            sheet.extrude(height.in_mm(), Tolerance::STANDARD),
            "extrude",
        )
    }

    /// The solid that the drawing passes over when it turns around an axis in the plane, where it
    /// lies on one side of the axis
    ///
    /// Less than a full turn goes counterclockwise, seen from the tip of the axis
    pub fn revolve_on(&self, plane: Plane, axis: impl Into<Axis>, angle: Angle) -> Result<Solid> {
        let Axis { through, direction } = axis.into();
        let axis = kernel::Axis {
            through: through.into(),
            direction: direction.0,
        };
        let sheet = (*self.0).clone().on(plane.0);
        Solid::made(
            sheet.revolve(axis, angle.in_degrees(), Tolerance::STANDARD),
            "revolve",
        )
    }
}
