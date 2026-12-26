//! Bodies with a formula, on which the reference is judged before it judges anybody

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use crate::Trouble;
use crate::bench::Bench;
use crate::case::{Case, Grip, Inside, Limits, Push, Question};
use crate::mesh::Grain;
use crate::patch::{Facets, Patch, arc, rectangle};
use crate::point::{Point, Turn, point};
use crate::reference::solve;
use crate::tensor::Stuff;

/// One number that a formula knows
#[derive(Clone, Debug)]
pub struct Known {
    /// What it is
    pub what: &'static str,
    /// What the formula says
    pub wanted: f64,
    /// What the reference finds
    pub got: f64,
    /// How far off it may be, as a share. Set before the first run
    pub limit: f64,
}

impl Known {
    /// How far off it is, as a share
    pub fn off(&self) -> f64 {
        self.got / self.wanted - 1.0
    }
    /// Whether that is within its limit
    pub fn is_right(&self) -> bool {
        self.off().abs() <= self.limit
    }
}

/// The bodies that have a formula
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formula {
    /// A plain pull in an odd direction
    PulledTurned,
    /// A plain pull with a plastic that gets thinner
    PulledSliding,
    /// Euler and Timoshenko
    Beam,
    /// Mostly shear
    ThickBeam,
    /// A clamped plate under pressure
    Disc,
    /// Lamé
    ThickRing,
    /// Timoshenko and Goodier, a curved bar
    OpenRing,
    /// Coulomb
    RoundRod,
    /// Saint-Venant
    SquareRod,
    /// Peterson
    Hole,
    /// Williams, a free inner corner
    Corner,
    /// A pull across soft layers
    SoftLayers,
    /// Soft layers in shear
    ShortSoft,
    /// Two stuffs in one beam
    Skinned,
    /// A wall that only pushes
    Propped,
    /// A thin layer that is glued to something stiff, and so cannot get wider
    GluedLayer,
    /// Williams, the edge of a glued face
    GluedEdge,
    /// Tada, a beam with a slit through half of it
    Slit,
    /// Neuber, two deep round notches
    DeepNotch,
}

/// All of them, by their number
pub const ALL: [(Formula, &str); 19] = [
    (
        Formula::PulledTurned,
        "a block that is pulled, turned oddly",
    ),
    (
        Formula::PulledSliding,
        "a block that is pulled and gets thinner",
    ),
    (Formula::Beam, "a slender beam held at one end"),
    (Formula::ThickBeam, "a short thick beam"),
    (Formula::Disc, "a round plate held at its rim"),
    (Formula::ThickRing, "a thick ring with pressure inside"),
    (Formula::OpenRing, "a quarter of a ring, bent open"),
    (Formula::RoundRod, "a round rod, twisted"),
    (Formula::SquareRod, "a square rod, twisted"),
    (Formula::Hole, "a plate with a hole, pulled"),
    (Formula::Corner, "a sharp inner corner"),
    (Formula::SoftLayers, "a block of layers, pulled apart"),
    (
        Formula::ShortSoft,
        "a short beam whose layers slide on each other",
    ),
    (Formula::Skinned, "a beam with a skin and a weak core"),
    (Formula::Propped, "a beam over a prop that only pushes"),
    (
        Formula::GluedLayer,
        "a thin layer glued to a stiff plate and pressed",
    ),
    (Formula::GluedEdge, "the edge of a glued face, pulled"),
    (Formula::Slit, "a beam with a slit through half of it, bent"),
    (
        Formula::DeepNotch,
        "a bar between two deep round notches, pulled",
    ),
];

const X: Point = Point::AXES[0];
const Y: Point = Point::AXES[1];
const UP: Point = Point::AXES[2];
const E: f64 = 2000.0;

