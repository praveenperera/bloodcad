//! Drawings in SVG files

mod element;
mod length;
mod path;
mod scan;
mod transform;

use feruscad_kernel::{Affine2, Chain, Drawing, FillRule, Loop, ShapeErrorKind::OutOfReach};

use crate::error::{ImportError, ImportErrorKind};
use crate::outline::drawing_of;
use crate::skipped::Skipped;
use crate::text::{check_length, name as read_name, without_mark};
use crate::unit::ScaleSource;
use crate::xml::{Element, Step, Walk};

use length::{Page, look, styled};
use path::Pen;
use transform::transform;

/// The size of one unit of an SVG file
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SvgScale {
    /// What the file says. A `width` in mm, cm, in, pt, pc or Q sets the scale together with the
    /// `viewBox`. A file without such a size has one mm per unit, as pixels have no size of their
    /// own, and [`Svg::source`] says so
    #[default]
    FromFile,
    /// This many mm per unit, whatever the file says
    Millimeters(f64),
}

/// The shapes of an SVG file, in millimeters and with y up
#[derive(Clone, Debug, PartialEq)]
pub struct Svg {
    /// In the order of the file
    pub shapes: Vec<SvgShape>,
    /// What was left out although it may matter, with its number: elements such as `text` and `use`,
    /// which show something, `style`, whose rules may hide shapes or change what is filled,
    /// `clip-path` and `mask` on elements that are whole here, and each `hidden shape`
    pub skipped: Vec<(String, usize)>,
    /// Who says how large the drawing is
    pub source: ScaleSource,
}

/// One element, such as a path or a circle
#[derive(Clone, Debug, PartialEq)]
pub struct SvgShape {
    /// Its `id`, or empty
    pub id: String,
    /// Which of the areas inside its outlines are filled
    pub rule: FillRule,
    /// Its outlines
    pub chains: Vec<Chain>,
}

/// The loops of chains that are all closed
fn closed_loops<'a>(
    chains: impl IntoIterator<Item = &'a Chain>,
) -> Result<Vec<Loop>, ImportErrorKind> {
    let loops = chains.into_iter().map(|c| match c {
        Chain::Closed(l) => Ok(l.clone()),
        Chain::Open(_) => Err(ImportErrorKind::OpenOutline),
    });
    loops.collect()
}

impl SvgShape {
    /// The filled area of the shape by its own fill rule
    ///
    /// Fails with `OpenOutline` when the ends of a chain are apart, and with `OutlinesMeet` when
    /// two of them cross or touch
    pub fn drawing(&self) -> Result<Drawing, ImportError> {
        Ok(drawing_of(&closed_loops(&self.chains)?, self.rule)?)
    }
}

impl Svg {
    /// All shapes together as a drawing to cut out: outlines and holes take turns from the outside
    /// in
    ///
    /// Fails as [`SvgShape::drawing`] does
    pub fn drawing(&self) -> Result<Drawing, ImportError> {
        let loops = closed_loops(self.shapes.iter().flat_map(|s| &s.chains))?;
        Ok(drawing_of(&loops, FillRule::EvenOdd)?)
    }
}

/// Properties that move an element, with lengths and an order of their own in a `style` attribute
const MOVES: [&str; 4] = ["transform", "translate", "rotate", "scale"];
/// Elements whose content is not drawn where it stands
const HIDDEN: [&str; 13] = [
    "defs",
    "clipPath",
    "mask",
    "pattern",
    "marker",
    "symbol",
    "metadata",
    "title",
    "desc",
    "style",
    "script",
    "namedview",
    "filter",
];
/// Elements that show something the reader does not know
const UNKNOWN: [&str; 6] = [
    "text",
    "flowRoot",
    "use",
    "image",
    "foreignObject",
    "switch",
];

/// Elements that draw something
const SHAPES: [&str; 7] = [
    "path", "rect", "circle", "ellipse", "line", "polyline", "polygon",
];
/// Properties that cut something off an element
const CUTS: [&str; 2] = ["clip-path", "mask"];

/// How the content of an element shows
#[derive(Clone, Copy, Debug)]
enum Inside {
    Drawn(State),
    /// Not at all, as somebody hid it
    Hidden,
    /// Not where it stands, but where other elements use it
    Defined,
}

/// What an element hands down to the ones inside it
#[derive(Clone, Copy, Debug)]
struct State {
    place: Affine2,
    rule: FillRule,
    is_shown: bool,
}

/// Reads the shapes of an SVG file: paths, rectangles, circles, ellipses, lines and polygons
///
/// Transforms of the elements and the groups around them apply, but one inside a `style` attribute
/// is refused. `display: none` hides an element, and so does `visibility: hidden`, unless one inside
/// is visible again. Hidden shapes are counted in [`Svg::skipped`]. Fill rules count from attributes and `style` attributes, but not from style
/// sheets. Those are counted too, and so are text, images, copies made with `use`, and everything
/// that a `clip-path` or a `mask` cuts, which stays whole. Fails when nothing is left
///
/// In a file with a real size, the left upper corner of the page is the origin, so everything lies
/// below it. Otherwise shapes stay at the numbers of the file, apart from the scale and the turned y
pub fn read_svg(data: &[u8], scale: SvgScale) -> Result<Svg, ImportError> {
    check_length(data)?;
    // old programs write names in other encodings, and everything else is plain letters
    let text = String::from_utf8_lossy(without_mark(data));
    let mut walk = Walk::new(&text);
    let mut out = Reader {
        scale,
        source: ScaleSource::Assumed,
        states: Vec::new(),
        shapes: Vec::new(),
        skipped: Skipped::default(),
        curves: 0,
    };
    // the last element was a style sheet, which counts wherever it stands
    let mut is_sheet = false;
    loop {
        match walk.next()? {
            Step::Open(e) => {
                is_sheet = e.name() == "style";
                let state = out.open(&e)?;
                out.states.push(state);
            }
            Step::Close { has_said } => {
                out.skipped.add("style", usize::from(is_sheet && has_said));
                is_sheet = false;
                out.states.pop();
            }
            Step::End => break,
        }
    }
    if out.shapes.is_empty() {
        return Err(ImportErrorKind::Empty.into());
    }
    out.skipped.add("style", walk.linked());
    Ok(Svg {
        shapes: out.shapes,
        skipped: out.skipped.into_counts(),
        source: out.source,
    })
}

