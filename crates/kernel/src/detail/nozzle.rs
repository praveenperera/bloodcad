//! What becomes of a detail when a round line of plastic draws it

mod picture;

use super::error::{DetailError, DetailErrorKind};
use super::grip::Groove;
use super::texture::TextureShape;
use crate::drawing::{Drawing, DrawingWidths};
use crate::tolerance::{LEVEL, Tolerance};
use crate::trig::hypot;
use picture::{Color, Picture};

/// The line that a printer draws: its width, and the height of a layer, in mm
///
/// The checks are geometry and rules of thumb. Material, speed and cooling also matter, so print a
/// small piece first when a detail is close to a limit
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nozzle {
    line: f64,
    layer: f64,
}

impl Default for Nozzle {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// How the face with a detail lies while it prints
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintedFace {
    /// It looks up, so the detail is built from whole layers
    Up,
    /// It stands upright, as around a knob, so the detail sticks out sideways
    Upright,
}

/// What becomes of a raised or engraved area with straight walls
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReliefPrint {
    /// At least two layers on a face that looks up, or half a line on an upright one
    pub depth_shows: bool,
    /// The lower side of the letters, or the upper side of engraved ones, hangs in the air by up to
    /// two lines. Farther out it needs support. A face that looks up has none of these
    pub ledges_hold: bool,
}

/// What becomes of a grip on a part that prints with its axis upright
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GripPrint {
    /// From the crests to the bottoms of the grooves, after a round line has rounded both, in mm.
    /// Zero when the line is too wide for the pattern
    pub depth_left: f64,
    /// How far the steepest flank leans out over the layers below it, in degrees from upright
    pub overhang: f64,
    /// At least half of the depth and 0.2 mm are left, and `overhang` is at most 45 degrees
    pub holds: bool,
}

/// What becomes of a texture
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexturePrint {
    /// From the lowest to the highest point, after a round line has rounded them, in mm
    pub depth_left: f64,
    /// How much of the ups and downs is left after a round line has rounded them, from 0 to 1. A
    /// wave as long as two lines has nothing left
    pub detail_left: f64,
    /// In between there are at least two layers on a face that looks up,
    /// or half a line on an upright one
    pub depth_shows: bool,
    /// How far the steepest flank leans out over the layers below it, in degrees from upright. Zero
    /// on a face that looks up
    pub overhang: f64,
    /// The depth shows, at least half of the detail is left, and `overhang` is at most 45 degrees
    pub holds: bool,
}

/// What becomes of an outline when a round nozzle draws it
///
/// The line reaches every place where a circle as wide as the line fits
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Legibility {
    /// Every stroke has [`Nozzle::least_stroke`], and letters and parts of letters stay whole. They
    /// lose tips of two lines at most
    pub strokes_hold: bool,
    /// Holes and gaps stay open. Slits and notches fill up by five lines at most
    pub gaps_hold: bool,
    /// How wide the strokes, gaps and holes are, and where the narrowest ones lie. These are the
    /// widths of the drawing, before the line rounds it
    pub widths: DrawingWidths,
}

impl Nozzle {
    /// The most common setting, for a nozzle of 0.4 mm: layers of 0.2 mm, and the outer line of
    /// 0.45 mm that OrcaSlicer draws unless a profile says otherwise
    pub const STANDARD: Self = Self {
        line: 0.45,
        layer: 0.2,
    };

    /// The most that a flank may lean out over the layers below it without support, in degrees
    pub const MOST_OVERHANG: f64 = 45.0;

    /// The least depth of a groove that a finger feels, in mm
    pub const LEAST_GROOVE: f64 = 0.2;

    /// A line from 0.05 to 5 mm wide, and layers of 0.01 mm up to the width of the line
    pub fn new(line: f64, layer: f64) -> Result<Self, DetailError> {
        if (0.05..=5.0).contains(&line) && (0.01..=line).contains(&layer) {
            Ok(Self { line, layer })
        } else {
            Err(DetailErrorKind::BadNozzle.into())
        }
    }

    /// The width of the line in mm
    pub fn line(self) -> f64 {
        self.line
    }

    /// The height of a layer in mm
    pub fn layer(self) -> f64 {
        self.layer
    }