/// A patch that nothing asks for its place, since these bodies come with their faces already marked
fn flat(facing: Point) -> Patch {
    let first = facing.square_to();
    Patch::Flat {
        at: Point::default(),
        facing,
        first,
        wide: 1.0,
        deep: 1.0,
    }
}
fn case_of(ratio: f64, holds: &[(Point, Grip)], push: Push) -> Case {
    let holds = holds
        .iter()
        .map(|(facing, grip)| (flat(*facing), *grip))
        .collect();
    Case {
        part: String::new(),
        stuff: Stuff::even(E, ratio),
        limits: Limits {
            along: 0.01,
            across: 0.005,
        },
        inside: Inside::Solid,
        up: UP,
        holds,
        loads: vec![(flat(UP), push)],
        question: Question::Carries,
        sharp: None,
    }
}
const SLIDES: [(Point, Grip); 3] = [(X, Grip::Slides), (Y, Grip::Slides), (UP, Grip::Slides)];
const HELD: [(Point, Grip); 1] = [(X, Grip::Fixed)];

fn grain(coarse: f64, fine: f64, scale: f64) -> Grain {
    Grain { coarse, fine }.times(scale)
}
fn known(what: &'static str, wanted: f64, got: f64, limit: f64) -> Known {
    Known {
        what,
        wanted,
        got,
        limit,
    }
}

const WAY: &str = "movement of the end, mm";

