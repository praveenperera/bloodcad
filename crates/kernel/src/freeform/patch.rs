//! Smooth surfaces across a closed loop of curves in space

mod judge;
mod mesh;

use super::error::{
    FreeformError,
    FreeformErrorKind::{Askew, Crowded, NotClosed, Outside, Overhang, Overlaps, Shape, TooFine},
};
use super::mesh::CREASE;
use super::net::Look;
use super::plate::{Lean, Plate};
use super::{SurfaceSpot, WallSide};
use crate::budget::step;
use crate::error::{
    Place, ShapeError,
    ShapeErrorKind::{self, OutOfReach},
};
use crate::plane::{Direction, Plane};
use crate::region::{Region, encloses, segment_gap};
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::trig::atan;
use crate::vector::{ORIGIN, V2, V3, v2, v3};
use crate::wire::{SpaceCurve, Wire};

/// The patch leaves its loop by no more than this between the places where it is held
const HOLD: f64 = 0.002;
/// How many places on the loop may hold a patch
const MOST_HOLDS: usize = 1200;
/// A front that a neighbor gives must point to the front of the patch by at least this much
const LEAST_UP: f64 = 0.1;
/// Two places closer than this, seen square to the plane, would need a cliff between them
const LEAST_GAP: f64 = 0.01;
/// The front of a neighbor is square to the loop up to this cosine
const ASKEW: f64 = 0.02;
/// Between the places where a neighbor holds it, the patch leans away from the neighbor by no more
/// than this, in radians
const SWING: f64 = 0.02;
/// Places closer than this on a side are not split again for the sake of the lean, only for the
/// height
const SHORT: f64 = 0.05;
/// Where the patch is compared with its curves between two places. Not only halfway, because a
/// change that repeats along the loop can be the same there
const LOOKS: [f64; 3] = [0.29, 0.5, 0.83];
/// How often the places on the curves may get closer, and after how many rounds a guide has to be
/// held at its ends
const ROUNDS: usize = 12;
const ROUNDS_TO_HOLD: usize = 6;

/// Smooth surface that closes a loop of curves in space, like a skin stretched into a wire
///
/// It leaves the engine only as a solid, like a [`FreeSurface`](super::FreeSurface). Seen square to
/// its mean plane it is a height over that plane
#[derive(Clone, Debug)]
pub struct FreePatch {
    wire: Wire,
    plane: Plane,
    plate: Plate,
    through: Vec<V2>,
    /// Whether the loop was given the other way around
    is_turned: bool,
}

/// What a patch follows inside of its loop, and from where it is seen
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatchOptions {
    /// Places inside of the loop that the patch goes through
    pub points: Vec<V3>,
    /// Curves inside of the loop that the patch follows. They may end on the loop, and may only
    /// cross where they meet
    pub guides: Vec<Wire>,
    /// The direction from which the patch is seen as a height. It is the mean one of the loop when
    /// left out, so that the loop runs counterclockwise seen from the front
    pub facing: Option<Direction>,
}

/// What a curve holds
enum Role {
    /// The loop, with the direction in which the curve before it ends
    Rim {
        before: Direction,
    },
    Guide,
}

/// A curve that holds the patch at some places, given as shares of its way
struct Strand {
    curve: SpaceCurve,
    role: Role,
    places: Vec<f64>,
}

/// The mean plane of a loop, and the loop seen square to it
struct Frame<'a> {
    plane: Plane,
    edge: &'a [V2],
}

impl FreePatch {
    /// Smooth surface across a closed loop of curves
    ///
    /// The loop may have any number of sides and need not be flat. Without points inside it bends
    /// as little as it can. brepjs calls this `filledFace` and `nSidedFace`
    pub fn across(outline: &Wire, options: &PatchOptions) -> Result<Self, FreeformError> {
        Self::new(outline, options, |_| None)
    }

    /// Smooth surface across a loop that carries on a surface around it without an edge
    ///
    /// `front` gives the direction in front of that surface at a place of the loop. It has to be
    /// square to the loop
    pub fn meeting(
        outline: &Wire,
        options: &PatchOptions,
        front: impl Fn(V3) -> Direction,
    ) -> Result<Self, FreeformError> {
        Self::new(outline, options, |p| Some(front(p)))
    }

