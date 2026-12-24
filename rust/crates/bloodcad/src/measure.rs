//! What a solid weighs in at, where it balances, and how a face unrolls

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, SkinError, SkinErrorKind, VolumeProps};
use bloodcad_units::{Density, Dimension, Length, Mass, Quantity, Typed};

use crate::detail::Skin;
use crate::drawing::{Drawing, Loop};
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::place::{Axis, Direction};
use crate::point::{Point2, Point3};
use crate::solid::Solid;

/// A density that a material can have, as everything here that weighs takes it
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MaterialDensity(Density);

impl MaterialDensity {
    /// `step` is what the density was given to
    pub(crate) fn new(step: impl Into<String>, density: Density) -> Result<Self> {
        let heavy = density.in_grams_per_cm3();
        match kernel::MaterialDensity::new(heavy) {
            Ok(_) => Ok(Self(density)),
            Err(_) => Err(Fault::new(
                FaultCode::OutOfRange,
                step,
                format!("{heavy} g/cm³ is not above 0 and at most 100 g/cm³"),
            )),
        }
    }

    pub(crate) fn get(self) -> Density {
        self.0
    }
}

/// How heavy something is, and where it balances
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance(VolumeProps);

/// A box turned along the main axes of a solid
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct MainBox {
    /// The middle of the box
    pub center: Point3,
    /// The directions of its sides, in the order of `size`
    pub axes: [Direction; 3],
    /// The lengths of its sides, the longest first
    pub size: [Length; 3],
}

/// The outer edge of a flat, cylindrical or conical face, unrolled into a plane with true lengths
#[derive(Clone, Debug)]
pub struct Unrolled {
    outline: Loop,
    face: Arc<kernel::FaceOutline>,
}

impl Balance {
    /// Several things as one. What two of them share counts twice
    pub fn together(all: &[Self]) -> Result<Self> {
        let all: Vec<VolumeProps> = all.iter().map(|b| b.0).collect();
        let empty = "there is nothing to weigh";
        VolumeProps::together(&all)
            .map(Self)
            .map_err(|_| Fault::new(FaultCode::EmptyList, "balance", empty))
    }

    /// What it weighs
    pub fn mass(&self) -> Mass {
        Mass::from_stored(self.0.volume)
    }

    /// The point where it balances
    pub fn center(&self) -> Point3 {
        self.0.center.into()
    }

    /// How it resists a turn around an axis: its moment of inertia, a mass times an area
    pub fn inertia_around(&self, axis: impl Into<Axis>) -> Quantity {
        let axis: Axis = axis.into();
        let axis = kernel::Axis {
            through: axis.through.into(),
            direction: axis.direction.0,
        };
        Quantity {
            value: self.0.inertia_around(axis),
            dimension: Dimension::MASS
                .times(Dimension::AREA)
                .expect("a mass times an area has small powers"),
        }
    }
}

impl Unrolled {
    /// The outer edge. The place that was asked for is its origin
    pub fn outline(&self) -> &Loop {
        &self.outline
    }

    /// The length of one turn around the part at the origin. `None` on a flat face
    ///
    /// A drawing that runs around the part has to be shorter
    pub fn turn_length(&self) -> Option<Length> {
        self.face.skin().turn_length().map(Length::mm)
    }

    /// The place on the part for a point of the plane, at a height over the surface
    pub fn place(&self, at: impl Into<Point2>, height: Length) -> Point3 {
        let at = at.into().into();
        self.face.skin().place(at, height.in_mm()).into()
    }

    /// The point of the plane for a place, straight under it on the surface
    pub fn point(&self, place: impl Into<Point3>) -> Point2 {
        self.face.skin().point(place.into().into()).into()
    }

    /// The place that was asked for, to lay a changed outline back onto the part
    pub fn skin(&self) -> Skin {
        Skin::of_kernel(self.face.skin())
    }

