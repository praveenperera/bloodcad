//! Families of random parts in rows, grids and circles, and beside their mirror images

use bloodcad_kernel::trig::{cos, sin};
use bloodcad_kernel::{
    Axis, Bounds, CopyCircle, CopyRow, Direction, Plane, ShapeError, ShapeErrorKind, Solid, V3, v3,
};

use crate::dice::Dice;
use crate::judge::{Filed, in_file, surrounds};
use crate::machined::{Machined, MachinedPart};

/// How many places in space the copies are compared at
const LOOKS: usize = 60;

/// How far those are from a surface at least, in mm
const CLEAR: f64 = 0.01;

/// A way to repeat a part
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeated {
    /// Along a line
    Row,
    /// Along two lines
    Grid,
    /// Around an axis
    Circle,
    /// Through a plane
    Mirror,
}

/// What to do with a part
enum Way {
    Rows(CopyRow, Option<CopyRow>),
    Circle(CopyCircle),
    Mirror(Plane),
}

/// A part, and how to repeat it
struct RepeatCase {
    part: Solid,
    way: Way,
}

impl Repeated {
    /// All of them
    pub const ALL: [Self; 4] = [Self::Row, Self::Grid, Self::Circle, Self::Mirror];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Grid => "grid",
            Self::Circle => "circle",
            Self::Mirror => "mirror",
        }
    }

    fn case(self, seed: u64) -> Result<RepeatCase, ShapeError> {
        let d = &mut Dice::new(seed ^ 0xc0b1);
        let family = Machined::ALL[d.row(Machined::ALL.len())];
        let part = MachinedPart::build(family, seed)?.solid;
        let bounds = part.bounds();
        let way = match self {
            Self::Row => Way::Rows(row(d, bounds, 5)?, None),
            Self::Grid => Way::Rows(row(d, bounds, 3)?, Some(row(d, bounds, 3)?)),
            Self::Circle => {
                let size = bounds.size().len();
                let through = bounds.center() + d.shift(size);
                let direction = axes(d.pick(4))
                    .map_or_else(|| Direction::new(d.shift(1.0) + v3(0.0, 0.0, 1.5)), Ok)?;
                let degrees = if d.one_in(2) {
                    360.0
                } else {
                    d.between(-360.0, 360.0)
                };
                Way::Circle(CopyCircle {
                    axis: Axis { through, direction },
                    count: 1 + d.row(6),
                    degrees,
                })
            }
            Self::Mirror => {
                let k = d.pick(3);
                let (low, high) = (bounds.low, bounds.high);
                // half of them lie on an end of the part, so that it touches its image
                let share = if d.one_in(2) {
                    1.0
                } else {
                    d.between(0.3, 1.4)
                };
                let direction = axes(k).expect("three axes");
                let through = low + (high - low) * share;
                Way::Mirror(Plane::facing(through, direction)?)
            }
        };
        Ok(RepeatCase { part, way })
    }
}

/// One of the three axes, or none of them
fn axes(k: u64) -> Option<Direction> {
    [Direction::X, Direction::Y, Direction::Z]
        .get(k as usize)
        .copied()
}

/// Half of the rows run along an axis with copies that touch, and the others anywhere
fn row(d: &mut Dice, bounds: Bounds, most: usize) -> Result<CopyRow, ShapeError> {
    let size = bounds.size();
    let count = 1 + d.row(most);
    let k = d.pick(3);
    if d.one_in(2) {
        return Ok(CopyRow {
            along: axes(k).expect("three axes"),
            count,
            spacing: [size.x, size.y, size.z][k as usize] * d.sign(),
        });
    }
    Ok(CopyRow {
        along: Direction::new(d.shift(1.0) + v3(0.0, 0.0, 1.5))?,
        count,
        spacing: size.len() * d.between(0.2, 1.3) * d.sign(),
    })
}

impl Way {
    fn answer(&self, part: &Solid) -> Result<Solid, ShapeError> {
        match *self {
            Self::Rows(row, None) => part.in_row(row),
            Self::Rows(row, Some(column)) => part.in_grid(row, column),
            Self::Circle(circle) => part.in_circle(circle),
            Self::Mirror(plane) => part.with_mirror(plane),
        }
    }