impl Formula {
    /// Solves the body, and sets each number beside that of its formula. `scale` makes the pieces larger or smaller
    pub fn known(self, scale: f64, bench: &Bench) -> Result<Vec<Known>, Trouble> {
        let twist = |at: Point, moment: f64| Push::Twist {
            at,
            axis: UP,
            moment,
        };
        Ok(match self {
            Self::PulledTurned => {
                // without a ratio nothing gets thinner, so a full hold leaves the block in a plain pull
                let turn = Turn {
                    axis: point(1.0, 2.0, 3.0),
                    degrees: 37.0,
                };
                let body = Facets::prism(&[rectangle(20.0, 6.0)], 4.0);
                let body = body.labeled(5..6, 0).labeled(3..4, 1).turned(turn);
                let case = case_of(0.0, &HELD, Push::Force(turn.of(X) * 48.0));
                let r = solve(&body, &case, grain(2.0, 2.0, scale), bench)?;
                let strain = r
                    .strain_at(turn.of(point(10.0, 3.0, 2.0)))?
                    .on(turn.of(X))
                    .dot(turn.of(X));
                vec![
                    known(WAY, 0.02, r.found.way, 1e-4),
                    known("strain along the pull", 0.001, strain, 1e-4),
                ]
            }
            Self::PulledSliding | Self::SoftLayers => {
                let body = Facets::prism(&[rectangle(20.0, 6.0)], 4.0);
                let body = body
                    .labeled(5..6, 0)
                    .labeled(2..3, 1)
                    .labeled(0..1, 2)
                    .labeled(3..4, 3);
                let mut case = case_of(0.35, &SLIDES, Push::Force(X * 48.0));
                let is_soft = self == Self::SoftLayers;
                if is_soft {
                    case.stuff.across = E / 2.0;
                    case.up = X;
                }
                let r = solve(&body, &case, grain(2.0, 2.0, scale), bench)?;
                let strain = r.strain_at(point(10.0, 3.0, 2.0))?.yy;
                vec![
                    known(WAY, if is_soft { 0.04 } else { 0.02 }, r.found.way, 1e-4),
                    known("strain across the pull", -0.00035, strain, 1e-4),
                ]
            }
            Self::Beam => beam(
                [100.0, 10.0, 5.0],
                10.0,
                E,
                grain(2.0, 1.0, scale),
                0.01,
                bench,
            )?,
            Self::ThickBeam => beam(
                [20.0, 5.0, 10.0],
                100.0,
                E,
                grain(1.2, 0.6, scale),
                0.02,
                bench,
            )?,
            Self::ShortSoft => beam(
                [20.0, 5.0, 10.0],
                100.0,
                800.0,
                grain(1.2, 0.6, scale),
                0.02,
                bench,
            )?,
            Self::Disc => {
                let (a, t, q, ratio, n) = (25.0f64, 1.5f64, 0.01, 0.35, 120);
                let mut rim = arc(a, 0.0, 360.0, n);
                rim.pop();
                let body = Facets::prism(&[rim], t)
                    .labeled(2..2 + n, 0)
                    .labeled(1..2, 1);
                let r = solve(
                    &body,
                    &case_of(ratio, &HELD, Push::Pressure(q)),
                    grain(1.1, 0.5, scale),
                    bench,
                )?;
                let stiff = E * t.powi(3) / (12.0 * (1.0 - ratio * ratio));
                // the second part is the shear of a plate that is not thin (Mindlin)
                let shear = 5.0 / 6.0 * E / (2.0 * (1.0 + ratio)) * t;
                let sag = q * a.powi(4) / (64.0 * stiff) + q * a * a / (4.0 * shear);
                let stress = 6.0 * (1.0 + ratio) * q * a * a / 16.0 / (t * t);
                let strain = r.strain_at(point(0.0, 0.0, 0.001))?.xx;
                vec![
                    known(
                        "movement of the middle, mm",
                        sag,
                        -r.moved_at(Point::default()).z,
                        0.01,
                    ),
                    known(
                        "strain in the middle, below",
                        stress * (1.0 - ratio) / E,
                        strain,
                        0.03,
                    ),
                ]
            }
            Self::ThickRing => {
                let (inner, outer, q, ratio, n) = (10.0f64, 20.0f64, 5.0, 0.35, 48);
                let outline = [arc(outer, 0.0, 90.0, n), arc(inner, 90.0, 0.0, n)].concat();
                // the edges: n outside, the end at 90 degrees, n inside, the end at 0 degrees
                let body = Facets::prism(&[outline], 5.0).labeled(2 + n..3 + n, 0);
                let body = body
                    .labeled(3 + 2 * n..4 + 2 * n, 1)
                    .labeled(0..1, 2)
                    .labeled(3 + n..3 + 2 * n, 3);
                let r = solve(
                    &body,
                    &case_of(ratio, &SLIDES, Push::Pressure(q)),
                    grain(1.4, 1.4, scale),
                    bench,
                )?;
                let (squares, less) =
                    (outer * outer + inner * inner, outer * outer - inner * inner);
                let hoop = q / E * (squares / less + ratio);
                let strain = |x: f64| Ok::<_, Trouble>(r.strain_at(point(x, 0.001, 2.5))?.yy);
                let way = r.moved_at(point(inner, 0.0, 0.0)).x;
                vec![
                    known("movement of the inside, mm", inner * hoop, way, 0.01),
                    known(
                        "strain around the inside",
                        hoop,
                        strain(inner + 0.001)?,
                        0.03,
                    ),
                    known(
                        "strain around the outside",
                        2.0 * q * inner * inner / less / E,
                        strain(outer - 0.001)?,
                        0.03,
                    ),
                ]
            }
            Self::OpenRing => {
                // from Timoshenko and Goodier, Theory of Elasticity, bending of a curved bar by a force at the end
                let (a, b, wide, force, n) = (18.0f64, 22.0f64, 6.0, 5.0, 48);
                let outline = [arc(b, 0.0, 90.0, n), arc(a, 90.0, 0.0, n)].concat();
                let body = Facets::prism(&[outline], wide)
                    .labeled(2 + n..3 + n, 0)
                    .labeled(3 + 2 * n..4 + 2 * n, 1);
                let r = solve(
                    &body,
                    &case_of(0.0, &HELD, Push::Force(X * force)),
                    grain(1.5, 1.0, scale),
                    bench,
                )?;
                let (line, sum) = (force / wide, a * a + b * b);
                let n0 = a * a - b * b + sum * (b / a).ln();
                let (k1, k2, k3) = (
                    line / (2.0 * n0),
                    -line * a * a * b * b / (2.0 * n0),
                    -line * sum / n0,
                );
                let stress = (6.0 * k1 * a + 2.0 * k2 / a.powi(3) + k3 / a) * FRAC_1_SQRT_2;
                let place =
                    point(FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0) * (a + 0.001) + UP * (wide / 2.0);
                let along = point(-FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0);
                let strain = r.strain_at(place)?.on(along).dot(along).abs();
                vec![
                    known(WAY, PI * line * sum / (E * n0), r.found.way, 0.01),
                    known("strain around the inside", stress.abs() / E, strain, 0.03),
                ]
            }
            Self::RoundRod => {
                let (radius, long, moment, ratio, n) = (5.0f64, 40.0, 1000.0, 0.35, 64);
                let mut rim = arc(radius, 0.0, 360.0, n);
                rim.pop();
                let body = Facets::prism(&[rim], long)
                    .labeled(0..1, 0)
                    .labeled(1..2, 1);
                let case = case_of(ratio, &[(UP, Grip::Fixed)], twist(Point::default(), moment));
                let r = solve(&body, &case, grain(1.5, 1.5, scale), bench)?;
                let stiff = PI * radius.powi(4) / 2.0 * E / (2.0 * (1.0 + ratio));
                let slide = r.strain_at(point(radius - 0.001, 0.0, long / 2.0))?.yz;
                let way = r.moved_at(point(radius, 0.0, long)).y;
                vec![
                    known(
                        "movement of the rim, mm",
                        moment * long / stiff * radius,
                        way,
                        0.01,
                    ),
                    known(
                        "slide at the surface, half an angle",
                        moment * radius / stiff / 2.0,
                        slide,
                        0.03,
                    ),
                ]
            }
            Self::SquareRod => {
                let (side, long, moment, ratio) = (10.0f64, 60.0, 1000.0, 0.35);
                let body = Facets::prism(&[rectangle(side, side)], long)
                    .labeled(0..1, 0)
                    .labeled(1..2, 1);
                let middle = point(side / 2.0, side / 2.0, 0.0);
                let case = case_of(ratio, &[(UP, Grip::Fixed)], twist(middle, moment));
                let r = solve(&body, &case, grain(1.5, 1.0, scale), bench)?;
                let shear = E / (2.0 * (1.0 + ratio));
                // the numbers of a square in the theory of Saint-Venant
                let (high, low) = (
                    r.near(point(side, 0.0, 40.0)),
                    r.near(point(side, 0.0, 20.0)),
                );
                let way =
                    (r.field.moved[high] - r.field.moved[low]).dot(point(1.0, 1.0, 0.0).unit());
                let apart = (r.mesh.points[high] - r.mesh.points[low]).z;
                let slide = r.strain_at(point(side - 0.001, side / 2.0, long / 2.0))?.yz;
                let (turned, most) = (0.140_577 * side.powi(4), 0.208_17 * side.powi(3));
                vec![
                    known(
                        "turn for each mm of length",
                        moment / (turned * shear),
                        way / apart / (side * FRAC_1_SQRT_2),
                        0.01,
                    ),
                    known(
                        "slide in the middle of a side",
                        moment / (most * shear) / 2.0,
                        slide,
                        0.03,
                    ),
                ]
            }
            Self::Hole => {
                let (half, radius, stress, n) = (50.0, 5.0, 4.0, 48);
                let mut outline = vec![(75.0, 0.0), (75.0, half), (0.0, half)];
                outline.extend(arc(radius, 90.0, 0.0, n));
                // the edges: the far end, the free side, the cut at x = 0, the hole, the cut at y = 0
                let body = Facets::prism(&[outline], 1.0)
                    .labeled(4..5, 0)
                    .labeled(5 + n..6 + n, 1);
                let body = body.labeled(0..1, 2).labeled(2..3, 3);
                let case = case_of(0.35, &SLIDES, Push::Force(X * (stress * half)));
                let r = solve(&body, &case, grain(1.6, 1.6, scale), bench)?;
                // from Peterson, Stress Concentration Factors, a round hole in a long plate, by the stress far from it
                let left: f64 = 1.0 - radius / half;
                let more = 0.284 + 2.0 / left - 0.6 * left + 1.32 * left * left;
                let strain = r.strain_at(point(0.001, radius + 0.001, 0.0))?.xx;
                vec![known("strain at the hole", more * stress / E, strain, 0.03)]
            }
            Self::Corner => {
                // strain near an inner corner of 90 degrees grows with the distance to the power of -0.4555 (Williams)
                let (a, b) = (60.0, 30.0);
                let outline = vec![(0.0, 0.0), (a, 0.0), (a, b), (b, b), (b, a), (0.0, a)];
                let body = Facets::prism(&[outline], 4.0)
                    .labeled(6..7, 0)
                    .labeled(3..4, 1);
                let case = case_of(0.0, &[(Y, Grip::Fixed)], Push::Force(Y * -50.0));
                let r = solve(&body, &case, grain(3.0, 0.12, scale), bench)?;
                let grows = r.found.peaks[1].strain.along / r.found.peaks[2].strain.along;
                vec![known(
                    "strain at 0.25 mm over that at 0.5 mm",
                    2.0f64.powf(0.4555),
                    grows,
                    0.05,
                )]
            }
            Self::Skinned => {
                let (long, side, skin, weak, force) = (100.0, 10.0f64, 1.2, 200.0, 10.0);
                let body = Facets::prism(&[rectangle(long, side)], side)
                    .labeled(5..6, 0)
                    .labeled(3..4, 1);
                let mut case = case_of(0.0, &HELD, Push::Force(UP * -force));
                case.inside = Inside::Core {
                    skin,
                    stuff: Stuff::even(weak, 0.0),
                    limits: case.limits,
                };
                let r = solve(&body, &case, grain(1.4, 0.8, scale), bench)?;
                let core = (side - 2.0 * skin).powi(4) / 12.0;
                let bend = E * (side.powi(4) / 12.0 - core) + weak * core;
                // the two upright walls take the shear, which is a hundredth of the whole
                let shear = E / 2.0 * 2.0 * skin * side;
                let strain = r.strain_at(point(long / 2.0, side / 2.0, side - 0.001))?.xx;
                let way = force * long.powi(3) / (3.0 * bend) + force * long / shear;
                vec![
                    known(WAY, way, r.found.way, 0.02),
                    known(
                        "strain above, halfway",
                        force * long / 2.0 * side / 2.0 / bend,
                        strain,
                        0.03,
                    ),
                ]
            }
            Self::Propped => {
                // it leans on a prop that ends halfway. Pushed down it bends over the end of the prop, and pulled up it
                // does not know of it
                let (long, high, wide) = (100.0, 5.0f64, 10.0);
                let outline = vec![
                    (0.0, 0.0),
                    (49.0, 0.0),
                    (50.0, 0.0),
                    (long, 0.0),
                    (long, high),
                    (0.0, high),
                ];
                let body = Facets::prism(&[outline], wide);
                let body = body.labeled(7..8, 0).labeled(3..4, 1).labeled(5..6, 2);
                let one = |what, force: f64, free: f64| -> Result<Known, Trouble> {
                    let case = case_of(
                        0.0,
                        &[(X, Grip::Fixed), (Y, Grip::Leans)],
                        Push::Force(Y * force),
                    );
                    let r = solve(&body, &case, grain(1.6, 0.5, scale), bench)?;
                    let wanted = 10.0 * free / (E * wide * high.powi(3) / 12.0);
                    Ok(known(what, wanted, r.found.way, 0.03))
                };
                vec![
                    one("movement of the end over the prop, mm", -10.0, 72_917.0)?,
                    one(
                        "movement of the end away from the prop, mm",
                        10.0,
                        333_333.0,
                    )?,
                ]
            }
            Self::GluedLayer => {
                // far from its rim it cannot get wider at all, so it is much stiffer than a free block
                let (side, high, q, ratio) = (40.0, 2.0, 4.0, 0.35);
                let body = Facets::prism(&[rectangle(side, side)], high)
                    .labeled(0..1, 0)
                    .labeled(1..2, 1);
                let case = case_of(ratio, &[(UP, Grip::Fixed)], Push::Pressure(q));
                let r = solve(&body, &case, grain(1.0, 0.7, scale), bench)?;
                let strain = q / E * (1.0 + ratio) * (1.0 - 2.0 * ratio) / (1.0 - ratio);
                let middle = point(side / 2.0, side / 2.0, 0.001);
                let stress = case.stuff.stress(r.strain_at(middle)?, UP);
                let way = -r.moved_at(point(side / 2.0, side / 2.0, high)).z;
                vec![
                    known("movement of the middle, mm", strain * high, way, 0.01),
                    known(
                        "push along the glue, MPa",
                        q * ratio / (1.0 - ratio),
                        -stress.xx,
                        0.02,
                    ),
                ]
            }
            Self::GluedEdge => {
                let ratio = 0.35;
                let body = Facets::prism(&[rectangle(16.0, 16.0)], 1.0).labeled(5..6, 0);
                let body = body.labeled(0..1, 1).labeled(1..2, 2).labeled(3..4, 3);
                let holds = [(X, Grip::Fixed), (UP, Grip::Slides), (UP, Grip::Slides)];
                let case = case_of(ratio, &holds, Push::Force(X * 80.0));
                let r = solve(&body, &case, grain(1.5, 0.08, scale), bench)?;
                let grows = r.found.peaks[1].stress.along / r.found.peaks[2].stress.along;
                vec![known(
                    "stress at 0.25 mm over that at 0.5 mm",
                    2.0f64.powf(glued_edge(ratio)),
                    grows,
                    0.05,
                )]
            }
            Self::Slit => {
                // from Tada, Paris and Irwin, The Stress Analysis of Cracks Handbook, a cut in one side of a bent strip
                let (long, high, deep, wide, moment) = (80.0, 10.0f64, 5.0, 2.0, 500.0);
                let mouth = 0.1;
                let half = long / 2.0;
                let outline = vec![
                    (0.0, 0.0),
                    (half - mouth, 0.0),
                    (half, deep),
                    (half + mouth, 0.0),
                    (long, 0.0),
                    (long, high),
                    (0.0, high),
                ];
                let body = Facets::prism(&[outline], wide)
                    .labeled(8..9, 0)
                    .labeled(6..7, 1);
                let case = case_of(0.0, &HELD, twist(point(long, high / 2.0, 0.0), moment));
                let r = solve(&body, &case, grain(1.2, 0.09, scale), bench)?;
                let stress = 6.0 * moment / (high * high * wide);
                let a: f64 = deep / high;
                let more =
                    5.93 - 19.69 * a + 37.14 * a.powi(2) - 35.84 * a.powi(3) + 13.12 * a.powi(4);
                let turned = 2.0 * stress * long / high / E
                    + 4.0 * stress / E * (a / (1.0 - a)).powi(2) * more;
                let (top, low) = (
                    r.moved_at(point(long, high, 0.0)),
                    r.moved_at(point(long, 0.0, 0.0)),
                );
                let own = 1.122 - 1.4 * a + 7.33 * a.powi(2) - 13.08 * a.powi(3) + 14.0 * a.powi(4);
                let k = stress * (PI * deep).sqrt() * own;
                // the largest pull on a circle around the tip is 1.299 times that straight ahead
                let near = 0.75 * 3.0f64.sqrt() * k / (2.0 * PI * 0.25).sqrt() / E;
                vec![
                    known("turn of the end", turned, (low.x - top.x) / high, 0.02),
                    known(
                        "strain 0.25 mm from the tip",
                        near,
                        r.found.peaks[1].strain.along,
                        0.08,
                    ),
                ]
            }
            Self::DeepNotch => {
                // from Neuber, Theory of Notch Stresses, two notches shaped as a hyperbola with little left between them
                let (left, radius, out, n) = (2.0f64, 0.5f64, 12.0f64, 40);
                // y = left cosh t and x = sqrt(left radius) sinh t is the wall of one notch
                let last = (out / left).acosh();
                let wall = |i: usize| {
                    let t = last * (i as f64 / n as f64 * 2.0 - 1.0);
                    // more points near the tip
                    let t = t * (0.4 + 0.6 * (t / last).abs());
                    ((left * radius).sqrt() * t.sinh(), left * t.cosh())
                };
                let long = 26.0;
                let mut outline = vec![(-long, 0.0), (long, 0.0), (long, out)];
                outline.extend((0..=n).rev().map(wall));
                outline.push((-long, out));
                let count = outline.len();
                // the edges: the middle of the bar, the pulled end, ..., the held end
                let body = Facets::prism(&[outline], 0.6).labeled(1 + count..2 + count, 0);
                let body = body.labeled(2..3, 1).labeled(0..1, 2).labeled(3..4, 3);
                let mean = 10.0;
                let case = case_of(0.0, &SLIDES, Push::Force(X * (mean * left * 0.6)));
                let r = solve(&body, &case, grain(1.5, 1.5, scale), bench)?;
                let q: f64 = left / radius;
                let more = 2.0 * (q + 1.0) * q.sqrt() / ((q + 1.0) * q.sqrt().atan() + q.sqrt());
                let strain = r.strain_at(point(0.0, left - 0.001, 0.3))?.xx;
                vec![known("strain at the notch", more * mean / E, strain, 0.04)]
            }
        })
    }
}