    /// Stretches a drawing so that the square from (0, 0) to 1 by 1 mm covers the box around the
    /// outline
    pub fn fitted(&self, drawing: &Drawing) -> Result<Drawing> {
        let fitted = self.face.fitted(&drawing.0).step("fit to a face")?;
        Ok(Drawing(Arc::new(fitted)))
    }
}

/// Weighing and measuring it
impl Solid {
    /// Its weight without hollows in the print, and where it balances
    ///
    /// The density is above 0 and at most 100 g/cm³
    pub fn balance(&self, density: Density) -> Result<Balance> {
        let density = MaterialDensity::new("balance", density)?.get();
        // weighted by tonnes per mm³, so its volume becomes a mass in tonnes
        Ok(Balance(self.0.volume_props().times(density.stored())))
    }

    /// The box along its main axes, which fits a long part that lies at an angle
    ///
    /// It is not always the smallest box. A solid that is as wide in two directions, such as a cube
    /// or a cylinder, has no main axes there, so the box takes any of them
    pub fn main_box(&self) -> MainBox {
        let b = self.0.main_box();
        MainBox {
            center: b.center.into(),
            axes: b.axes.map(Direction),
            size: b.size.map(Length::mm),
        }
    }

    /// The place of its surface that is nearest to a point
    pub fn nearest_to(&self, point: impl Into<Point3>) -> Result<Point3> {
        let step = "nearest place";
        let found = self.0.nearest(point.into().into());
        found
            .map(Point3::from)
            .map_err(|e| Fault::of_inspect(step, e))
    }

    /// Unrolls the outer edge of the face at a place, without the openings in it
    ///
    /// The place may lie up to 0.1 mm from the surface. It becomes the origin, and `up` the y
    /// direction. A whole cylinder gives a rectangle and a whole cone a slice of a disk, both cut
    /// open on the far side
    pub fn unrolled_at(&self, at: impl Into<Point3>, up: Direction) -> Result<Unrolled> {
        let step = "unroll a face";
        let at = at.into();
        let face = self.0.face_outline_at(at.into(), up.0);
        let face = face
            .map_err(|e| self.skin_fault(step, e, "choose a flat, cylindrical or conical face"))?;
        Ok(Unrolled {
            outline: Loop::of_kernel(face.outline().clone(), step)?,
            face: Arc::new(face),
        })
    }

    /// Why no drawing lies at a place. `other` is what to do about a face that bulges
    pub(crate) fn skin_fault(&self, step: &str, e: SkinError, other: &str) -> Fault {
        let place = Point3::from(e.place);
        let (code, hint) = match e.kind {
            SkinErrorKind::OffSurface => {
                let near = match self.nearest_to(place) {
                    Ok(near) => near,
                    // no surface is near a point out of reach
                    Err(fault) => return fault.about(step),
                };
                return Fault::new(FaultCode::NotFound, step, e.kind.to_string())
                    .at(FaultPlace::Space(place))
                    .measured(place.distance_to(near), Length::mm(0.1))
                    .hint(format!("the nearest place of the surface is {near}"));
            }
            SkinErrorKind::OnEdge => (
                FaultCode::Several,
                "choose a place farther inside of the face",
            ),
            SkinErrorKind::CannotUnroll => (FaultCode::CannotUnroll, other),
            SkinErrorKind::Unrecorded => (
                FaultCode::NotExact,
                "choose a flat, cylindrical or conical face",
            ),
            SkinErrorKind::NoDirection => (
                FaultCode::ParallelDirections,
                "give a direction that runs along the face, and a place away from the tip of a cone",
            ),
            SkinErrorKind::AcrossCut => (
                FaultCode::Undecided,
                "choose a place on another side of the part",
            ),
            SkinErrorKind::Shape(kind) => {
                let (code, hint) = crate::fault::coded(kind);
                (code, hint.unwrap_or("choose another face"))
            }
        };
        Fault::new(code, step, e.kind.to_string())
            .at(FaultPlace::Space(place))
            .hint(hint)
    }
}
