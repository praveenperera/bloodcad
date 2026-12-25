//! Hard flat drawings, and what must hold for their Booleans, offsets and cut corners

use std::f64::consts::PI;

use feruscad_check::{Limits, read_bytes};
use feruscad_kernel::trig::atan2;
use feruscad_kernel::{
    Affine2, CornerCut, CornerJoin, Curve, Drawing, FileError, FileMesh, FillRule, Loop, Place,
    Plane, PlaneName, RectanglePosition, ShapeError, ShapeErrorKind, Tolerance, V2, toward,
};

use crate::dice::Dice;

/// A family of hard drawings
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flat {
    /// Blocks and round bars on a common grid, so edges coincide and corners touch
    Grid,
    /// The same grid turned, so shared edges agree only up to rounding
    Turned,
    /// Edges 1e-1 to 1e-10 mm apart
    Flush,
    /// Frames with walls down to 0.4 mm
    Walls,
    /// Sizes from 1 to 400 mm in one drawing
    Sizes,
    /// Ellipses, dented polygons and smooth curves
    Bent,
}

type Made = Result<Drawing, ShapeError>;

impl Flat {
    /// All of them
    pub const ALL: [Self; 6] = [
        Self::Grid,
        Self::Turned,
        Self::Flush,
        Self::Walls,
        Self::Sizes,
        Self::Bent,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Turned => "turned",
            Self::Flush => "flush",
            Self::Walls => "walls",
            Self::Sizes => "sizes",
            Self::Bent => "bent",
        }
    }

    pub(crate) fn shape(self, d: &mut Dice) -> Made {
        match self {
            Self::Grid | Self::Turned => {
                Drawing::join_all(&[&bar(d, 1.0, 0.5)?, &bar(d, 1.0, 0.5)?, &bar(d, 1.0, 0.5)?])
            }
            Self::Flush => {
                let off = d.tiny(-10.0, -1.0);
                let first = bar(d, 1.0, 0.5)?;
                first.join(&bar(d, 1.0, 0.5)?.moved(Affine2::shift(off, -off))?)
            }
            Self::Walls => {
                let size = d.between(3.0, 40.0);
                let whole = bar(d, size, 0.5)?;
                whole.cut(&whole.offset(-d.between(0.4, 0.6), CornerJoin::Round)?)
            }
            Self::Sizes => {
                let large = d.between(1.0, 60.0);
                let first = bar(d, large, 1.0)?;
                let small = d.between(1.0, 3.0);
                first.join(&bar(d, small, 1.0)?)
            }
            Self::Bent => {
                let r = d.between(1.0, 5.0);
                let outline = match d.pick(4) {
                    0 => Loop::ellipse(r, d.between(0.5, 4.0)),
                    1 => {
                        let sides = 3 + d.row(5);
                        Loop::polysides(r, sides, d.between(-0.15, 0.15) * r)
                    }
                    2 => Loop::soft_rectangle(2.0 * r, r, 0.5 * r, 0.2 * r),
                    _ => {
                        let corner = |i| toward(f64::from(i) * 51.0) * (r * d.between(0.8, 1.3));
                        let points: Vec<V2> = (0..7).map(corner).collect();
                        Loop::through(&points)
                    }
                };
                let turn = Affine2::turn(d.between(0.0, 360.0));
                let x = d.between(-4.0, 4.0);
                put(outline?, turn.then(Affine2::shift(x, d.between(-4.0, 4.0))))
            }
        }
    }

    /// Both drawings of a seed
    pub fn pair(self, seed: u64) -> Result<[Drawing; 2], ShapeError> {
        let mut d = Dice::new(seed);
        let (a, b) = (self.shape(&mut d)?, self.shape(&mut d)?);
        if self == Self::Turned {
            let turn = Affine2::turn(d.between(0.0, 360.0));
            Ok([a.moved(turn)?, b.moved(turn)?])
        } else {
            Ok([a, b])
        }
    }
}

fn bar(d: &mut Dice, size: f64, step: f64) -> Made {
    // the first number decides the outline, the rest its size and place
    let mut some = |n| d.pick(n) as f64;
    let w = size * (1.0 + step * some(7));
    let h = size * (1.0 + step * some(7));
    let outline = match some(4) as u32 {
        0 => Loop::circle(w / 2.0),
        1 => Loop::rounded_rectangle(w, h, w.min(h) / 4.0, RectanglePosition::default()),
        _ => Loop::rectangle(w, h, RectanglePosition::default()),
    };
    let x = size * step * some(12);
    let y = size * step * some(12);
    put(outline?, Affine2::shift(x, y))
}

fn put(outline: Loop, m: Affine2) -> Made {
    Drawing::from_loops(&[outline], FillRule::EvenOdd)?.moved(m)
}