/// How stress grows toward the edge of a glued face where the free side stands square on it: the power of the distance,
/// above zero. Williams 1952, a wedge of 90 degrees with one side glued and one free, that cannot get thicker
fn glued_edge(ratio: f64) -> f64 {
    let k = 3.0 - 4.0 * ratio;
    let off = |l: f64| (l * PI / 2.0).sin().powi(2) - ((k + 1.0).powi(2) - 4.0 * l * l) / (4.0 * k);
    let (mut low, mut high) = (0.5, 1.0);
    for _ in 0..60 {
        let middle = f64::midpoint(low, high);
        if off(middle) < 0.0 {
            low = middle
        } else {
            high = middle
        }
    }
    1.0 - low
}

/// A beam that is held at one end and pushed at the other, with its shear (Timoshenko)
fn beam(
    [long, wide, high]: [f64; 3],
    force: f64,
    across: f64,
    grain: Grain,
    limit: f64,
    bench: &Bench,
) -> Result<Vec<Known>, Trouble> {
    let body = Facets::prism(&[rectangle(long, wide)], high)
        .labeled(5..6, 0)
        .labeled(3..4, 1);
    let mut case = case_of(0.0, &HELD, Push::Force(UP * -force));
    case.stuff.across = across;
    let r = solve(&body, &case, grain, bench)?;
    let inertia = wide * high.powi(3) / 12.0;
    let shear = 5.0 / 6.0 * across / 2.0 * wide * high;
    let way = force * long.powi(3) / (3.0 * E * inertia) + force * long / shear;
    let strain = r.strain_at(point(long / 2.0, wide / 2.0, high - 0.001))?.xx;
    Ok(vec![
        known(WAY, way, r.found.way, limit),
        known(
            "strain above, halfway",
            force * long / 2.0 * high / 2.0 / (E * inertia),
            strain,
            limit,
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_of_a_glued_face_grows_as_in_the_tables() {
        // the well-known 0.289 for steel, with a ratio of 0.3
        assert!(
            (glued_edge(0.3) - 0.2888).abs() < 1e-3,
            "{}",
            glued_edge(0.3)
        );
        assert!((glued_edge(0.35) - 0.32).abs() < 2e-3);
    }
}
