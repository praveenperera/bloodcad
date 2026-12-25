//! Drawings of other programs

use feruscad_files::{self as files, DxfOptions, ImportErrorKind, ScaleSource, SvgScale};
use feruscad_kernel::{Chain, FillRule};
use feruscad_units::Length;

use super::refused;
use crate::drawing::{Drawing, Loop};
use crate::fault::Result;
use crate::path::Path;

/// The outlines of a DXF or SVG file, in millimeters and with y up
#[derive(Clone, Debug)]
pub struct DrawingFile {
    format: &'static str,
    outlines: Vec<FileOutline>,
    skipped: Vec<(String, usize)>,
    source: ScaleSource,
}

/// Curves that belong together: a chain of a DXF file, or an element of an SVG file
#[derive(Clone, Debug)]
pub struct FileOutline {
    format: &'static str,
    name: String,
    height: Length,
    rule: FillRule,
    chains: Vec<Chain>,
}

impl DrawingFile {
    /// A DXF file in text form
    ///
    /// Curves whose ends meet become one outline. The unit comes from the file, unless `options`
    /// name another one. [`DrawingFile::scale_source`] says when neither does
    pub fn dxf(bytes: &[u8], options: &DxfOptions) -> Result<Self> {
        let format = "DXF file";
        let file = files::read_dxf(bytes, options).map_err(|e| refused(format, e))?;
        let outlines = file.outlines.into_iter().map(|o| FileOutline {
            format,
            name: o.layer,
            height: Length::mm(o.height),
            rule: FillRule::EvenOdd,
            chains: vec![o.chain],
        });
        Ok(Self {
            format,
            outlines: outlines.collect(),
            skipped: file.skipped,
            source: file.scale.source,
        })
    }

    /// An SVG file. A `width` in real units sets the scale. Without one, a unit is a millimeter, as
    /// [`DrawingFile::scale_source`] says
    pub fn svg(bytes: &[u8]) -> Result<Self> {
        Self::svg_at(bytes, SvgScale::FromFile)
    }

    /// An SVG file whose unit has this length, whatever the file says
    pub fn svg_in(bytes: &[u8], unit: Length) -> Result<Self> {
        Self::svg_at(bytes, SvgScale::Millimeters(unit.in_mm()))
    }

    fn svg_at(bytes: &[u8], scale: SvgScale) -> Result<Self> {
        let format = "SVG file";
        let file = files::read_svg(bytes, scale).map_err(|e| refused(format, e))?;
        let outlines = file.shapes.into_iter().map(|s| FileOutline {
            format,
            name: s.id,
            height: Length::mm(0.0),
            rule: s.rule,
            chains: s.chains,
        });
        Ok(Self {
            format,
            outlines: outlines.collect(),
            skipped: file.skipped,
            source: file.source,
        })
    }

    /// The `d` text of one SVG path, as icons in web pages have it, whose unit has this length
    pub fn svg_path(d: &str, unit: Length) -> Result<Self> {
        let format = "SVG path";
        let chains = files::read_svg_path(d, unit.in_mm()).map_err(|e| refused(format, e))?;
        Ok(Self {
            format,
            outlines: vec![FileOutline {
                format,
                name: String::new(),
                height: Length::mm(0.0),
                rule: FillRule::NonZero,
                chains,
            }],
            skipped: Vec::new(),
            source: ScaleSource::Caller,
        })
    }

    /// All outlines, in the order of the file. At least one
    pub fn outlines(&self) -> &[FileOutline] {
        &self.outlines
    }

    /// Kinds of content that are left out, such as `text`, with how many there are of each
    pub fn skipped(&self) -> &[(String, usize)] {
        &self.skipped
    }

    /// Who says how large the drawing is. With `Assumed`, check a size before you use it
    pub fn scale_source(&self) -> ScaleSource {
        self.source
    }

    /// Everything together: outlines and holes take turns from the outside in
    ///
    /// Fails when an outline is open, or when two cross or touch. Take the outlines one by one then
    pub fn drawing(&self) -> Result<Drawing> {
        drawing_of(self.format, &self.outlines, FillRule::EvenOdd)
    }
}

impl FileOutline {
    /// The layer of a DXF file, or the `id` of an SVG file, which may be empty
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The height of its plane in a DXF file. An SVG file is flat
    pub fn height(&self) -> Length {
        self.height
    }

    /// The filled area. Fails when an outline is open
    pub fn drawing(&self) -> Result<Drawing> {
        drawing_of(self.format, std::slice::from_ref(self), self.rule)
    }

    /// Its closed outlines, without a word about which one is a hole
    pub fn loops(&self) -> Result<Vec<Loop>> {
        let closed = self.chains.iter().filter_map(|c| match c {
            Chain::Closed(l) => Some(Loop::of_kernel(l.clone(), self.format)),
            Chain::Open(_) => None,
        });
        closed.collect()
    }

    /// Its open rows of curves, such as single lines. [`Path::close`] joins the ends of one
    pub fn open_paths(&self) -> Vec<Path> {
        let open = self.chains.iter().filter_map(|c| match c {
            Chain::Open(p) => Some(Path::from(p.clone())),
            Chain::Closed(_) => None,
        });
        open.collect()
    }
}

fn drawing_of(format: &str, outlines: &[FileOutline], rule: FillRule) -> Result<Drawing> {
    let loops = outlines.iter().flat_map(|o| &o.chains).map(|c| match c {
        Chain::Closed(l) => Ok(l.clone()),
        Chain::Open(_) => Err(ImportErrorKind::OpenOutline),
    });
    let made = loops
        .collect::<std::result::Result<Vec<_>, _>>()
        .and_then(|loops| files::drawing_of(&loops, rule));
    let made = made.map_err(|kind| refused(format, kind.into()))?;
    Ok(Drawing::from(made))
}