    /// The least width of a stroke or a standing wall in mm, a ninth more than the line. It is 0.5
    /// for [`STANDARD`](Self::STANDARD)
    ///
    /// With "Classic" walls, which most profiles choose, OrcaSlicer prints nothing where a stroke is
    /// not wider than the outer line, and says nothing about it
    pub fn least_stroke(self) -> f64 {
        self.line * 10.0 / 9.0
    }

    /// The same for one that starts on the bed, as the first layer often has wider lines. It is 0.55
    /// for [`STANDARD`](Self::STANDARD)
    pub fn least_stroke_on_bed(self) -> f64 {
        self.line * 11.0 / 9.0
    }

    /// The least height or depth in mm that shows on a face
    pub fn least_relief(self, face: PrintedFace) -> f64 {
        match face {
            PrintedFace::Up => 2.0 * self.layer,
            PrintedFace::Upright => 0.5 * self.line,
        }
    }

    /// How far a detail may stick out of an upright face or go into it without support, in mm
    pub fn widest_ledge(self) -> f64 {
        2.0 * self.line
    }

    /// Tells whether a height or depth in mm prints well
    pub fn relief(self, depth: f64, face: PrintedFace) -> ReliefPrint {
        // sizes such as 0.4 have no exact number, so a hair less also passes
        ReliefPrint {
            depth_shows: depth >= self.least_relief(face) - LEVEL,
            ledges_hold: match face {
                PrintedFace::Up => true,
                PrintedFace::Upright => depth <= self.widest_ledge() + LEVEL,
            },
        }
    }

    /// Tells how a grip prints on a part that stands upright on the bed
    pub fn grip(self, groove: Groove) -> GripPrint {
        let Groove {
            pitch,
            depth: full,
            overhang,
        } = groove;
        // a circle in a wedge stays away from its tip. The crests are wedges of material, the
        // grooves of air
        let half = 0.5 * pitch;
        let lost = 0.5 * self.line * (hypot(half, full) / half - 1.0);
        // two lines side by side need twice the width
        let depth_left = if pitch < 2.0 * self.line {
            0.0
        } else {
            (full - 2.0 * lost).max(0.0)
        };
        GripPrint {
            depth_left,
            overhang,
            holds: depth_left >= 0.5 * full
                && depth_left >= Self::LEAST_GROOVE
                && overhang <= Self::MOST_OVERHANG,
        }
    }

    /// Tells how a texture prints. A round part stands upright on the bed, and so does the up
    /// direction of a flat face
    pub fn texture(self, texture: &TextureShape, face: PrintedFace) -> TexturePrint {
        let drawn = texture.drawn(self.line);
        let overhang = match face {
            PrintedFace::Up => 0.0,
            PrintedFace::Upright => texture.overhang,
        };
        let depth_shows = self.relief(drawn.depth, face).depth_shows;
        TexturePrint {
            depth_left: drawn.depth,
            detail_left: drawn.share_left,
            depth_shows,
            overhang,
            holds: depth_shows && drawn.share_left >= 0.5 && overhang <= Self::MOST_OVERHANG,
        }
    }

    /// Tells whether the line can draw the strokes of a drawing and the gaps in it and between its
    /// areas
    ///
    /// Every area, hole and gap has to stay whole and apart from the others. The line rounds
    /// corners, so a tip may lose two lines of its length, and a notch five. All corners together
    /// may lose a tenth of the area
    ///
    /// It looks at a picture with cells of a ninth of the least stroke, so gaps of that width always
    /// stay open, and those below the line close. On an upright face the layers are finer than that,
    /// so there it asks for a little too much. Fails with `TooFine` when the drawing is too large
    /// for the picture, or has too many lines for [`Drawing::widths`]
    pub fn legibility(self, drawing: &Drawing) -> Result<Legibility, DetailError> {
        let fine = Tolerance {
            chord: 0.02 * self.line,
            ..Tolerance::STANDARD
        };
        let regions = drawing.regions(fine)?;
        let picture = Picture::of(&regions, self.least_stroke())?;
        let widths = drawing.widths(Tolerance::STANDARD)?;
        // sizes such as 0.5 have no exact number, so a hair less also passes
        let is_wide = widths.thinnest_stroke.width >= self.least_stroke() - LEVEL;
        Ok(Legibility {
            strokes_hold: is_wide && picture.survives(Color::Ink)?,
            gaps_hold: picture.survives(Color::Paper)?,
            widths,
        })
    }
}
