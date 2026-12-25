//! Vases, domed boxes, pipes, handles and stepped blocks

use feruscad_kernel::{
    Affine, BoxPosition, Loop, ORIGIN, Path, Profile, RectanglePosition, RingOptions, RoundOptions,
    Solid, Tolerance, V2, block, cylinder, extrude, revolve, sphere, v2, v3,
};

use super::mixed::random_walls;
use super::smooth::{VaseSizes, handle, pipe};
use super::{Opening, WallCase, WallCaseError, WallWork};
use crate::dice::Dice;

/// A family of shapes that people print
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shells {
    /// Vases with an open top
    Vases,
    /// Boxes and rods under a wide dome, open below or closed all around
    Domes,
    /// Straight pipes from a round end to an oval one, open at both
    Pipes,
    /// Grips through ovals, with round ends or with one flat end
    Handles,
    /// Blocks and turned goblets that are open on a step in an inner corner
    Steps,
    /// Two shapes turned any way and joined, for three walls with coarse cells
    Random,
}

/// One digit after the point is enough to tell cases apart
pub(super) fn short(x: f64) -> String {
    format!("{x:.1}")
}

fn turned(outline: Loop) -> Result<Solid, WallCaseError> {
    Ok(revolve(
        &Profile::new(outline)?,
        360.0,
        Tolerance::STANDARD,
    )?)
}

fn raised(outline: Loop, height: f64) -> Result<Solid, WallCaseError> {
    Ok(extrude(
        &Profile::new(outline)?,
        height,
        Tolerance::STANDARD,
    )?)
}

impl Shells {
    /// All of them
    pub const ALL: [Self; 6] = [
        Self::Vases,
        Self::Domes,
        Self::Pipes,
        Self::Handles,
        Self::Steps,
        Self::Random,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Vases => "vases",
            Self::Domes => "domes",
            Self::Pipes => "pipes",
            Self::Handles => "handles",
            Self::Steps => "steps",
            Self::Random => "random",
        }
    }

    /// The cases of a seed
    pub fn cases(self, seed: u64) -> Result<Vec<WallCase>, WallCaseError> {
        let mut d = Dice::new(seed);
        let make = match self {
            Self::Vases => vase,
            Self::Domes => dome,
            Self::Pipes => pipe,
            Self::Handles => handle,
            Self::Steps => step,
            Self::Random => return Ok(random_walls(&mut d)?),
        };
        let wall = d.between(0.8, 3.0);
        Ok(vec![make(&mut d, wall)?])
    }
}

/// Turned from smooth curves or from straight lines, twisted, a free surface, or lofted through
/// outlines
fn vase(d: &mut Dice, wall: f64) -> Result<WallCase, WallCaseError> {
    let (r, height) = (d.between(18.0, 50.0), d.between(50.0, 150.0));
    let sizes = VaseSizes {
        r,
        height,
        foot: r * d.between(0.5, 0.95),
        neck: r * d.between(0.35, 0.9),
        rim: r * d.between(0.5, 1.1),
    };
    let work = if d.one_in(3) {
        WallWork::Around
    } else {
        WallWork::Inside
    };
    let (part, name) = match d.pick(5) {
        0 => (smooth_vase(d, &sizes)?, "smooth".into()),
        1 => (cone_vase(d, &sizes)?, "cones".into()),
        2 => sizes.twisted(d)?,
        3 => (sizes.free(d)?, "free".into()),
        _ => (sizes.lofted(d)?, "lofted".into()),
    };
    Ok(WallCase {
        part,
        open: vec![Opening {
            at: v3(0.0, 0.0, height),
            out: v3(0.0, 0.0, 1.0),
        }],
        work,
        wall,
        cell: None,
        label: format!("{name} r={} h={}", short(r), short(height)),
    })
}

fn smooth_vase(d: &mut Dice, sizes: &VaseSizes) -> Result<Solid, WallCaseError> {
    let &VaseSizes {
        r,
        height,
        foot,
        neck,
        rim,
    } = sizes;
    let belly = height * d.between(0.25, 0.5);
    let narrow = height * d.between(0.7, 0.88);
    let mut side = Path::start(v2(0.0, 0.0))?;
    side.line_to(v2(foot, 0.0))?;
    side.cubic_to(
        v2(foot + 0.4 * (r - foot), 0.35 * belly),
        v2(r, 0.6 * belly),
        v2(r, belly),
    )?;
    side.cubic_to(
        v2(r, belly + 0.45 * (narrow - belly)),
        v2(neck, narrow - 0.4 * (narrow - belly)),
        v2(neck, narrow),
    )?;
    side.cubic_to(
        v2(neck, narrow + 0.4 * (height - narrow)),
        v2(rim - 0.3 * (rim - neck), height - 0.3 * (height - narrow)),
        v2(rim, height),
    )?;
    side.line_to(v2(0.0, height))?;
    turned(side.close()?)
}

