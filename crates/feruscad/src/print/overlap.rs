//! Whether two bodies of a part share material

use std::ops::ControlFlow;

use feruscad_kernel::{BallRoom, Bounds, Mesh as Triangles, ShapeError, ShapeErrorKind, Solid, V3};

use super::project::Body;
use crate::fault::{Fault, FaultCode, Result};
use crate::text::short;

/// The most work that the search for overlaps may cost, counted in triangles that two pieces are
/// compared with
const MOST_COMPARED: usize = 60_000_000;

/// Bodies may share material up to this thickness in mm, so that rounding in files makes no overlap
///
/// The check of finished files refuses 0.001 mm. It looks at spots of its own and at rounded
/// places, so whatever passes here has to be a little thinner
const THIN: f64 = 0.0009;

/// One connected piece of a body
struct Piece {
    body: usize,
    solid: Solid,
    bounds: Bounds,
}

/// What the search may still cost
struct Work {
    left: usize,
}

impl Work {
    fn spend(&mut self, work: usize) -> Result<()> {
        let Some(left) = self.left.checked_sub(work) else {
            let reason = "they are too detailed and too close together to rule out an overlap. Use fewer bodies or triangles";
            return Err(Fault::new(FaultCode::TooLarge, "bodies", reason));
        };
        self.left = left;
        Ok(())
    }
}

/// Requires that the bodies of a part share no material, since a slicer would have to choose a
/// filament for it. Bodies may touch, and an overlap as thin as the rounding in files does not
/// count
pub(super) fn check_apart(bodies: &[Body]) -> Result<()> {
    check_apart_within(bodies, MOST_COMPARED)
}

/// The same with a limit for the work that it may cost
pub(super) fn check_apart_within(bodies: &[Body], most: usize) -> Result<()> {
    let boxes: Vec<Bounds> = bodies.iter().map(|b| b.mesh.bounds()).collect();
    // only bodies whose boxes meet are worth the work
    let is_close = |i: usize| (0..boxes.len()).any(|j| i != j && do_share(boxes[i], boxes[j]));
    let mut pieces: Vec<Piece> = Vec::new();
    for (body, b) in bodies.iter().enumerate().filter(|&(i, _)| is_close(i)) {
        pieces.extend(solids_of(b)?.into_iter().map(|solid| Piece {
            body,
            bounds: solid.bounds(),
            solid,
        }));
    }
    let mut work = Work { left: most };
    let pairs = close_pieces(&pieces, &mut work)?;
    let triangles = |&(x, y): &(usize, usize)| {
        pieces[x].solid.triangle_count() + pieces[y].solid.triangle_count()
    };
    let bodies_of = |&(x, y): &(usize, usize)| (pieces[x].body, pieces[y].body);
    let shared_by = |&(x, y): &(usize, usize)| {
        let (a, b) = (&bodies[pieces[x].body], &bodies[pieces[y].body]);
        shared_volume(&pieces[x].solid, &pieces[y].solid, a, b)
    };
    for (k, pair) in pairs.iter().enumerate() {
        // a look at the points alone costs far less than a comparison
        work.spend(1 + triangles(pair) / 32)?;
        if are_split(&pieces[pair.0].solid, &pieces[pair.1].solid) {
            continue;
        }
        work.spend(triangles(pair))?;
        let mut shared = shared_by(pair)?;
        if shared == 0.0 {
            continue;
        }
        // the message has the volume of all pieces of these two bodies
        for next in pairs[k + 1..]
            .iter()
            .take_while(|n| bodies_of(n) == bodies_of(pair))
        {
            work.spend(triangles(next))?;
            shared += shared_by(next)?;
        }
        let (i, j) = bodies_of(pair);
        let reason = format!(
            "it shares {} mm3 with body \"{}\". Cut one out of the other",
            short(shared),
            bodies[j].id.as_str()
        );
        return Err(Fault::new(FaultCode::Overlap, subject(&bodies[i]), reason));
    }
    Ok(())
}

fn subject(b: &Body) -> String {
    format!("body \"{}\"", b.id.as_str())
}

