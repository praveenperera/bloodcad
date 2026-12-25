//! What becomes of a detail when a round line of plastic draws it

use feruscad_kernel::{
    self as kernel, DetailErrorKind, PrintedFace, ReliefPrint, ShapeError, WidthAt,
};
use feruscad_units::{Angle, Length, Quantity};

use super::{Gripped, Textured};
use crate::drawing::Drawing;
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::point::Point2;

/// The line that a printer draws: its width, and the height of a layer
///
/// Judge a detail before it is printed, since a slicer leaves out what is too fine and says nothing.
/// The rules are geometry and rules of thumb. Material, speed and cooling also matter, so print a
/// small piece first when a detail is close to a limit
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Nozzle(kernel::Nozzle);

/// What becomes of a grip on a part that prints with its axis upright
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GripPrint {
    /// From the crests to the bottoms of the grooves, after a round line has rounded both. Zero when
    /// the line is too wide for the pattern
    pub depth_left: Length,
    /// How far the steepest flank leans out over the layers below it, from upright
    pub overhang: Angle,
    /// At least half of the depth and 0.2 mm are left, and `overhang` is at most 45 degrees
    pub holds: bool,
}

/// What becomes of a texture
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TexturePrint {
    /// From the lowest to the highest point, after a round line has rounded them
    pub depth_left: Length,
    /// How much of the ups and downs is left after a round line has rounded them, from 0 to 1. A
    /// wave as long as two lines has nothing left
    pub detail_left: f64,
    /// `depth_left` has at least two layers on a face that looks up, or half a line on an upright one
    pub depth_shows: bool,
    /// How far the steepest flank leans out over the layers below it, from upright. Zero on a face
    /// that looks up
    pub overhang: Angle,
    /// The depth shows, at least half of the detail is left, and `overhang` is at most 45 degrees
    pub holds: bool,
}

/// A width in a drawing, and where it is
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DrawnWidth {
    /// The diameter of the circle that fits between the edges
    pub width: Length,
    /// Its center
    pub at: Point2,
}

/// What becomes of an outline when a round nozzle draws it
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Legibility {
    /// Every stroke has [`Nozzle::least_stroke`], and letters and parts of letters stay whole
    pub strokes_hold: bool,
    /// Holes and gaps stay open
    pub gaps_hold: bool,
    /// The narrowest place of a stroke, as the drawing has it
    pub thinnest_stroke: DrawnWidth,
    /// The narrowest gap between areas, between parts of one area or in a hole
    pub narrowest_gap: Option<DrawnWidth>,
    /// The hole that fills up first
    pub smallest_opening: Option<DrawnWidth>,
}

impl From<WidthAt> for DrawnWidth {
    fn from(w: WidthAt) -> Self {
        Self {
            width: Length::mm(w.width),
            at: w.at.into(),
        }
    }
}

const TOO_STEEP: &str = "a flank leans out too far over the layers below it";
const LESS_STEEP: &str = "use a smaller depth or longer slopes, or print it with support";

impl Nozzle {
    /// The most common setting, for a nozzle of 0.4 mm: layers of 0.2 mm, and lines of 0.45 mm
    pub const STANDARD: Self = Self(kernel::Nozzle::STANDARD);

    /// A line from 0.05 to 5 mm wide, and layers of 0.01 mm up to the width of the line
    pub fn new(line: Length, layer: Length) -> Result<Self> {
        let made = kernel::Nozzle::new(line.in_mm(), layer.in_mm());
        made.map(Self)
            .map_err(|e| Fault::new(FaultCode::OutOfRange, "nozzle", e.kind.to_string()))
    }

    /// The width of the line
    pub fn line(self) -> Length {
        Length::mm(self.0.line())
    }

    /// The height of a layer
    pub fn layer(self) -> Length {
        Length::mm(self.0.layer())
    }

    /// The least width of a stroke or a standing wall, a ninth more than the line. Slicers leave out
    /// what is not wider than the line
    pub fn least_stroke(self) -> Length {
        Length::mm(self.0.least_stroke())
    }

    /// The same for one that starts on the bed, as the first layer often has wider lines
    pub fn least_stroke_on_bed(self) -> Length {
        Length::mm(self.0.least_stroke_on_bed())
    }

    /// Tells whether a height or depth with straight walls prints well
    pub fn relief(self, depth: Length, face: PrintedFace) -> ReliefPrint {
        self.0.relief(depth.in_mm(), face)
    }

    /// Tells how a grip prints on a part that stands upright on the bed
    pub fn grip(self, grip: &Gripped) -> GripPrint {
        let p = self.0.grip(grip.groove);
        GripPrint {
            depth_left: Length::mm(p.depth_left),
            overhang: Angle::degrees(p.overhang),
            holds: p.holds,
        }
    }

    /// Tells how a texture prints. A round part stands upright on the bed, and so does the up
    /// direction of a flat face
    pub fn texture(self, texture: &Textured, face: PrintedFace) -> TexturePrint {
        let p = self.0.texture(&texture.shape, face);
        TexturePrint {
            depth_left: Length::mm(p.depth_left),
            detail_left: p.detail_left,
            depth_shows: p.depth_shows,
            overhang: Angle::degrees(p.overhang),
            holds: p.holds,
        }
    }

