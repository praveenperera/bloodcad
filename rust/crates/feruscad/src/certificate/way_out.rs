//! Looks for a straight way that takes one part away from another one, with a plane for every two
//! groups of triangles

use feruscad_kernel::{ShapeError, V3, check_budget, v3};

use super::hull::{Slab, slab};
use super::shape::{GroupId, Shape};

/// The most steps of one proof. Each is a line of some hundred letters in the file
const MOST_STEPS: usize = 60_000;

/// A way that is square to a plane is tilted by this, so that rounding leaves no doubt on which side
/// of it the way runs. Over the size of a printer, that moves nothing by more than a millionth of a
/// micron
const TILT: f64 = 2e-12;

/// How each shape faces, of which so many directions are tried
const FACINGS: usize = 6;

/// How a part comes away from another one
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Separation {
    /// One plane is between them
    Plane(Plane),
    /// Each step cuts a cell or has the plane for one
    Pieces {
        way: V3,
        first_order: Vec<usize>,
        second_order: Vec<usize>,
        steps: Vec<Step>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plane {
    pub(super) normal: V3,
    pub(super) offset: f64,
}

impl From<Slab> for Plane {
    fn from(slab: Slab) -> Self {
        Self {
            normal: slab.normal,
            offset: slab.offset(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    SplitFirst(usize),
    SplitSecond(usize),
    Plane(Plane),
}

/// Why there is no way out
#[derive(Debug)]
pub(super) enum NoWay {
    /// Something is in the way of each one that was tried
    Blocked,
    /// At least one would have taken more steps than a proof may have
    TooLong,
    /// The budget is used up
    Stopped(ShapeError),
}

/// What a way out has to keep
#[derive(Clone, Copy)]
pub(super) struct Wanted {
    /// How far the second part goes along the way first, in mm
    pub(super) start: f64,
    /// The gap from then on, in mm
    pub(super) gap: f64,
}

/// Two triangles that block some way
type Block = [GroupId; 2];

/// Finds a way out for the second part. `likely` are ways to try before all others
pub(super) fn find(
    first: &Shape,
    second: &Shape,
    wanted: Wanted,
    likely: &[V3],
) -> Result<(Separation, V3), NoWay> {
    if wanted.start == 0.0
        && let Some(found) = slab(&first.points, &second.points, wanted.gap)
    {
        return Ok((Separation::Plane(found.into()), found.normal));
    }
    let ways = ways(first, second, likely);
    for &way in &ways {
        let mut found = Slab::along(way, &first.points, &second.points);
        found.to += wanted.start;
        if found.gap() >= wanted.gap {
            return Ok((Separation::Plane(found.into()), way));
        }
    }
    let mut blocks: Vec<Block> = Vec::new();
    let mut is_long = false;
    for &way in &ways {
        let moved;
        let start = if wanted.start == 0.0 {
            second
        } else {
            moved = second.moved(way * wanted.start);
            &moved
        };
        // what was in the way of another one is often in the way of this one too
        let is_blocked = |[a, b]: &Block| {
            beside(first.points_of(*a), start.points_of(*b), way, wanted.gap).is_none()
        };
        if let Some(at) = blocks.iter().position(is_blocked) {
            blocks[..=at].rotate_right(1);
            continue;
        }
        match along(first, start, way, wanted.gap) {
            Ok(steps) => {
                let found = Separation::Pieces {
                    way,
                    first_order: first.order.clone(),
                    second_order: second.order.clone(),
                    steps,
                };
                return Ok((found, way));
            }
            Err(End::Block(block)) => blocks.insert(0, block),
            Err(End::TooLong) => is_long = true,
            Err(End::Stopped(why)) => return Err(NoWay::Stopped(why)),
        }
    }
    Err(if is_long {
        NoWay::TooLong
    } else {
        NoWay::Blocked
    })
}

/// The ways to try, each once: where the parts face, which is how one slides into the other, along
/// the axes, and away from each other
fn ways(first: &Shape, second: &Shape, likely: &[V3]) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::new();
    let mut add = |way: V3| {
        if way.len() > 0.0 && way.is_finite() {
            // a zero with a sign would show in the file
            let way = way.unit() + v3(0.0, 0.0, 0.0);
            if out.iter().all(|own| own.dot(way) < 1.0 - 1e-12) {
                out.push(way);
            }
        }
    };
    likely.iter().for_each(|&way| add(way));
    let axes = [v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)];
    axes.iter().for_each(|&way| {
        add(way);
        add(-way);
    });
    for shape in [first, second] {
        for way in shape.facings(FACINGS) {
            add(way);
            add(-way);
        }
    }
    add(second.middle() - first.middle());
    // out of a corner, where the part touches more than one side
    for x in [1.0, -1.0, 0.0] {
        for y in [1.0, -1.0, 0.0] {
            for z in [1.0, -1.0, 0.0] {
                add(v3(x, y, z));
            }
        }
    }
    out
}

enum End {
    Block(Block),
    TooLong,
    Stopped(ShapeError),
}

/// The steps that prove one way, or two triangles that meet on it
fn along(first: &Shape, second: &Shape, way: V3, gap: f64) -> Result<Vec<Step>, End> {
    let mut steps = Vec::new();
    let mut cells: Vec<Block> = vec![[0, 0]];
    while let Some([a, b]) = cells.pop() {
        check_budget().map_err(End::Stopped)?;
        if steps.len() >= MOST_STEPS {
            return Err(End::TooLong);
        }
        if let Some(found) = beside(first.points_of(a), second.points_of(b), way, gap) {
            steps.push(Step::Plane(found.into()));
            continue;
        }
        let is_first_wider = first.spread_of(a) >= second.spread_of(b);
        let of_second = second.halves_of(b);
        let of_first = first.halves_of(a);
        // one that is a triangle already leaves the cut to the other
        match of_first.filter(|_| is_first_wider || of_second.is_none()) {
            Some(([front, back], cut)) => {
                steps.push(Step::SplitFirst(cut));
                cells.extend([[back, b], [front, b]]);
            }
            None => {
                let Some(([front, back], cut)) = of_second else {
                    return Err(End::Block([a, b]));
                };
                steps.push(Step::SplitSecond(cut));
                cells.extend([[a, back], [a, front]]);
            }
        }
    }
    Ok(steps)
}

/// A plane between two clouds that the second one never comes back through on its way
fn beside(first: &[V3], second: &[V3], way: V3, gap: f64) -> Option<Slab> {
    let mut found = slab(first, second, gap)?;
    if found.normal.dot(way) < 0.0 {
        // the closest places are on the way, so what counts is how far it passes by
        let flat =
            |points: &[V3]| -> Vec<V3> { points.iter().map(|&p| p - way * p.dot(way)).collect() };
        match slab(&flat(first), &flat(second), gap) {
            Some(aside) => found.normal = aside.normal,
            // the search stops at the first plane that will do, and another one can be better
            None => found.normal = widest(first, second)?,
        }
    }
    let ahead = found.normal.dot(way);
    let is_plain = {
        let (n, w) = (found.normal, way);
        [n.x * w.x, n.y * w.y, n.z * w.z] == [0.0; 3]
    };
    let normal = if ahead < TILT && !is_plain {
        (found.normal + way * (TILT - ahead)).unit()
    } else {
        found.normal
    };
    if normal.dot(way) < 0.0 {
        return None;
    }
    let found = Slab::along(normal, first, second);
    (found.gap() >= gap).then_some(found)
}

/// The normal of the widest gap
fn widest(first: &[V3], second: &[V3]) -> Option<V3> {
    // the hulls are a little closer than what is asked for each time, until they are not
    let (mut low, mut high) = (0.0, f64::INFINITY);
    let mut normal = None;
    for _ in 0..60 {
        let want = if high.is_finite() {
            (low + high) / 2.0
        } else {
            (low * 2.0).max(1e-6)
        };
        match slab(first, second, want) {
            Some(found) => {
                low = found.gap().max(want);
                normal = Some(found.normal);
            }
            None => high = want,
        }
        if high - low <= low * 1e-12 {
            break;
        }
    }
    normal
}