/// The pairs of pieces from two bodies whose boxes share more than their borders, sorted by their
/// bodies. The one of the later body comes first
fn close_pieces(pieces: &[Piece], work: &mut Work) -> Result<Vec<(usize, usize)>> {
    let Some(all) = pieces.iter().map(|p| p.bounds).reduce(Bounds::join) else {
        return Ok(Vec::new());
    };
    // along the longest side the fewest pieces lie next to each other
    let size = all.size();
    let along: fn(V3) -> f64 = if size.x >= size.y && size.x >= size.z {
        |p| p.x
    } else if size.y >= size.z {
        |p| p.y
    } else {
        |p| p.z
    };
    let low = |i: usize| along(pieces[i].bounds.low);
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by(|&a, &b| low(a).total_cmp(&low(b)).then(a.cmp(&b)));
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for i in order {
        work.spend(1 + open.len() / 16)?;
        open.retain(|&k| along(pieces[k].bounds.high) > low(i));
        for &k in &open {
            let is_other = pieces[k].body != pieces[i].body;
            if is_other && do_share(pieces[k].bounds, pieces[i].bounds) {
                work.spend(1)?;
                let is_later = pieces[i].body > pieces[k].body;
                found.push(if is_later { (i, k) } else { (k, i) });
            }
        }
        open.push(i);
    }
    found.sort_by_key(|&(a, b)| (pieces[a].body, pieces[b].body, a, b));
    Ok(found)
}

/// Whether two boxes share more than their borders
fn do_share(a: Bounds, b: Bounds) -> bool {
    a.high.x.min(b.high.x) - a.low.x.max(b.low.x) > THIN
        && a.high.y.min(b.high.y) - a.low.y.max(b.low.y) > THIN
        && a.high.z.min(b.high.z) - a.low.z.max(b.low.z) > THIN
}

/// Whether a flat plane is found that has one piece on each side, or at most `THIN` of them on the
/// wrong one
///
/// Walks toward the shortest way between the hulls of both. That is much faster than comparing the
/// surfaces, and a false answer only means that they have to be compared
fn are_split(a: &Solid, b: &Solid) -> bool {
    let (p, q) = (a.points().as_slice(), b.points().as_slice());
    let step = |way: V3| -> ControlFlow<bool, V3> {
        let size = way.len();
        if size < THIN {
            return ControlFlow::Break(false);
        }
        let near = p[1..].iter().fold(
            p[0],
            |near, &x| {
                if x.dot(way) < near.dot(way) { x } else { near }
            },
        );
        let far = q[1..].iter().fold(
            q[0],
            |far, &x| {
                if x.dot(way) > far.dot(way) { x } else { far }
            },
        );
        let step = near - far;
        if step.dot(way) >= -THIN * size {
            return ControlFlow::Break(true);
        }
        // the point nearest to zero between the old way and the new one
        let change = step - way;
        let share = (-way.dot(change) / change.dot(change)).clamp(0.0, 1.0);
        ControlFlow::Continue(way + change * share)
    };
    let found = (0..30).try_fold(p[0] - q[0], |way, _| step(way));
    found.break_value().unwrap_or(false)
}

fn solids_of(b: &Body) -> Result<Vec<Solid>> {
    let places: Vec<[V3; 3]> = b.mesh.places().collect();
    let solids = Triangles::from_places(&places).and_then(Triangles::to_solids);
    solids.map_err(|e| {
        let reason = format!(
            "it cannot be compared with the other bodies: its surface touches or crosses itself ({})",
            e.kind
        );
        Fault::new(FaultCode::BadMesh, subject(b), reason)
    })
}

/// The volume that two solids share, or zero when it is nowhere thicker than the rounding in files
fn shared_volume(a: &Solid, b: &Solid, of_a: &Body, of_b: &Body) -> Result<f64> {
    let unclear = |why: String| {
        let reason = format!(
            "it is so close to body \"{}\" that an overlap cannot be ruled out. Move one of them slightly ({why})",
            of_b.id.as_str(),
        );
        Err(Fault::new(FaultCode::Overlap, subject(of_a), reason))
    };
    let shared = match a.intersect(b) {
        Ok(shared) => shared,
        Err(e) if e.kind == ShapeErrorKind::Nothing => return Ok(0.0),
        Err(e) => return unclear(e.kind.to_string()),
    };
    match thickness_of(&shared) {
        Ok(Thickness::Overlap) => Ok(shared.volume()),
        Ok(Thickness::Rounding) => Ok(0.0),
        Ok(Thickness::Unknown) => unclear("what they share has too much detail".into()),
        Err(e) => unclear(e.kind.to_string()),
    }
}

/// How thick the material is that two bodies share
enum Thickness {
    /// Somewhere more than `THIN`
    Overlap,
    /// Nowhere more than the rounding in files
    Rounding,
    /// The search gave up
    Unknown,
}

/// Looks for a place where a ball with the diameter `THIN` fits. An average would hide a deep spot
/// next to a wide thin one
fn thickness_of(shared: &Solid) -> std::result::Result<Thickness, ShapeError> {
    if 2.0 * shared.volume() > THIN * shared.area() {
        return Ok(Thickness::Overlap);
    }
    Ok(match shared.room_for_ball(THIN / 2.0)? {
        BallRoom::Found(_) => Thickness::Overlap,
        BallRoom::Nowhere => Thickness::Rounding,
        BallRoom::Unknown => Thickness::Unknown,
    })
}