fn cone_vase(d: &mut Dice, sizes: &VaseSizes) -> Result<Solid, WallCaseError> {
    let height = sizes.height;
    let outline = [
        v2(0.0, 0.0),
        v2(sizes.foot, 0.0),
        v2(sizes.r, height * d.between(0.2, 0.45)),
        v2(sizes.neck, height * d.between(0.6, 0.85)),
        v2(sizes.rim, height),
        v2(0.0, height),
    ];
    turned(Loop::polygon(&outline)?)
}

fn dome(d: &mut Dice, wall: f64) -> Result<WallCase, WallCaseError> {
    let width = d.between(25.0, 110.0);
    let depth = d.between(25.0, 80.0);
    let side = d.between(6.0, 40.0);
    let reach = (width * width + depth * depth).sqrt() / 2.0;
    let kind = d.pick(4);
    let corner = width.min(depth) * d.between(0.05, 0.4);
    let (upright, foot, half) = match kind {
        0 => {
            let middle = BoxPosition::Center(v3(0.0, 0.0, 100.0));
            (block(v3(width, depth, 200.0), middle)?, "box", reach)
        }
        1 => {
            let rod = cylinder(width / 2.0, 200.0, RoundOptions::default())?;
            (rod, "rod", width / 2.0)
        }
        _ => {
            let outline =
                Loop::rounded_rectangle(width, depth, corner, RectanglePosition::default())?;
            let half = reach - corner * (2f64.sqrt() - 1.0);
            (raised(outline, 200.0)?, "round box", half)
        }
    };
    let radius = half * d.between(1.05, 5.0);
    let center = side - (radius * radius - half * half).sqrt();
    let ball = sphere(
        radius,
        RingOptions {
            at: v3(0.0, 0.0, center),
            ..RingOptions::default()
        },
    )?;
    // the ball reaches past the floor on wide domes, and the block ends there
    let size = v3(2.1 * half, 2.1 * half, 2.0 * side);
    let slab = block(size, BoxPosition::Center(ORIGIN))?;
    let mut part = if ball.bounds().low.z > -1.0 {
        ball.union(&slab)?.intersect(&upright)?
    } else {
        ball.intersect(&upright)?
    };
    let mut soft = String::new();
    // the edge between the side and the dome, halfway along the front
    let front = if kind == 1 { width / 2.0 } else { depth / 2.0 };
    let size = d.between(1.0, 6.0);
    if d.one_in(2) {
        let high = side - (radius * radius - half * half).sqrt()
            + (radius * radius - front * front).sqrt();
        let edge = part.edges_at(&[v3(0.0, -front, high)]);
        let made = edge
            .map_err(WallCaseError::from)
            .and_then(|e| Ok(part.fillet(&e, size, Tolerance::STANDARD)?));
        if let Ok(made) = made {
            part = made;
            soft = format!(" soft {}", short(size));
        }
    }
    let below = || {
        vec![Opening {
            at: ORIGIN,
            out: v3(0.0, 0.0, -1.0),
        }]
    };
    let (open, work) = match d.pick(6) {
        0..=2 => (below(), WallWork::Inside),
        3 => (below(), WallWork::Around),
        4 => (Vec::new(), WallWork::Grown),
        _ => (Vec::new(), WallWork::Shrunk),
    };
    Ok(WallCase {
        part,
        open,
        work,
        wall,
        cell: None,
        label: format!(
            "{foot}{soft} {}x{} side={} ball={}",
            short(width),
            short(depth),
            short(side),
            short(radius)
        ),
    })
}

/// What stands over the step leans out or back
fn step(d: &mut Dice, wall: f64) -> Result<WallCase, WallCaseError> {
    let width = d.between(30.0, 80.0);
    let step = d.between(10.0, 30.0);
    let height = d.between(15.0, 60.0);
    let foot = width * d.between(0.35, 0.7);
    // the top stays wide enough for a hollow
    let lean = (height * d.between(-0.4, 1.2)).max(10.0 - foot);
    let top = step + height;
    let is_turned = d.one_in(2);
    let outline: [V2; 6] = [
        v2(0.0, 0.0),
        v2(width, 0.0),
        v2(width, step),
        v2(foot, step),
        v2(foot + lean, top),
        v2(0.0, top),
    ];
    let outline = Loop::polygon(&outline)?;
    let (part, across) = if is_turned {
        (turned(outline)?, 0.0)
    } else {
        let long = d.between(20.0, 60.0);
        let upright = raised(outline, long)?.moved(Affine::turn_x(90.0))?;
        (upright, -0.5 * long)
    };
    let mut open = vec![Opening {
        at: v3(0.5 * (foot + width), across, step),
        out: v3(0.0, 0.0, 1.0),
    }];
    if d.one_in(3) {
        open.push(Opening {
            at: v3(0.25 * (foot + lean), across, top),
            out: v3(0.0, 0.0, 1.0),
        });
    }
    Ok(WallCase {
        part,
        open,
        work: WallWork::Inside,
        wall,
        cell: None,
        label: format!(
            "{} w={} step={} h={} foot={} lean={}",
            if is_turned { "goblet" } else { "block" },
            short(width),
            short(step),
            short(height),
            short(foot),
            short(lean)
        ),
    })
}