/// What is done to the drawings of a seed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// `a` and `b`
    Join,
    /// `a` without `b`
    Cut,
    /// What `a` and `b` share
    Common,
    /// An offset of `a` outward
    Grow,
    /// The same inward
    Shrink,
    /// Round corners on `a`
    Round,
    /// Cut corners on `a`
    Bevel,
}

impl Work {
    /// All of them
    pub const ALL: [Self; 7] = [
        Self::Join,
        Self::Cut,
        Self::Common,
        Self::Grow,
        Self::Shrink,
        Self::Round,
        Self::Bevel,
    ];

    /// Does it, with offsets by `width`
    pub fn of(self, [a, b]: &[Drawing; 2], width: f64) -> Made {
        match self {
            Self::Join => a.join(b),
            Self::Cut => a.cut(b),
            Self::Common => a.common(b),
            Self::Grow => a.offset(width, CornerJoin::Round),
            Self::Shrink => a.offset(-width, CornerJoin::Round),
            Self::Round => a.cut_corners(CornerCut::Round(0.1), |_| true),
            Self::Bevel => a.cut_corners(CornerCut::Bevel(0.1), |_| true),
        }
    }
}

/// What the judge says about a pair of drawings
#[derive(Clone, Debug, Default)]
pub struct FlatVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// What was refused, rightly or not
    pub refused: Vec<Work>,
    /// How many random points were far enough from an edge to count
    pub samples: usize,
    /// How many solids were made of the results
    pub solids: usize,
}

/// The sizes that a seed gives to its judge
pub struct Sizes {
    dice: Dice,
    /// The height of the solids
    pub height: f64,
    /// How far the edges move in an offset
    pub width: f64,
}

impl Sizes {
    /// The sizes of a seed
    pub fn new(seed: u64) -> Self {
        let mut dice = Dice::new(seed ^ 0x5eed);
        Self {
            height: dice.between(0.4, 10.0),
            width: dice.between(0.2, 0.9),
            dice,
        }
    }
}

/// Distance a point must keep from every edge to count. Offsets follow curves within 0.0001 mm
const FLAT_MARGIN: f64 = 3e-4;

/// Does everything to a pair of drawings, and judges the results by points, areas and solids
pub fn flat_judge(family: Flat, seed: u64) -> FlatVerdict {
    let mut v = FlatVerdict::default();
    let pair = match family.pair(seed) {
        Ok(pair) => pair,
        Err(e) => {
            // outlines that only touch at a corner make no drawing
            if e.kind != ShapeErrorKind::Touching {
                v.faults.push(format!("the shapes fail with {e}"));
            }
            return v;
        }
    };
    let Sizes {
        dice: mut d,
        height,
        width,
    } = Sizes::new(seed);
    let results = Work::ALL.map(|work| (work, v.took(work, &pair, work.of(&pair, width))));
    let [a, b] = &pair;
    if v.refused.is_empty() {
        let slack = 1e-4 * (a.edge_length() + b.edge_length());
        let area = |i: usize| results[i].1.as_ref().map_or(0.0, Drawing::area);
        let (both, less, common) = (area(0), area(1), area(2));
        if (both + common - a.area() - b.area()).abs() > slack {
            v.faults.push("join and common have the wrong area".into());
        }
        if (less + common - a.area()).abs() > slack {
            v.faults.push("cut and common have the wrong area".into());
        }
    }
    for (work, made) in &results {
        if let Some(made) = made {
            v.build(*work, made, height);
        }
    }
    for i in 0..40 {
        let host = if i % 2 == 0 { a } else { b };
        let loops: Vec<&Loop> = host.loops().collect();
        let curves = loops[d.row(loops.len())].curves();
        let on = curves[d.row(curves.len())].at(d.between(0.0, 1.0));
        let way = toward(d.between(0.0, 360.0));
        let at = on + way * d.tiny(-3.0, 0.5);
        let to_a = gap(a.loops(), at);
        if to_a < FLAT_MARGIN
            || gap(b.loops(), at) < FLAT_MARGIN
            || (to_a - width).abs() < FLAT_MARGIN
        {
            continue;
        }
        let (Ok(in_a), Ok(in_b)) = (is_inside(a, at), is_inside(b, at)) else {
            continue;
        };
        v.samples += 1;
        for (work, made) in &results {
            let wanted = match work {
                Work::Join => in_a || in_b,
                Work::Cut => in_a && !in_b,
                Work::Common => in_a && in_b,
                Work::Grow => in_a || to_a < width,
                Work::Shrink => in_a && to_a > width,
                // a cut corner leaves no trace far from the corner, and only its solid tells more
                Work::Round | Work::Bevel => continue,
            };
            if v.refused.contains(work) {
                continue;
            }
            // no result now means that nothing is left
            let got = made
                .as_ref()
                .is_some_and(|made| is_inside(made, at).unwrap_or(!wanted));
            if got != wanted {
                let text = format!("{work:?} is wrong at {} {}", at.x, at.y);
                v.faults.push(text);
            }
        }
    }
    v
}