    fn new(
        outline: &Wire,
        options: &PatchOptions,
        front: impl Fn(V3) -> Option<Direction>,
    ) -> Result<Self, FreeformError> {
        if !outline.is_closed() {
            return Err(NotClosed.at(outline.last_place()));
        }
        let (square, middle) = area_and_middle(outline);
        let facing = match options.facing {
            Some(d) => d,
            None => Direction::new(square).map_err(|_| Overlaps)?,
        };
        let plane = Plane::facing(middle, facing)?;
        let is_turned = square.dot(facing.vector()) < 0.0;
        let wire = if is_turned {
            outline.reversed()
        } else {
            outline.clone()
        };
        let points: Vec<V3> = options
            .points
            .iter()
            .map(|&p| height_over(plane, p))
            .collect();
        let through: Vec<V2> = points.iter().map(|p| v2(p.x, p.y)).collect();
        let mut ring = wire.points(Tolerance::new(HOLD, 8.0)?)?;
        ring.pop();
        let ring = ring.into_iter().map(|p| plane.to_local(p)).collect();
        let shadow = region(plane, ring)?;
        let frame = Frame {
            plane,
            edge: &shadow.loops()[0],
        };
        for (i, (&p, &at)) in through.iter().zip(&options.points).enumerate() {
            if !at.is_in_reach() {
                return Err(OutOfReach.into());
            }
            let gap = through[..i]
                .iter()
                .fold(frame.gap_to_loop(p), |gap, &q| gap.min((p - q).len()));
            if gap <= LEAST_GAP {
                return Err(Crowded.at(at));
            }
            if !encloses(frame.edge, p) {
                return Err(Outside.at(at));
            }
        }
        let plate = frame.plate(&points, strands_of(&wire, &options.guides), front)?;
        Ok(Self {
            wire,
            plane,
            plate,
            through,
            is_turned,
        })
    }

    /// The place on the patch in line with `at`, seen square to the mean plane, and the direction in
    /// front of it
    ///
    /// Outside of the loop the surface goes on for a while, but nothing holds it there
    pub fn spot(&self, at: V3) -> Result<SurfaceSpot, FreeformError> {
        if !at.is_in_reach() {
            return Err(OutOfReach.into());
        }
        let l = self.look(self.plane.to_local(at));
        Ok(SurfaceSpot {
            at: l.at,
            front: Direction::of_unit(l.upright()),
        })
    }

    /// A plate of the same thickness everywhere, measured square to the patch
    ///
    /// The back is [`START_FACE`](crate::START_FACE) and the front [`END_FACE`](crate::END_FACE).
    /// The rim has one wall for every curve of the loop, in order
    pub fn with_thickness(
        &self,
        thickness: f64,
        side: WallSide,
        tolerance: Tolerance,
    ) -> Result<Solid, FreeformError> {
        let layers = side.layers(thickness)?;
        self.sheet(&layers, tolerance)?.wall(layers, tolerance)
    }

    /// A block between the patch and a plane that lies below it
    ///
    /// The bottom is [`START_FACE`](crate::START_FACE), the patch [`END_FACE`](crate::END_FACE), and
    /// the sides are walls, one for every curve of the loop
    pub fn down_to(&self, floor: Plane, tolerance: Tolerance) -> Result<Solid, FreeformError> {
        self.sheet(&[], tolerance)?.block(floor)
    }

    /// The solid between the patch and its loop, which has to be flat
    ///
    /// Join it to a part whose flat face has the same outline, and the face becomes a cap. The flat
    /// side is [`START_FACE`](crate::START_FACE) and the patch wall 0
    pub fn filled(&self, tolerance: Tolerance) -> Result<Solid, FreeformError> {
        self.sheet(&[], tolerance)?.filled()
    }

    fn look(&self, at: V2) -> Look {
        let r = self.plate.rise(at);
        let [x, y, up] =
            [self.plane.x(), self.plane.y(), self.plane.normal()].map(Direction::vector);
        Look {
            at: self.plane.to_world(at) + up * r.height,
            along: x + up * r.slope.x,
            up: y + up * r.slope.y,
            along2: up * r.xx,
            both: up * r.xy,
            up2: up * r.yy,
        }
    }
}