struct Reader {
    scale: SvgScale,
    source: ScaleSource,
    /// One for each open element
    states: Vec<Inside>,
    shapes: Vec<SvgShape>,
    skipped: Skipped,
    /// The curves of all shapes
    curves: usize,
}

impl Reader {
    /// The state of a file before its outermost element, which has to be a drawing
    fn root(&mut self, e: &Element<'_>) -> Result<State, ImportError> {
        if e.name() != "svg" {
            return Err(e.fault(ImportErrorKind::BadSyntax));
        }
        // its middle is the middle of the window of a browser, which a file does not have
        for key in MOVES {
            if look(e, key)?.is_some_and(|v| v != "none") {
                return Err(e.fault(ImportErrorKind::Unsupported));
            }
        }
        let place = match self.scale {
            SvgScale::Millimeters(mm) => {
                self.source = ScaleSource::Caller;
                caller_scale(mm)?
            }
            SvgScale::FromFile => {
                if let Some(page) = Page::of(e)? {
                    self.source = ScaleSource::File;
                    page.place()
                } else {
                    Affine2::scale(1.0, -1.0)
                }
            }
        };
        Ok(State {
            place,
            rule: FillRule::NonZero,
            is_shown: true,
        })
    }

    /// Draws an element, and gives what it hands down
    fn open(&mut self, e: &Element<'_>) -> Result<Inside, ImportError> {
        let is_root = self.states.is_empty();
        let handed = match self.states.last() {
            Some(&state) => state,
            None => Inside::Drawn(self.root(e)?),
        };
        let name = e.name();
        let is_shape = SHAPES.contains(&name);
        let mut state = match handed {
            _ if HIDDEN.contains(&name) => return Ok(Inside::Defined),
            Inside::Drawn(state) => state,
            Inside::Hidden => {
                self.skipped.add("hidden shape", usize::from(is_shape));
                return Ok(Inside::Hidden);
            }
            Inside::Defined => return Ok(Inside::Defined),
        };
        if let Some(rule) = look(e, "fill-rule")? {
            state.rule = if rule == "evenodd" {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            };
        }
        // unlike `display`, an element inside can turn this back on
        if let Some(v) = look(e, "visibility")?
            && v != "inherit"
        {
            state.is_shown = v != "hidden" && v != "collapse";
        }
        let is_gone = look(e, "display")?.is_some_and(|v| v == "none");
        if is_gone || !state.is_shown {
            self.skipped.add("hidden shape", usize::from(is_shape));
        }
        if is_gone {
            return Ok(Inside::Hidden);
        }
        if UNKNOWN.contains(&name) {
            self.skipped.add(name, usize::from(state.is_shown));
            return Ok(Inside::Defined);
        }
        for key in CUTS {
            let cuts = look(e, key)?.is_some_and(|v| v != "none");
            self.skipped.add(key, usize::from(cuts && state.is_shown));
        }
        if is_root {
            return Ok(Inside::Drawn(state));
        }
        // a drawing inside a drawing has a place and scale of its own
        if name == "svg" {
            return Err(e.fault(ImportErrorKind::Unsupported));
        }
        for key in MOVES {
            if styled(e, key)?.is_some_and(|v| v != "none") {
                return Err(e.fault(ImportErrorKind::Unsupported));
            }
        }
        if let Some(text) = e.text("transform")? {
            let own = transform(&text).map_err(|kind| e.fault(kind))?;
            state.place = own.then(state.place);
        }
        if state.is_shown {
            self.draw(e, state)?;
        }
        Ok(Inside::Drawn(state))
    }

    fn draw(&mut self, e: &Element<'_>, state: State) -> Result<(), ImportError> {
        let mut pen = Pen::new(state.place, self.curves);
        element::draw(&mut pen, e)?;
        let (chains, curves) = pen.into_chains();
        self.curves = curves;
        if !chains.is_empty() {
            self.shapes.push(SvgShape {
                id: read_name(e.text("id")?.unwrap_or_default().as_bytes()),
                rule: state.rule,
                chains,
            });
        }
        Ok(())
    }
}

/// The millimeters in a unit that the caller names. The y axis of SVG points down, so y changes its
/// sign, and a size below zero would turn the drawing around without a word
fn caller_scale(mm: f64) -> Result<Affine2, ImportErrorKind> {
    if mm > 1e6 {
        Err(ImportErrorKind::ScaleTooLarge)
    } else if mm.is_nan() || mm <= 0.0 {
        Err(ImportErrorKind::Shape(OutOfReach.into()))
    } else {
        Ok(Affine2::scale(mm, -mm))
    }
}

/// Reads the `d` text of one SVG path. `scale` is the size of its unit in mm
pub fn read_svg_path(d: &str, scale: f64) -> Result<Vec<Chain>, ImportError> {
    check_length(d.as_bytes())?;
    let mut pen = Pen::new(caller_scale(scale)?, 0);
    pen.path(d)?;
    let (chains, _) = pen.into_chains();
    if chains.is_empty() {
        return Err(ImportErrorKind::Empty.into());
    }
    Ok(chains)
}