impl FlatVerdict {
    /// Sorts out a result that is missing
    fn took(&mut self, work: Work, pair: &[Drawing; 2], made: Made) -> Option<Drawing> {
        let e = match made {
            Ok(d) => return Some(d),
            Err(e) => e,
        };
        let is_right = match (work, e.kind) {
            (_, ShapeErrorKind::Nothing) => return None,
            // corners between short edges have no room for a cut, and a circle has none at all
            (
                Work::Round | Work::Bevel,
                ShapeErrorKind::CornerTooLarge | ShapeErrorKind::NoCorner,
            ) => return None,
            // a corner on a corner has no single outline
            (_, ShapeErrorKind::Touching) => true,
            // edges that nearly lie on each other may be refused
            (Work::Join | Work::Cut | Work::Common, ShapeErrorKind::Unclear) => match e.place {
                Some(Place::Sketch(at)) => pair.iter().all(|d| gap(d.loops(), at) < 1e-4),
                Some(Place::Space(_)) | None => false,
            },
            _ => false,
        };
        self.refused.push(work);
        if !is_right {
            self.faults.push(format!("{work:?} fails with {e}"));
        }
        None
    }

    /// Builds a solid and has it checked by code that does not use the kernel
    fn build(&mut self, work: Work, d: &Drawing, height: f64) {
        let c = d.bounds().center();
        let ground = Plane::named(PlaneName::Xy, 0.0).expect("the ground is a plane");
        let solid = d
            .moved(Affine2::shift(-c.x, -c.y))
            .and_then(|near| near.on(ground).extrude(height, Tolerance::STANDARD));
        let solid = match solid {
            Ok(solid) => solid,
            Err(e) => {
                self.faults.push(format!("{work:?} makes no solid: {e}"));
                return;
            }
        };
        let wanted = d.area() * height;
        if (solid.volume() - wanted).abs() > height * (0.01 * d.edge_length() + 1e-6) {
            self.faults.push(format!("{work:?} has the wrong volume"));
        }
        let bytes = match FileMesh::new([&solid]) {
            Ok(file) => file.to_stl(),
            // steps between the outlines can leave a wall or neck of the same thickness, which a
            // file refuses
            Err(FileError::FoldedTriangles) if has_thin_stroke(d) => {
                self.refused.push(work);
                return;
            }
            Err(e) => {
                self.faults.push(format!("{work:?} saves with {e}"));
                return;
            }
        };
        let meshes = read_bytes(&bytes, "drawing.stl", &Limits::USUAL).unwrap_or_default();
        let [mesh] = meshes.as_slice() else {
            self.faults.push(format!("{work:?} has a bad file"));
            return;
        };
        self.solids += 1;
        let r = mesh.mesh.report();
        if !r.is_clean() {
            self.faults.push(format!("{work:?} is not clean"));
        }
    }
}

/// Whether the loops go around a point, by the angle under which each short line appears
fn is_inside(d: &Drawing, p: V2) -> Result<bool, ShapeError> {
    let fine = Tolerance::new(0.00005, 10.0)?;
    let mut sum = 0.0;
    for l in d.loops() {
        let points = l.points(fine)?;
        for (i, &q) in points.iter().enumerate() {
            let a = q - p;
            let b = points[(i + 1) % points.len()] - p;
            sum += atan2(a.cross(b), a.dot(b));
        }
    }
    Ok(sum > PI)
}

pub(crate) fn gap<'a>(loops: impl IntoIterator<Item = &'a Loop>, p: V2) -> f64 {
    loops
        .into_iter()
        .map(|l| l.nearest(p).distance)
        .fold(f64::INFINITY, f64::min)
}

/// Whether a corner lies within 0.0001 mm of a curve that is over 0.001 mm away along the outline
///
/// So there is a wall, neck or gap that is this thin
fn has_thin_stroke(d: &Drawing) -> bool {
    let loops: Vec<&[Curve]> = d.loops().map(Loop::curves).collect();
    loops.iter().enumerate().any(|(i, own)| {
        own.iter().enumerate().any(|(corner, c)| {
            let p = c.from_point();
            loops.iter().enumerate().any(|(k, others)| {
                others.iter().enumerate().any(|(m, other)| {
                    other.nearest(p).distance <= 1e-4
                        && (i != k || way_between(others, corner, m) > 1e-3)
                })
            })
        })
    })
}

/// The shorter way along a loop from the start of one of its curves to another curve
fn way_between(curves: &[Curve], corner: usize, to: usize) -> f64 {
    let n = curves.len();
    let ahead = (to + n - corner) % n;
    let on: f64 = (0..ahead).map(|i| curves[(corner + i) % n].length()).sum();
    let behind = (n - 1 - ahead) % n;
    let back: f64 = (1..=behind)
        .map(|i| curves[(corner + n - i) % n].length())
        .sum();
    on.min(back)
}