impl Look {
    /// The direction in front of a height, which always has one
    #[inline]
    fn upright(&self) -> V3 {
        self.along.cross(self.up).unit()
    }
}

/// The area that a loop goes around, as a vector square to it, and its mean place, by many short
/// steps
fn area_and_middle(outline: &Wire) -> (V3, V3) {
    const STEPS: u32 = 32;
    let first = outline.first_place();
    let (mut square, mut middle, mut count) = (ORIGIN, ORIGIN, 0);
    for c in outline.curves() {
        for i in 0..STEPS {
            let [p, q] = [i, i + 1].map(|i| c.at(f64::from(i) / f64::from(STEPS)));
            square = square + (p - first).cross(q - first);
            middle = middle + p;
            count += 1;
        }
    }
    (square, middle * (1.0 / f64::from(count)))
}

/// The region inside of a loop, seen from the front of its plane
fn region(plane: Plane, ring: Vec<V2>) -> Result<Region, FreeformError> {
    Region::new(vec![ring]).map_err(|e: ShapeError| {
        let kind = match e.kind {
            ShapeErrorKind::OutOfReach => Shape(e.kind),
            _ => Overlaps,
        };
        match e.place {
            Some(Place::Sketch(p)) => kind.at(plane.to_world(p)),
            _ => kind.into(),
        }
    })
}

/// The place of a point on a plane, and its height over it
fn height_over(plane: Plane, at: V3) -> V3 {
    let flat = plane.to_local(at);
    let height = (at - plane.origin()).dot(plane.normal().vector());
    v3(flat.x, flat.y, height)
}

/// All curves that hold a patch, with 7 places each to begin with
fn strands_of(rim: &Wire, guides: &[Wire]) -> Vec<Strand> {
    let places: Vec<f64> = (0..7).map(|i| f64::from(i) / 6.0).collect();
    let mut before = rim.curves().last().copied();
    let mut out = Vec::new();
    for &curve in rim.curves() {
        if let Some(b) = before.replace(curve) {
            out.push(Strand {
                curve,
                role: Role::Rim {
                    before: b.tangent(1.0),
                },
                places: places.clone(),
            });
        }
    }
    for &curve in guides.iter().flat_map(Wire::curves) {
        out.push(Strand {
            curve,
            role: Role::Guide,
            places: places.clone(),
        });
    }
    out
}