    /// Tells whether the line can draw the strokes of a drawing or a text, and the gaps in it
    ///
    /// Every area, hole and gap has to stay whole and apart from the others. The line rounds
    /// corners, so a tip may lose two lines of its length, and a notch five
    pub fn legibility(self, drawing: &Drawing) -> Result<Legibility> {
        let found = match self.0.legibility(&drawing.0) {
            Ok(found) => found,
            Err(e) => {
                let subject = "drawing for a nozzle";
                return Err(match e.kind {
                    // such as a budget that is used up
                    DetailErrorKind::Shape(kind) => Fault::of_shape(
                        subject,
                        ShapeError {
                            kind,
                            place: e.place,
                        },
                    ),
                    _ => Fault::new(FaultCode::TooFine, subject, e.kind.to_string())
                        .hint("judge the drawing in smaller pieces"),
                });
            }
        };
        Ok(Legibility {
            strokes_hold: found.strokes_hold,
            gaps_hold: found.gaps_hold,
            thinnest_stroke: found.widths.thinnest_stroke.into(),
            narrowest_gap: found.widths.narrowest_gap.map(DrawnWidth::from),
            smallest_opening: found.widths.smallest_opening.map(DrawnWidth::from),
        })
    }

    /// Fails with the place and the width when the line cannot draw a stroke or a gap of a drawing
    pub fn check_drawing(self, drawing: &Drawing) -> Result<()> {
        let found = self.legibility(drawing)?;
        let least = self.least_stroke();
        let subject = "drawing for a nozzle";
        if !found.strokes_hold {
            let thin = found.thinnest_stroke;
            let reason = "a stroke is too thin for the line of the printer, which leaves it out";
            let fault = lost(subject, reason).hint("make the drawing larger, or use a bolder font");
            // a stroke that only breaks at its tips is wide enough by its edges
            return Err(if thin.width < least {
                fault
                    .at(FaultPlace::Drawing(thin.at))
                    .at_least(thin.width, least)
            } else {
                fault
            });
        }
        if found.gaps_hold {
            return Ok(());
        }
        let fault = lost(
            subject,
            "a gap or a hole fills up with the line of the printer",
        )
        .hint("make the drawing larger, or move its areas apart");
        let narrow = [found.narrowest_gap, found.smallest_opening];
        let narrow = narrow.into_iter().flatten().find(|w| w.width < least);
        Err(match narrow {
            Some(w) => fault.at(FaultPlace::Drawing(w.at)).at_least(w.width, least),
            None => fault,
        })
    }

    /// Fails with the size that works when a height or depth does not show, or hangs in the air
    pub fn check_relief(self, depth: Length, face: PrintedFace) -> Result<()> {
        let subject = "height for a nozzle";
        let print = self.relief(depth, face);
        if !print.depth_shows {
            return Err(self.too_flat(subject, depth, face));
        }
        if !print.ledges_hold {
            let widest = Length::mm(self.0.widest_ledge());
            let reason = "its lower side hangs in the air on an upright face";
            return Err(lost(subject, reason)
                .at_most(depth, widest)
                .hint("use a smaller height, or print it with support"));
        }
        Ok(())
    }

    /// Fails with what is left when a line fills the grooves of a grip, or when they lean too much
    pub fn check_grip(self, grip: &Gripped) -> Result<()> {
        let subject = "grip for a nozzle";
        let print = self.grip(grip);
        if print.holds {
            return Ok(());
        }
        let least_pitch = 2.0 * self.line();
        if grip.narrowest_pitch < least_pitch {
            return Err(
                lost(subject, "two lines side by side do not fit into a groove")
                    .at_least(grip.narrowest_pitch, least_pitch)
                    .hint("use a larger pitch"),
            );
        }
        steep(subject, print.overhang)?;
        let least =
            (0.5 * Length::mm(grip.groove.depth)).max(Length::mm(kernel::Nozzle::LEAST_GROOVE));
        let reason = "the line rounds the crests and fills the grooves, so little of them is left";
        Err(lost(subject, reason)
            .at_least(print.depth_left, least)
            .hint("use a larger pitch, and a depth of at most half of it"))
    }

    /// Fails with what is left when a line smooths a texture, or when it leans too much
    pub fn check_texture(self, texture: &Textured, face: PrintedFace) -> Result<()> {
        let subject = "texture for a nozzle";
        let print = self.texture(texture, face);
        if print.holds {
            return Ok(());
        }
        let half = 0.5;
        if print.detail_left < half {
            let reason = "the line smooths most of the ups and downs";
            return Err(lost(subject, reason)
                .measured(Quantity::number(print.detail_left), Quantity::number(half))
                .hint("make the pattern larger, with waves of at least four lines"));
        }
        steep(subject, print.overhang)?;
        Err(self.too_flat(subject, print.depth_left, face))
    }

    fn too_flat(self, subject: &str, depth: Length, face: PrintedFace) -> Fault {
        let reason = match face {
            PrintedFace::Up => "it has less than two layers",
            PrintedFace::Upright => "it has less than half the width of a line",
        };
        lost(subject, reason)
            .at_least(depth, Length::mm(self.0.least_relief(face)))
            .hint("use a larger height or depth")
    }
}

fn lost(subject: &str, reason: &str) -> Fault {
    Fault::new(FaultCode::Unprintable, subject, reason)
}

fn steep(subject: &str, overhang: Angle) -> Result<()> {
    let most = Angle::degrees(kernel::Nozzle::MOST_OVERHANG);
    if overhang <= most {
        return Ok(());
    }
    Err(lost(subject, TOO_STEEP)
        .measured(overhang, most)
        .hint(LESS_STEEP))
}
