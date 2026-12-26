//! Stepper motors with the faces of NEMA ICS 16

use feruscad_units::Length;

use super::fastener::lathe;
use super::size::{HoleFit, MetricSize, checked, not_below_zero};
use crate::fault::Result;
use crate::point::{Point2, Point3};
use crate::solid::Solid;

/// The size of the face of a motor
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NemaFrame {
    /// 35.2 mm wide, with four M3 threads 26 mm apart
    Nema14,
    /// 42.3 mm wide, with four M3 threads 31 mm apart
    Nema17,
    /// 57 mm wide, with four holes for M5 screws 47.14 mm apart
    Nema23,
}

/// The sizes of a frame in mm
struct Row {
    width: f64,
    spacing: f64,
    screw: MetricSize,
    screw_depth: f64,
    pilot: [f64; 2],
    shaft: [f64; 2],
    body: f64,
}

/// A stepper motor with a round shaft
///
/// The frame decides its face: the width, the screws and the pilot, which is the round boss that
/// centers it. Makers choose how long the body and the shaft are, so these start with common lengths
/// and can change. The face lies on the ground, the shaft points up and the body hangs below
///
/// ```
/// use feruscad::{NemaFrame, NemaMotor, mm};
///
/// let motor = NemaMotor::new(NemaFrame::Nema17);
/// assert_eq!(motor.screw_spacing(), mm(31.0));
/// assert_eq!(motor.solid()?.bounds().low().z, mm(-40.0));
/// # Ok::<(), feruscad::Fault>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NemaMotor {
    /// The size of its face
    pub frame: NemaFrame,
    /// How long the body is below its face
    pub body_length: Length,
    /// How far the shaft comes out of the face
    pub shaft_length: Length,
}

impl NemaFrame {
    fn row(self) -> Row {
        match self {
            Self::Nema14 => Row {
                width: 35.2,
                spacing: 26.0,
                screw: MetricSize::M3,
                screw_depth: 4.5,
                pilot: [22.0, 2.0],
                shaft: [5.0, 24.0],
                body: 28.0,
            },
            Self::Nema17 => Row {
                width: 42.3,
                spacing: 31.0,
                screw: MetricSize::M3,
                screw_depth: 4.5,
                pilot: [22.0, 2.0],
                shaft: [5.0, 24.0],
                body: 40.0,
            },
            Self::Nema23 => Row {
                width: 57.0,
                spacing: 47.14,
                screw: MetricSize::M5,
                screw_depth: 4.8,
                pilot: [38.1, 1.6],
                shaft: [6.35, 21.0],
                body: 56.0,
            },
        }
    }
}

impl NemaMotor {
    /// A motor of this frame with a body and a shaft of common lengths
    pub fn new(frame: NemaFrame) -> Self {
        let row = frame.row();
        Self {
            frame,
            body_length: Length::mm(row.body),
            shaft_length: Length::mm(row.shaft[1]),
        }
    }

    /// How wide the square body is
    pub fn width(&self) -> Length {
        Length::mm(self.frame.row().width)
    }

    /// From screw to screw along the sides
    pub fn screw_spacing(&self) -> Length {
        Length::mm(self.frame.row().spacing)
    }

    /// The screws that hold it
    pub fn screw(&self) -> MetricSize {
        self.frame.row().screw
    }

    /// How deep a screw may go into the face
    pub fn screw_depth(&self) -> Length {
        Length::mm(self.frame.row().screw_depth)
    }

    /// The diameter of the pilot
    pub fn pilot_diameter(&self) -> Length {
        Length::mm(self.frame.row().pilot[0])
    }

    /// How far the pilot stands out of the face
    pub fn pilot_height(&self) -> Length {
        Length::mm(self.frame.row().pilot[1])
    }

    /// The diameter of the shaft
    pub fn shaft_diameter(&self) -> Length {
        Length::mm(self.frame.row().shaft[0])
    }

    /// The four screws, counterclockwise from the one at +x and +y
    pub fn screw_places(&self) -> [Point2; 4] {
        let off = self.screw_spacing() * 0.5;
        [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .map(|(x, y)| Point2::new(off * x, off * y))
    }

    /// The motor with sharp edges, which take a little more room than those of a real one
    pub fn solid(&self) -> Result<Solid> {
        let row = self.frame.row();
        let body = checked("body of a motor", self.body_length)?;
        let shaft = checked("shaft of a motor", self.shaft_length)?.in_mm();
        let width = Length::mm(row.width);
        let block = Solid::block(
            width,
            width,
            body,
            Point3::new(Length::ZERO, Length::ZERO, body * -0.5),
        )?;
        let [pilot, high] = row.pilot;
        let (pilot, rod) = (pilot / 2.0, row.shaft[0] / 2.0);
        let deep = -body.in_mm() / 2.0;
        // a shaft that ends inside of the pilot is hidden by it
        let top = shaft.max(high);
        let mut outline = vec![(0.0, deep), (pilot, deep), (pilot, high)];
        if top > high {
            outline.extend([(rod, high), (rod, top)]);
        }
        outline.push((0.0, top));
        let whole = block.join(&lathe(&outline)?)?;
        let depth = Length::mm(row.screw_depth).min(body * 0.5);
        let holes = self.holes(row.screw.diameter(), -depth, Length::mm(1.0))?;
        whole.cut_all(&holes)
    }

    /// What to cut from a plate on the face of the motor: four holes for the screws, and one for the
    /// pilot with a gap around it
    ///
    /// It goes from 1 mm below the ground to 1 mm above the plate
    pub fn mount(&self, plate: Length, fit: HoleFit, pilot_gap: Length) -> Result<Solid> {
        let past = Length::mm(1.0);
        let top = checked("plate of a motor", plate)? + past;
        let mut tools = self.holes(self.screw().clearance_hole(fit), -past, top)?;
        let foot = Point3::new(Length::ZERO, Length::ZERO, -past);
        let gap = not_below_zero("gap around the pilot of a motor", pilot_gap)?;
        let pilot = self.pilot_diameter() * 0.5 + gap;
        tools.push(Solid::cylinder(pilot, top + past, foot)?);
        Solid::join_all(&tools)
    }

    fn holes(&self, diameter: Length, from: Length, to: Length) -> Result<Vec<Solid>> {
        self.screw_places()
            .into_iter()
            .map(|at| Solid::cylinder(diameter * 0.5, to - from, Point3::new(at.x, at.y, from)))
            .collect()
    }
}