    /// The places of the part that come to a place in space, one for each copy
    fn before(&self, p: V3) -> Vec<V3> {
        match *self {
            Self::Rows(row, column) => {
                let steps = |r: CopyRow| {
                    (0..r.count).map(move |k| r.along.vector() * (r.spacing * k as f64))
                };
                match column {
                    None => steps(row).map(|by| p - by).collect(),
                    Some(column) => steps(row)
                        .flat_map(|a| steps(column).map(move |b| p - a - b))
                        .collect(),
                }
            }
            Self::Circle(CopyCircle {
                axis,
                count,
                degrees,
            }) => {
                let gaps = if degrees.abs() == 360.0 {
                    count
                } else {
                    count.max(2) - 1
                };
                (0..count)
                    .map(|k| turned_back(p, axis, degrees * k as f64 / gaps as f64))
                    .collect()
            }
            Self::Mirror(plane) => {
                let n = plane.normal().vector();
                vec![p, p - n * (2.0 * (p - plane.origin()).dot(n))]
            }
        }
    }
}

/// A place before a turn around an axis, by the part along the axis and the two square to it
fn turned_back(p: V3, axis: Axis, degrees: f64) -> V3 {
    let n = axis.direction.vector();
    let way = p - axis.through;
    let along = n * way.dot(n);
    let out = way - along;
    let turn = degrees.to_radians();
    axis.through + along + out * cos(turn) - n.cross(out) * sin(turn)
}

/// What came out for the part of a seed
pub(crate) fn repeat_answer(
    family: Repeated,
    seed: u64,
) -> Result<Result<Solid, ShapeError>, ShapeError> {
    let c = family.case(seed)?;
    Ok(c.way.answer(&c.part))
}

/// What the judge says about a seed
#[derive(Clone, Debug, Default)]
pub struct RepeatVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// Whether no part came out of the seed
    pub is_unbuilt: bool,
    /// Whether the copies are in nearly perfect contact, which every Boolean refuses
    pub is_refused: bool,
    /// Whether no file can hold the result, as copies can touch at a bare edge
    pub has_no_file: bool,
    /// How many places were compared
    pub samples: usize,
}

/// Repeats the part of a seed and compares the copies with it, place by place
pub fn repeat_judge(family: Repeated, seed: u64) -> RepeatVerdict {
    let mut v = RepeatVerdict::default();
    let Ok(c) = family.case(seed) else {
        v.is_unbuilt = true;
        return v;
    };
    let made = match c.way.answer(&c.part) {
        Ok(made) => made,
        Err(e) if e.kind == ShapeErrorKind::Tangled => {
            v.is_refused = true;
            return v;
        }
        Err(e) => {
            v.faults.push(format!("refused: {e}"));
            return v;
        }
    };
    match in_file(&made) {
        Filed::Sound => {}
        Filed::TouchesItself | Filed::TooThin => v.has_no_file = true,
        Filed::Wrong(faults) => v.faults.push(format!("{faults:?}")),
    }
    let d = &mut Dice::new(seed ^ 0x5eed);
    let (low, size) = (made.bounds().low, made.bounds().size());
    let points = made.points().as_slice();
    for look in 0..LOOKS {
        // most of space around a part is empty, so half of the looks are near a point of it
        let p = if look % 2 == 0 {
            let part = [(); 3].map(|()| d.between(-0.1, 1.1));
            low + v3(size.x * part[0], size.y * part[1], size.z * part[2])
        } else {
            points[d.row(points.len())] + d.tiny_shift(-1.5, 0.5)
        };
        let before = c.way.before(p);
        let is_close = |s: &Solid, p: V3| s.distance_to(p) < CLEAR;
        if is_close(&made, p) || before.iter().any(|&q| is_close(&c.part, q)) {
            continue;
        }
        v.samples += 1;
        let copies = before.iter().filter(|&&q| surrounds(&c.part, q) > 0.5);
        let (is, copies) = (surrounds(&made, p), copies.count());
        let wanted = if copies > 0 { 1.0 } else { 0.0 };
        if (is - wanted).abs() > 0.01 {
            v.faults.push(format!(
                "surrounds {p:?} {is} times, and {copies} copies are there"
            ));
            break;
        }
    }
    v
}
