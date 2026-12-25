//! Reads STEP files of other programs

mod book;
mod colors;
mod curves;
mod drawing;
mod fault;
mod frame;
mod groups;
mod links;
mod model;
mod scan;
mod splines;
mod surfaces;
mod tree;
mod units;

use std::collections::HashMap;

use feruscad_kernel::{Bounds, Tolerance, TrimmedBody, TrimmedErrorKind};

pub use fault::StepFault;
pub use model::{StepBody, StepMissing, StepModel, StepShape};

use crate::error::{ImportError, ImportErrorKind::Empty};
use book::Book;
use drawing::Drawing;
use tree::Leaf;

/// The farthest that an edge may be from the surface of a face beside it, in mm
///
/// In the bodies of makers that were looked at, edges miss by less than 0.00001 mm, or by far more
/// when a corner is wrong. The corners of the solid lie on the edges, so more would bend its faces
pub const MOST_EDGE_GAP: f64 = 0.05;

/// Corners of a file that are this close are one, in mm, when its faces do not hang together
/// otherwise
const SEW: f64 = 1e-5;

/// Reads a STEP file: AP203, AP214 and AP242, in any unit
///
/// Reads bodies with flat, cylindrical, conical, spherical, ring and spline faces, and with those
/// that a circle, an ellipse or a spline leaves behind when it is turned or pulled. With them come
/// the assembly, the names and one color for each body. A plain face keeps its exact surface, so a
/// bore of 22 mm is 22 mm wide for everything that measures. A body with any other face is listed
/// with a [`StepFault`]
///
/// Fails when the file itself is damaged, and with [`Empty`] when it has no body
pub fn read_step(data: &[u8], tolerance: Tolerance) -> Result<StepModel, ImportError> {
    let book = Book::read(data)?;
    let leaves = book.leaves()?;
    if leaves.is_empty() {
        return Err(Empty.into());
    }
    let unit = leaves.iter().find_map(|l| l.units).map(|u| u.scale);
    let colors = book.colors();
    let mut models: HashMap<_, Vec<usize>> = HashMap::new();
    let mut bodies = Vec::with_capacity(leaves.len());
    for (i, leaf) in leaves.into_iter().enumerate() {
        if let Some(model) = leaf.model {
            models.entry(model).or_default().push(i);
        }
        let (mut shape, span) = shape_of(&book, &leaf, tolerance);
        if let (Ok(shape), Some(&color)) = (&mut shape, colors.get(&leaf.id)) {
            shape.painted = shape.painted.with_color(color);
        }
        bodies.push(StepBody {
            name: leaf.name,
            places: leaf.places,
            shape,
            span,
        });
    }
    // one surface of a model inside another one is a hollow or a body of its own, and nothing tells
    // which
    for shells in models.values() {
        for i in nested(shells, &bodies) {
            bodies[i].shape = Err(StepFault::Nested);
        }
    }
    Ok(StepModel { bodies, unit })
}

/// The bodies that lie in another one of the same model, or around one
fn nested(shells: &[usize], bodies: &[StepBody]) -> Vec<usize> {
    let span = |&i: &usize| Some((i, bodies[i].span?));
    let mut boxes: Vec<(usize, Bounds)> = shells.iter().filter_map(span).collect();
    boxes.sort_by(|(_, a), (_, b)| a.low.x.total_cmp(&b.low.x));
    let mut out = Vec::new();
    for (at, &(i, a)) in boxes.iter().enumerate() {
        // a box that starts behind the end of this one is neither in it nor around it
        let near = boxes[at + 1..]
            .iter()
            .take_while(|(_, b)| b.low.x <= a.high.x);
        for &(j, b) in near {
            if a.holds(b) || b.holds(a) {
                out.extend([i, j]);
            }
        }
    }
    out
}

/// The shape of a body, and the box around its edges
fn shape_of(
    book: &Book<'_>,
    leaf: &Leaf,
    tolerance: Tolerance,
) -> (Result<StepShape, StepFault>, Option<Bounds>) {
    let Some(units) = leaf.units else {
        return (Err(StepFault::Damaged(book.no_unit(leaf.id))), None);
    };
    let drawn = Drawing::of(book, leaf.id, units);
    let shape = match leaf.fault.clone().or(drawn.fault) {
        Some(fault) => Err(fault),
        None => solid_of(drawn.body, tolerance),
    };
    (shape, drawn.span)
}

fn solid_of(mut body: TrimmedBody, tolerance: Tolerance) -> Result<StepShape, StepFault> {
    use TrimmedErrorKind::{BrokenOutline, OpenEdge};
    let mut off = body.off(tolerance);
    // some files give each face its own corners and edges
    if off.is_err_and(|e| matches!(e.kind, OpenEdge | BrokenOutline { .. })) {
        body = body.sewn(SEW);
        off = body.off(tolerance);
    }
    // and some have a face whose outline runs against all its neighbors
    if off.is_err_and(|e| e.kind == OpenEdge) {
        body = body.with_outlines_agreeing();
        off = body.off(tolerance);
    }
    let off = off.map_err(StepFault::Broken)?;
    if off > MOST_EDGE_GAP {
        return Err(StepFault::Apart { gap: off });
    }
    let solid = body.to_solid(tolerance).map_err(StepFault::Broken)?;
    Ok(StepShape {
        painted: solid.painted(),
        off,
    })
}
