//! Pieces of a second material in a part, and what a nozzle can print of a detail

use bloodcad::{
    Drawing, DrawnWidth, GripPrint, Gripped, Inlaid, Inlay, InlayFit, InlayLip, Legibility, Length,
    Nozzle, Plane, PrintedFace, ReliefPrint, Skin, Solid, TexturePrint, Textured,
};

use super::Describe;
use super::details::projection;
use crate::host::{Opaque, Registry};

impl Describe for InlayFit {
    fn describe(&self) -> String {
        match self {
            Self::Bonded => "Bonded".into(),
            Self::Lip(lip) => format!("Lip(width: {}, below: {})", lip.width, lip.below),
            Self::Gap(gap) => format!("Gap({gap})"),
        }
    }
}

impl Describe for Nozzle {
    fn describe(&self) -> String {
        format!("Nozzle(line: {}, layer: {})", self.line(), self.layer())
    }
}

impl Opaque for InlayFit {}
impl Opaque for Nozzle {}

pub(super) fn register(all: &mut Registry) {
    inlays(all);
    nozzles(all);
    prints(all);
}

fn inlays(all: &mut Registry) {
    all.case::<InlayFit, _, _>(
        "Bonded",
        "straight sides without a gap, held by the bond of the two materials",
        [],
        || InlayFit::Bonded,
    );
    all.case::<InlayFit, _, _>(
        "Lip",
        "a lip under the surface keeps it in, also when the materials do not stick to each other. It is so much wider than the drawing all around, begins so far below the surface and goes down to the floor",
        ["!width", "!below"],
        |width: Length, below: Length| InlayFit::Lip(InlayLip { width, below }),
    );
    all.case::<InlayFit, _, _>(
        "Gap",
        "this much room at all sides and at the floor, for a piece that is printed on its own and goes in later",
        ["gap"],
        InlayFit::Gap,
    );
    all.function(
        "inlaid",
        "lays a drawing into a face as a piece of its own, flush with it, for a second color or material. Give both pieces to one part as two bodies. Without `fit` the sides are straight and without a gap",
        ["solid", "drawing", "on", "depth", "fit"],
        |solid: Solid, drawing: Drawing, on: Skin, depth: Length, fit: Option<InlayFit>| {
            let fit = fit.unwrap_or_default();
            solid.inlaid(&drawing, &on, Inlay { depth, fit })
        },
    );
    all.function(
        "inlaid_along",
        "the same for a drawing that falls from a plane onto a part of any shape, such as a handle. The depth is square to the surface. `stretch` allows a surface that leans more than 1.25",
        ["solid", "drawing", "from", "depth", "fit", "stretch"],
        |solid: Solid, drawing: Drawing, from: Plane, depth: Length, fit: Option<InlayFit>, stretch: Option<f64>| {
            let fit = fit.unwrap_or_default();
            solid.inlaid_along(&drawing, projection(from, stretch)?, Inlay { depth, fit })
        },
    );
    all.open::<Inlaid>();
}

fn nozzles(all: &mut Registry) {
    all.constant(
        "STANDARD_NOZZLE",
        "the most common setting, for a nozzle of 0.4 mm: layers of 0.2 mm, and lines of 0.45 mm",
        Nozzle::STANDARD,
    );
    all.function(
        "nozzle",
        "the line that a printer draws. It is 0.05 to 5 mm wide, and a layer is at least 0.01 mm high and no higher than the line is wide",
        ["!line", "!layer"],
        |line: Length, layer: Length| Nozzle::new(line, layer),
    );
    all.function(
        "line",
        "the width of the line",
        ["nozzle"],
        |own: Nozzle| own.line(),
    );
    all.function(
        "layer",
        "the height of a layer",
        ["nozzle"],
        |own: Nozzle| own.layer(),
    );
    all.function(
        "least_stroke",
        "the least width of a stroke or a standing wall. Slicers leave out what is not wider than the line",
        ["nozzle"],
        |own: Nozzle| own.least_stroke(),
    );
    all.function(
        "least_stroke_on_bed",
        "the same for one that starts on the bed, where lines are often wider",
        ["nozzle"],
        |own: Nozzle| own.least_stroke_on_bed(),
    );
    all.case::<PrintedFace, _, _>(
        "Up",
        "it looks up, so the detail is built from whole layers",
        [],
        || PrintedFace::Up,
    );
    all.case::<PrintedFace, _, _>(
        "Upright",
        "it stands upright, as around a knob, so the detail sticks out sideways",
        [],
        || PrintedFace::Upright,
    );
}

fn prints(all: &mut Registry) {
    all.function(
        "check_drawing",
        "fails with the place and the width when the line cannot draw a stroke or a gap of a drawing or a text",
        ["nozzle", "drawing"],
        |own: Nozzle, drawing: Drawing| own.check_drawing(&drawing),
    );
    all.function(
        "check_relief",
        "fails with the size that works when a height or depth does not show, or hangs in the air",
        ["nozzle", "depth", "face"],
        |own: Nozzle, depth: Length, face: PrintedFace| own.check_relief(depth, face),
    );
    all.function(
        "check_grip",
        "fails with what is left when the line fills the grooves of a grip, or when they lean too much. The part stands upright",
        ["nozzle", "grip"],
        |own: Nozzle, grip: Gripped| own.check_grip(&grip),
    );
    all.function(
        "check_texture",
        "fails with what is left when the line smooths a texture, or when it leans too much",
        ["nozzle", "texture", "face"],
        |own: Nozzle, texture: Textured, face: PrintedFace| own.check_texture(&texture, face),
    );
    all.function(
        "relief",
        "how a height or depth with straight walls prints",
        ["nozzle", "depth", "face"],
        |own: Nozzle, depth: Length, face: PrintedFace| own.relief(depth, face),
    );
    all.function(
        "grip",
        "how a grip prints on a part that stands upright",
        ["nozzle", "grip"],
        |own: Nozzle, grip: Gripped| own.grip(&grip),
    );
    all.function(
        "texture",
        "how a texture prints",
        ["nozzle", "texture", "face"],
        |own: Nozzle, texture: Textured, face: PrintedFace| own.texture(&texture, face),
    );
    all.function(
        "legibility",
        "whether the line can draw the strokes of a drawing or a text, and the gaps in it",
        ["nozzle", "drawing"],
        |own: Nozzle, drawing: Drawing| own.legibility(&drawing),
    );
    all.open::<ReliefPrint>();
    all.open::<GripPrint>();
    all.open::<TexturePrint>();
    all.open::<DrawnWidth>();
    all.open::<Legibility>();
}