impl Frame<'_> {
    fn gap_to_loop(&self, p: V2) -> f64 {
        let next = self.edge[1..].iter().chain(self.edge.first());
        self.edge
            .iter()
            .zip(next)
            .fold(f64::INFINITY, |gap, (&a, &b)| gap.min(segment_gap(p, a, b)))
    }

    /// The height that goes through all points and curves. The places on each curve get closer until
    /// it keeps to the curve between them
    fn plate(
        &self,
        points: &[V3],
        mut strands: Vec<Strand>,
        front: impl Fn(V3) -> Option<Direction>,
    ) -> Result<Plate, FreeformError> {
        for round in 1..=ROUNDS {
            let (held, leans) = self.holds(points, &strands, &front)?;
            if held.len() + leans.len() > 2 * MOST_HOLDS {
                return Err(TooFine.into());
            }
            let plate = Plate::new(&held, &leans)?.ok_or(TooFine)?;
            let mut is_done = true;
            for s in &mut strands {
                is_done &= !self.split(s, &plate, &front)?;
            }
            // only a guide that ends over the loop, or over another curve, is not held at its ends
            // by now
            if is_done || round == ROUNDS_TO_HOLD {
                for s in strands.iter().filter(|s| matches!(s.role, Role::Guide)) {
                    for at in [s.curve.from_point(), s.curve.to_point()] {
                        let p = height_over(self.plane, at);
                        if (plate.rise(v2(p.x, p.y)).height - p.z).abs() > LEAST_GAP {
                            return Err(Crowded.at(at));
                        }
                    }
                }
            }
            if is_done {
                return Ok(plate);
            }
        }
        Err(TooFine.into())
    }

    /// The heights and slopes at all places of the curves, after those of the points
    fn holds(
        &self,
        points: &[V3],
        strands: &[Strand],
        front: impl Fn(V3) -> Option<Direction>,
    ) -> Result<(Vec<V3>, Vec<Lean>), FreeformError> {
        let mut held = points.to_vec();
        let mut leans = Vec::new();
        for Strand {
            curve,
            role,
            places,
        } in strands
        {
            let Role::Rim { before } = role else {
                for &t in places {
                    self.hold(&mut held, curve.at(t))?;
                }
                continue;
            };
            for &t in &places[..places.len() - 1] {
                let p = curve.at(t);
                held.push(height_over(self.plane, p));
                let Some(d) = front(p) else {
                    continue;
                };
                let way = curve.tangent(t);
                let lean = self.lean(p, way, d)?;
                // two sides that meet in a corner already say how the patch lies there, so the
                // neighbor must agree
                if t == 0.0 && before.vector().dot(way.vector()) < CREASE {
                    self.lean(p, *before, d)?;
                } else {
                    leans.push(lean);
                }
            }
        }
        Ok((held, leans))
    }

    /// Adds a place halfway between two of a curve where the height leaves it. Says whether there
    /// was one
    fn split(
        &self,
        s: &mut Strand,
        plate: &Plate,
        front: impl Fn(V3) -> Option<Direction>,
    ) -> Result<bool, FreeformError> {
        let c = s.curve;
        let mut more = Vec::with_capacity(s.places.len());
        let mut is_split = false;
        for w in s.places.windows(2) {
            step(LOOKS.len() * plate.steps())?;
            let (from, to) = (w[0], w[1]);
            more.push(from);
            let is_short = (c.at(from) - c.at(to)).len() < SHORT;
            let has_lean = matches!(s.role, Role::Rim { .. }) && !is_short;
            let mut is_off = false;
            for share in LOOKS {
                let t = from + (to - from) * share;
                let at = c.at(t);
                let p = height_over(self.plane, at);
                let r = plate.rise(v2(p.x, p.y));
                is_off |= (r.height - p.z).abs() > HOLD;
                if has_lean && let Some(d) = front(at) {
                    let lean = self.lean(at, c.tangent(t), d)?;
                    let turn = atan(r.slope.dot(lean.way)) - atan(lean.slope);
                    is_off |= turn.abs() > SWING;
                }
            }
            if is_off {
                more.push((from + to) / 2.0);
                is_split = true;
            }
        }
        more.push(1.0);
        s.places = more;
        Ok(is_split)
    }

    /// Adds a place on a guide, unless the loop, a point or another guide holds the patch there
    /// already
    fn hold(&self, held: &mut Vec<V3>, at: V3) -> Result<(), FreeformError> {
        let q = height_over(self.plane, at);
        let flat = v2(q.x, q.y);
        if self.gap_to_loop(flat) <= LEAST_GAP {
            return Ok(());
        }
        if !encloses(self.edge, flat) {
            return Err(Outside.at(at));
        }
        let there = held
            .iter()
            .find(|o| (v2(o.x, o.y) - flat).len() <= LEAST_GAP);
        match there {
            // two guides that pass over each other
            Some(o) if (o.z - q.z).abs() > LEAST_GAP => return Err(Crowded.at(at)),
            Some(_) => {}
            None => held.push(q),
        }
        Ok(())
    }

    /// How a neighbor makes the patch rise across the loop at `at`, where the loop runs along `way`
    fn lean(&self, at: V3, way: Direction, front: Direction) -> Result<Lean, FreeformError> {
        let p = self.plane;
        let [x, y, up] = [p.x(), p.y(), p.normal()].map(Direction::vector);
        let (way, front) = (way.vector(), front.vector());
        let n = v3(front.dot(x), front.dot(y), front.dot(up));
        if n.z < LEAST_UP {
            return Err(Overhang.at(at));
        }
        if front.dot(way).abs() > ASKEW {
            return Err(Askew.at(at));
        }
        let across = v2(way.dot(x), way.dot(y)).left();
        if across.len() <= LEAST_UP {
            return Err(Overhang.at(at));
        }
        let across = across * (1.0 / across.len());
        Ok(Lean {
            at: p.to_local(at),
            way: across,
            slope: -(n.x * across.x + n.y * across.y) / n.z,
        })
    }
}
