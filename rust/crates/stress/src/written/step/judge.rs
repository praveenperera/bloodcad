//! What a reader finds in a STEP file, against what was written

use bloodcad_files::{StepBody, StepModel, read_step};
use bloodcad_kernel::{Affine, Solid, Tolerance, V3};

use super::WrittenBody;

/// How far a corner may be from the exact surface, in mm. The files count in feet too
const EXACT: f64 = 1e-6;
/// How far the middle of a triangle may be from it. The tolerance of 0.01 holds along each of the two
/// ways that a surface bends
const CHORD: f64 = 0.0201;

/// How far apart two places put a body of this size at most
fn gap(a: Affine, b: Affine) -> f64 {
    let far = |x: V3, y: V3| (x - y).len();
    far(a.origin, b.origin) + 100.0 * (far(a.x, b.x) + far(a.y, b.y) + far(a.z, b.z))
}

/// The largest distance from the surface for the corners and the middles of all triangles
fn off(solid: &Solid, wanted: &WrittenBody) -> (f64, f64) {
    let Affine { x, y, z, origin } = wanted.shape.drawn;
    let back = |p: V3| {
        let p = p - origin;
        wanted
            .shape
            .distance(V3 {
                x: p.dot(x),
                y: p.dot(y),
                z: p.dot(z),
            })
            .abs()
    };
    let corners = solid.points().iter().map(|&p| back(p));
    let middles = solid
        .places()
        .map(|[a, b, c]| back((a + b + c) * (1.0 / 3.0)));
    (corners.fold(0.0, f64::max), middles.fold(0.0, f64::max))
}

fn body_fault(found: &StepBody, wanted: &WrittenBody) -> Option<String> {
    let shape = match &found.shape {
        Ok(shape) => shape,
        Err(e) => return Some(format!("cannot be read: {e}")),
    };
    let solid = shape.painted.solid();
    let (corner, middle) = off(solid, wanted);
    if corner > EXACT || middle > CHORD {
        return Some(format!(
            "a corner is {corner:.1e} mm and a triangle {middle:.1e} mm beside the surface"
        ));
    }
    let (volume, right) = (solid.volume(), wanted.shape.volume());
    if (volume - right).abs() > CHORD * solid.area() {
        return Some(format!("{volume} mm3 instead of {right}"));
    }
    if shape.painted.color() != wanted.color {
        let (is, right) = (shape.painted.color(), wanted.color);
        return Some(format!("the color {is:?} instead of {right:?}"));
    }
    if found.places.len() != wanted.places.len() {
        let (is, right) = (found.places.len(), wanted.places.len());
        return Some(format!("{is} places instead of {right}"));
    }
    let mut left: Vec<Affine> = found.places.iter().map(|p| p.map()).collect();
    for &place in &wanted.places {
        let near = left.iter().position(|&p| gap(p, place) < EXACT);
        let Some(near) = near else {
            return Some("it lies at another place".into());
        };
        left.swap_remove(near);
    }
    None
}

fn fault_of(found: &StepModel, wanted: &[WrittenBody]) -> Option<String> {
    if found.bodies.len() != wanted.len() {
        let (is, right) = (found.bodies.len(), wanted.len());
        return Some(format!("{is} bodies instead of {right}"));
    }
    wanted.iter().find_map(|w| {
        let name = &w.name;
        let Ok(body) = found.body(name) else {
            return Some(format!("no body is called {name}"));
        };
        body_fault(body, w).map(|fault| format!("{name}: {fault}"))
    })
}

/// Reads a file, and says why it is refused or what is wrong in it
pub(in crate::written) fn judged(
    data: &[u8],
    wanted: Option<&[WrittenBody]>,
) -> Result<Option<String>, String> {
    let found = read_step(data, Tolerance::STANDARD).map_err(|e| e.to_string())?;
    Ok(wanted.and_then(|wanted| fault_of(&found, wanted)))
}
