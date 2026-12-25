//! Prisms that twist, lean or end on another solid, holes with leaning walls, and lofts

use feruscad_kernel::{self as kernel, CornerJoin, SweepError, Tolerance};
use feruscad_units::{Angle, Length};

use crate::drawing::Drawing;
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::place::Plane;
use crate::point::Point3;
use crate::solid::Solid;
use crate::sweep::SweptStep;

/// What a prism does on the way up. Everything is centered on the origin of the plane
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtrudeOptions {
    /// Turn over the whole height, counterclockwise seen from the end
    pub twist: Angle,
    /// The size of the end compared with the start
    pub end_scale: f64,
    /// Whether that size is reached slowly at both ends, with straight walls there, or at an even
    /// rate
    pub is_eased: bool,
    /// How far every wall leans into the material. A negative angle widens the shape
    pub taper: Angle,
    /// Length on the other side of the plane. Taper, twist and scale start from the lower end
    pub back: Length,
}

impl Default for ExtrudeOptions {
    fn default() -> Self {
        Self {
            twist: Angle::ZERO,
            end_scale: 1.0,
            is_eased: false,
            taper: Angle::ZERO,
            back: Length::ZERO,
        }
    }
}

/// How deep a hole with the outline of a drawing goes, and how its walls stand
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PunchOptions {
    /// How deep, or all the way through when left out
    pub depth: Option<Length>,
    /// How far the walls lean inward on the way down. The hole gets narrower, or wider when
    /// negative, as a dovetail needs
    pub draft: Angle,
}

/// How the walls of a loft run through its drawings
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LoftCourse {
    /// Straight from drawing to drawing
    #[default]
    Ruled,
    /// On smooth curves through all of them
    ///
    /// Between two drawings of one size a smooth wall swells before it leans in to the next one
    Smooth {
        /// How far the walls may leave the range of the drawings: wider or narrower than all of
        /// them, farther to the side, or past the first or the last one
        bulge: Length,
    },
}

/// What a loft does between and beyond its drawings
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoftOptions {
    /// How the walls run
    pub course: LoftCourse,
    /// A tip before the first drawing
    pub start_point: Option<Point3>,
    /// A tip after the last drawing
    pub end_point: Option<Point3>,
}

impl Drawing {
    /// The solid from a plane up to a height that may twist, taper and change its size on the way
    ///
    /// Areas that grow into each other become one body. A wall that would close the shape above is
    /// refused
    pub fn extrude_shaped(
        &self,
        plane: Plane,
        height: Length,
        options: &ExtrudeOptions,
    ) -> Result<Solid> {
        let options = kernel::ExtrudeOptions {
            twist: options.twist.in_degrees(),
            end_scale: options.end_scale,
            law: if options.is_eased {
                kernel::ScaleLaw::SCurve
            } else {
                kernel::ScaleLaw::Linear
            },
            taper: options.taper.in_degrees(),
            back: options.back.in_mm(),
            tolerance: Tolerance::STANDARD,
        };
        let sheet = (*self.0).clone().on(plane.0);
        sheet
            .extrude_shaped(height.in_mm(), &options)
            .swept("shaped extrude")
    }

    /// The solid from a plane up to a height, with a flat bevel of 45 degrees along all edges of
    /// both ends
    pub fn extrude_beveled(&self, plane: Plane, height: Length, bevel: Length) -> Result<Solid> {
        let sheet = (*self.0).clone().on(plane.0);
        sheet
            .extrude_beveled(height.in_mm(), bevel.in_mm(), Tolerance::STANDARD)
            .swept("beveled extrude")
    }

    /// The solid from a plane to wherever its walls meet another solid, such as a post under a
    /// slanted roof
    ///
    /// The end goes on for `into` in the material, so that a join with the solid makes one piece,
    /// and 0.2 mm do well. With a length below zero it stays that far below the surface, for a part
    /// of its own. That gap is measured along the way, so beside a face that leans by 45 degrees it
    /// is only 0.7 times as wide. All of the drawing has to start in the open
    pub fn extrude_to(&self, plane: Plane, solid: &Solid, into: Length) -> Result<Solid> {
        let sheet = (*self.0).clone().on(plane.0);
        sheet
            .extrude_to(&solid.0, into.in_mm(), Tolerance::STANDARD)
            .swept("extrude up to a solid")
    }
}

/// Holes with the outline of a drawing, and lofts
impl Solid {
    /// Cuts a drawing into the solid, from its plane against the side that the plane faces
    ///
    /// The material above the plane stays. With a draft every wall leans by the same angle.
    /// Rounded corners and short edges may end on the way down. A hole that would close up or come
    /// apart above its bottom is refused
    pub fn punch(&self, drawing: &Drawing, plane: Plane, options: &PunchOptions) -> Result<Self> {
        let options = kernel::PunchOptions {
            depth: options.depth.map(Length::in_mm),
            draft: options.draft.in_degrees(),
            join: CornerJoin::Round,
            tolerance: Tolerance::STANDARD,
        };
        let sheet = (*drawing.0).clone().on(plane.0);
        self.0
            .punch(&sheet, &options)
            .step("punch")
            .map(Self::from_kernel)
    }

    /// The solid through drawings on planes, with straight or smooth walls and an optional tip at
    /// either end
    ///
    /// Each area goes to the area of the next drawing that lies most like it, and so does each
    /// hole. Outlines with the same kinds of edges join edge by edge, turned to where they fit
    /// best. Others join by the part of the way around, and all of their corners stay. Every
    /// drawing needs the same number of areas, with the same number of holes in each.
    ///
    /// [`FreeSurface::loft`](crate::FreeSurface::loft) also follows guides, and can be told in which
    /// direction the walls leave the first and the last outline
    pub fn loft(sections: &[(Drawing, Plane)], options: &LoftOptions) -> Result<Self> {
        let step = "loft";
        let sheets: Vec<kernel::Sheet> = sections
            .iter()
            .map(|(drawing, plane)| (*drawing.0).clone().on(plane.0))
            .collect();
        let [first, others @ ..] = &sheets[..] else {
            return Err(Fault::new(
                FaultCode::EmptyList,
                step,
                "there is no drawing to start from",
            ));
        };
        let tip = |p: Point3| p.into();
        let course = match options.course {
            LoftCourse::Ruled => kernel::LoftCourse::Ruled,
            LoftCourse::Smooth { bulge } => kernel::LoftCourse::Smooth {
                bulge: bulge.in_mm(),
            },
        };
        let made = first.loft(
            others,
            &kernel::LoftOptions {
                course,
                start_point: options.start_point.map(tip),
                end_point: options.end_point.map(tip),
                tolerance: Tolerance::STANDARD,
            },
        );
        made.map(Self::from_kernel)
            .map_err(|e| match (e, options.course) {
                (SweepError::Bulges { by, .. }, LoftCourse::Smooth { bulge }) => {
                    Fault::of_sweep(step, e, None).measured(Length::mm(by), bulge)
                }
                (SweepError::Mismatch, _) => Fault::of_sweep(step, e, None).hint(
                    "give a second drawing or a tip, and all drawings as many areas and holes",
                ),
                (e, _) => Fault::of_sweep(step, e, None),
            })
    }
}
