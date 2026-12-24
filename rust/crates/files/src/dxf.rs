//! Drawings in DXF files

mod entities;
mod entity;
mod join;
mod spline;

use std::collections::HashMap;

use bloodcad_kernel::{Chain, Drawing, FillRule, Loop, Path, REACH, ShapeErrorKind::OutOfReach};

use crate::error::{ImportError, ImportErrorKind};
use crate::outline::{check_curves, drawing_of};
use crate::text::{check_length, name, without_mark};
use crate::unit::{FileUnit, Scale};

use entities::{Entities, Entity};
use entity::Kind;
use join::{Piece, join};

/// Ends of different entities closer than this belong together, in mm. Programs round what they
/// write
const JOIN: f64 = 0.001;

/// What to read from a DXF file
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DxfOptions {
    /// Only this layer, or all of them
    pub layer: Option<String>,
    /// The unit of the numbers, whatever the file says. Without it, the file decides, and a file
    /// that names no unit is in millimeters, which [`Dxf::scale`] says
    pub unit: Option<FileUnit>,
}

/// The outlines of a DXF file, in millimeters
#[derive(Clone, Debug, PartialEq)]
pub struct Dxf {
    /// In the order of their first entities in the file
    pub outlines: Vec<DxfOutline>,
    /// Kinds of entities that were left out, such as `TEXT` and `INSERT`, with their number
    pub skipped: Vec<(String, usize)>,
    /// How long one unit of the file is, and whether the file says so
    pub scale: Scale,
}

/// Curves of a DXF file that hang together
#[derive(Clone, Debug, PartialEq)]
pub struct DxfOutline {
    /// The layer of its first curve
    pub layer: String,
    /// The height of the plane that it lies in
    pub height: f64,
    /// Its curves, seen from above
    pub chain: Chain,
}

impl Dxf {
    /// Every outline and its holes, whatever their layer and height
    ///
    /// Fails with `OpenOutline` when the ends of a chain are apart
    pub fn drawing(&self) -> Result<Drawing, ImportError> {
        let loops = self.outlines.iter().map(|o| match &o.chain {
            Chain::Closed(l) => Ok(l.clone()),
            Chain::Open(_) => Err(ImportErrorKind::OpenOutline),
        });
        let loops: Vec<Loop> = loops.collect::<Result<_, _>>()?;
        Ok(drawing_of(&loops, FillRule::EvenOdd)?)
    }
}

/// Kinds of entities that were left out, in the order in which they come up
#[derive(Debug, Default)]
struct Skipped<'a> {
    places: HashMap<&'a [u8], usize>,
    counts: Vec<(String, usize)>,
}

impl<'a> Skipped<'a> {
    fn add(&mut self, kind: &'a [u8]) {
        let place = *self.places.entry(kind).or_insert_with(|| {
            self.counts.push((name(kind), 0));
            self.counts.len() - 1
        });
        self.counts[place].1 += 1;
    }
}

/// Reads the outlines of a text DXF file: LINE, CIRCLE, ARC, ELLIPSE, LWPOLYLINE, POLYLINE and
/// SPLINE
///
/// Curves whose ends meet become one chain, whatever their order and direction. Where more than two
/// ends meet, the chains stop. An entity that leaves the horizontal plane is refused. Blocks, texts,
/// hatches and other kinds are counted in [`Dxf::skipped`]. Fails when nothing is left
pub fn read_dxf(data: &[u8], options: &DxfOptions) -> Result<Dxf, ImportError> {
    check_length(data)?;
    if data.starts_with(b"AutoCAD Binary DXF") {
        return Err(ImportErrorKind::Unsupported.on_line(1));
    }
    let file = Entities::read(without_mark(data))?;
    let scale = match options.unit {
        Some(unit) => unit.into(),
        None => file.scale()?,
    };
    let mut skipped = Skipped::default();
    // with the number of the first entity of each, to give them back in the order of the file
    let mut outlines: Vec<(usize, DxfOutline)> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut count = 0;
    let mut entities = file.iter().enumerate().peekable();
    while let Some((order, e)) = entities.next() {
        let kind = Kind::of(e.kind);
        let mut points: Vec<Entity<'_>> = Vec::new();
        if kind == Kind::Polyline {
            while let Some((_, p)) = entities.next_if(|(_, p)| p.kind == b"VERTEX") {
                points.push(p);
            }
            if entities.next_if(|(_, p)| p.kind == b"SEQEND").is_none() {
                return Err(e.fault(ImportErrorKind::Truncated));
            }
        }
        let layer = e.group(8).map_or_else(|| "0".into(), |g| name(g.value));
        if options.layer.as_ref().is_some_and(|l| *l != layer) {
            continue;
        }
        // group 67 marks what belongs to a sheet of paper and not to the model, and 60 what is not
        // visible
        let is_away = e.count(67)? == Some(1) || e.count(60)? == Some(1);
        let drawn = if is_away {
            None
        } else {
            kind.draw(e, &points, scale.millimeters)?
        };
        let Some((pen, height)) = drawn else {
            skipped.add(e.kind);
            continue;
        };
        // the points are checked as they are drawn, but the height is not one of them
        if height.is_nan() || height.abs() > REACH {
            return Err(e.fault(ImportErrorKind::Shape(OutOfReach.into())));
        }
        count += pen.curve_count();
        check_curves(count).map_err(|kind| e.fault(kind))?;
        match pen.finish(false).map_err(|s| e.fault(s.into()))? {
            Some(chain @ Chain::Closed(_)) => {
                let outline = DxfOutline {
                    layer,
                    height,
                    chain,
                };
                outlines.push((order, outline));
            }
            // the neighbors of a piece this short meet without it, and its own ends would meet each
            // other
            Some(Chain::Open(path)) if !is_dot(&path) => pieces.push(Piece {
                order,
                layer,
                height,
                path,
            }),
            // an entity without length draws nothing
            Some(Chain::Open(_)) | None => {}
        }
    }
    outlines.extend(join(&pieces)?);
    if outlines.is_empty() {
        return Err(ImportErrorKind::Empty.into());
    }
    outlines.sort_by_key(|&(order, _)| order);
    Ok(Dxf {
        outlines: outlines.into_iter().map(|(_, o)| o).collect(),
        skipped: skipped.counts,
        scale,
    })
}

/// Whether everything of a path is so close together that its ends could not be told apart. A thin
/// arc may be long and still end where it starts
fn is_dot(p: &Path) -> bool {
    let first = p.curves().first().map(|c| c.from_point());
    first.is_none_or(|first| {
        let quarters = [0.25, 0.5, 0.75, 1.0];
        p.curves()
            .iter()
            .all(|c| quarters.iter().all(|&t| (c.at(t) - first).len() <= JOIN))
    })
}
