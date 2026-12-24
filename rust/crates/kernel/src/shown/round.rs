//! Cylinders, cones, balls and rings that move until some points lie on them

use std::f64::consts::PI;

use crate::moments::Moments;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::surface::beside::RoundGap;
use crate::trig::{cos, hypot, sin, sin_cos_degrees};
use crate::vector::{ORIGIN, V3};

/// A cylinder, a cone, a ball or a ring, so every place has a distance from it
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Round(Surface);

/// The numbers of a round surface that a fit may change, seen from a point beside the data
#[derive(Clone, Copy)]
struct Model {
    at: Axis,
    sizes: Sizes,
}

/// What a round surface has beside its axis
#[derive(Clone, Copy)]
enum Sizes {
    Cylinder {
        radius: f64,
    },
    Cone {
        /// The distance of its side from the base point
        off: f64,
        /// Half the angle at the tip, in radians
        angle: f64,
    },
    Ball {
        radius: f64,
    },
    Ring {
        radius: f64,
        /// The place of its middle along the axis
        along: f64,
        tube: f64,
    },
}

/// How many numbers a fit may change at most
const MOST_SIZES: usize = 7;

/// More points than this make a fit slower and no better
pub(super) const FIT_POINTS: usize = 600;

const FIT_STEPS: usize = 40;

/// One number for each that a fit may change
type Row = [f64; MOST_SIZES];

impl Round {
    /// `None` for a surface of another kind
    pub(super) fn new(s: Surface) -> Option<Self> {
        let is_round = match s {
            Surface::Cylinder { .. }
            | Surface::Cone { .. }
            | Surface::Sphere { .. }
            | Surface::Torus { .. } => true,
            Surface::Flat { .. }
            | Surface::Turned { .. }
            | Surface::Free
            | Surface::Unknown { .. } => false,
        };
        is_round.then_some(Self(s))
    }

    pub(super) fn cylinder(axis: Axis, radius: f64, hollow: bool) -> Self {
        Self(Surface::Cylinder {
            axis,
            radius,
            hollow,
        })
    }

    pub(super) fn cone(axis: Axis, degrees: f64, hollow: bool) -> Self {
        Self(Surface::Cone {
            axis,
            degrees,
            hollow,
        })
    }

    pub(super) fn ball(center: V3, radius: f64, hollow: bool) -> Self {
        Self(Surface::Sphere {
            center,
            radius,
            hollow,
        })
    }

    pub(super) fn ring(axis: Axis, ring_radius: f64, tube_radius: f64, hollow: bool) -> Self {
        Self(Surface::Torus {
            axis,
            ring_radius,
            tube_radius,
            hollow,
        })
    }

    pub(super) fn surface(self) -> Surface {
        self.0
    }

    /// How far a place is off, see [`Surface::round_gap`]
    pub(super) fn gap(self, p: V3) -> RoundGap {
        self.0.round_gap(p).expect("a round surface has a formula")
    }

    /// How far a place is off on either side
    pub(super) fn off(self, p: V3) -> f64 {
        self.gap(p).off.abs()
    }

    /// The way out of the material, where `way` is that of a [`RoundGap`]
    pub(super) fn turned_out(self, way: V3) -> V3 {
        if self.0.is_hollow() { way * -1.0 } else { way }
    }

    /// The same one with its material on the side that a patch with this normal has it on
    pub(super) fn facing(self, middle: V3, normal: V3) -> Self {
        if self.gap(middle).way.dot(normal) < 0.0 {
            Self(self.0.flipped())
        } else {
            self
        }
    }

    /// Whether it bends in both directions, so that its facets change their depth from row to row
    pub(super) fn curves_doubly(self) -> bool {
        matches!(self.0, Surface::Sphere { .. } | Surface::Torus { .. })
    }

    /// The axis of a cylinder or a cone
    pub(super) fn strip_axis(self) -> Option<Axis> {
        match self.0 {
            Surface::Cylinder { axis, .. } | Surface::Cone { axis, .. } => Some(axis),
            _ => None,
        }
    }

    /// The axis of anything but a ball
    pub(super) fn axis(self) -> Option<Axis> {
        match self.0 {
            Surface::Torus { axis, .. } => Some(axis),
            _ => self.strip_axis(),
        }
    }

    /// How sharply it curves at a place, as the radius of the tightest circle in it
    pub(super) fn tightest(self, p: V3) -> f64 {
        match self.0 {
            Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => radius,
            Surface::Torus { tube_radius, .. } => tube_radius,
            Surface::Cone { axis, degrees, .. } => {
                axis.view(p).out / sin_cos_degrees(degrees).1.max(1e-9)
            }
            _ => f64::INFINITY,
        }
    }

    /// Whether two are of one kind and size, with the material on the same side
    pub(super) fn is_like(self, b: Self, within: f64) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= within;
        let sizes = match (self.0, b.0) {
            (Surface::Cylinder { radius, .. }, Surface::Cylinder { radius: size, .. })
            | (Surface::Sphere { radius, .. }, Surface::Sphere { radius: size, .. }) => {
                near(radius, size)
            }
            (Surface::Cone { degrees, .. }, Surface::Cone { degrees: angle, .. }) => {
                (degrees - angle).abs() <= 0.5
            }
            (
                Surface::Torus {
                    ring_radius,
                    tube_radius,
                    ..
                },
                Surface::Torus {
                    ring_radius: ring,
                    tube_radius: tube,
                    ..
                },
            ) => near(ring_radius, ring) && near(tube_radius, tube),
            _ => return false,
        };
        self.0.is_hollow() == b.0.is_hollow() && sizes
    }

    /// The root of the mean square of the distances of some points
    pub(super) fn scatter(self, points: &[V3]) -> f64 {
        let squares = points.iter().fold(0.0, |sum, &p| {
            let off = self.gap(p).off;
            sum + off * off
        });
        (squares / points.len() as f64).sqrt()
    }

    /// Moves and turns it until the points lie on it as well as they can
    ///
    /// Least squares over the distances of `most` of the points, by the steps of Levenberg and
    /// Marquardt. With `within` it gives up after a few steps that end far from it, which saves most
    /// of the time on a scan
    pub(super) fn fitted_to(self, all: &[V3], most: usize, within: Option<f64>) -> Option<Self> {
        self.fitted(all, most, within, None)
    }

    /// The same for a cone whose tip is known. It counts like another point, by its distance from the
    /// tip of the fit
    pub(super) fn fitted_with_tip(self, all: &[V3], most: usize, tip: Option<V3>) -> Option<Self> {
        self.fitted(all, most, None, tip)
    }

    fn fitted(self, all: &[V3], most: usize, within: Option<f64>, tip: Option<V3>) -> Option<Self> {
        let sampled: Vec<V3>;
        let points = if all.len() <= most {
            all
        } else {
            sampled = (0..most).map(|i| all[i * all.len() / most]).collect();
            &sampled
        };
        if points.is_empty() {
            return None;
        }
        let share = 1.0 / points.len() as f64;
        let middle = points.iter().fold(ORIGIN, |sum, &p| sum + p * share);
        let mut model = Model::of(self, middle);
        let n = model.sizes.count();
        if points.len() < n {
            return None;
        }
        let mut cost = model.cost(points, tip);
        let mut damp = 1e-4;
        for round in 0..FIT_STEPS {
            // a start close to the right shape doubles its digits with each step
            let is_far = |w: f64| round >= 4 && cost > 100.0 * w * w * points.len() as f64;
            if within.is_some_and(is_far) {
                return None;
            }
            let (x, y) = model.at.direction.sides();
            let mut square = [[0.0; MOST_SIZES]; MOST_SIZES];
            let mut right = [0.0; MOST_SIZES];
            let rows = points.iter().map(|&p| model.row(x, y, p));
            let of_tip = tip.and_then(|p| model.tip_rows(x, y, p));
            for (off, row) in rows.chain(of_tip.into_iter().flatten()) {
                for i in 0..n {
                    right[i] -= row[i] * off;
                    for k in 0..=i {
                        square[i][k] += row[i] * row[k];
                    }
                }
            }
            let mut gain = None;
            for _ in 0..12 {
                if let Some(by) = solve_damped(&square, right, n, damp) {
                    let next = model.stepped(x, y, by);
                    let worth = next.cost(points, tip);
                    if worth < cost {
                        gain = Some(cost - worth);
                        model = next;
                        cost = worth;
                        damp = (damp * 0.1).max(1e-15);
                        break;
                    }
                }
                damp = (damp * 10.0).max(1e-12);
            }
            if gain.is_none_or(|gain| gain <= 1e-6 * cost) {
                break;
            }
        }
        model.round(self.0.is_hollow())
    }
}

impl Axis {
    /// The same axis, named by its point nearest to `p`
    pub(super) fn beside(self, p: V3) -> Self {
        let way = self.direction.vector();
        Self {
            through: self.through + way * (p - self.through).dot(way),
            direction: self.direction,
        }
    }
}

impl Sizes {
    /// How many numbers a fit changes, with those of the axis
    fn count(self) -> usize {
        match self {
            Self::Cylinder { .. } => 5,
            Self::Cone { .. } => 6,
            Self::Ball { .. } => 4,
            Self::Ring { .. } => 7,
        }
    }
}

impl Model {
    fn of(s: Round, near: V3) -> Self {
        match s.0 {
            Surface::Cone { axis, degrees, .. } => {
                let at = axis.beside(near);
                let (sin, _) = sin_cos_degrees(degrees);
                let along = (at.through - axis.through).dot(axis.direction.vector());
                Self {
                    at,
                    sizes: Sizes::Cone {
                        off: along * sin,
                        angle: degrees * PI / 180.0,
                    },
                }
            }
            Surface::Sphere { center, radius, .. } => Self {
                at: Axis {
                    through: center,
                    direction: Direction::Z,
                },
                sizes: Sizes::Ball { radius },
            },
            Surface::Torus {
                axis,
                ring_radius,
                tube_radius,
                ..
            } => {
                let at = axis.beside(near);
                Self {
                    at,
                    sizes: Sizes::Ring {
                        radius: ring_radius,
                        along: (axis.through - at.through).dot(axis.direction.vector()),
                        tube: tube_radius,
                    },
                }
            }
            Surface::Cylinder { axis, radius, .. } => Self {
                at: axis.beside(near),
                sizes: Sizes::Cylinder { radius },
            },
            Surface::Flat { .. }
            | Surface::Turned { .. }
            | Surface::Free
            | Surface::Unknown { .. } => unreachable!("`Round::new` refuses these"),
        }
    }

    /// The surface, or `None` when the numbers make no such shape
    fn round(self, hollow: bool) -> Option<Round> {
        let Axis { through, direction } = self.at;
        let way = direction.vector();
        match self.sizes {
            Sizes::Cylinder { radius } => {
                (radius > 0.0).then(|| Round::cylinder(self.at, radius, hollow))
            }
            // a line, a needle or a plane has no tip to speak of
            Sizes::Cone { off, angle } => (angle.abs() > 1e-3 && angle.abs() < 1.5698).then(|| {
                let axis = Axis {
                    through: through - way * (off / sin(angle)),
                    direction: if angle < 0.0 {
                        direction.reversed()
                    } else {
                        direction
                    },
                };
                Round::cone(axis, angle.abs() * 180.0 / PI, hollow)
            }),
            Sizes::Ball { radius } => (radius > 0.0).then(|| Round::ball(through, radius, hollow)),
            Sizes::Ring {
                radius,
                along,
                tube,
            } => (radius > 0.0 && tube > 0.0).then(|| {
                let axis = Axis {
                    through: through + way * along,
                    direction,
                };
                Round::ring(axis, radius, tube, hollow)
            }),
        }
    }

    /// How far a point lies off, and what each number of the model changes about it
    fn row(self, x: V3, y: V3, p: V3) -> (f64, Row) {
        let mut row = [0.0; MOST_SIZES];
        let at = self.at.view(p);
        let (off, by_out, by_along) = match self.sizes {
            Sizes::Ball { radius } => {
                let d = p - self.at.through;
                let n = d.unit();
                row[0] = -n.dot(x);
                row[1] = -n.dot(y);
                row[2] = -n.dot(self.at.direction.vector());
                row[3] = -1.0;
                return (d.len() - radius, row);
            }
            Sizes::Cylinder { radius } => {
                row[4] = -1.0;
                (at.out - radius, 1.0, 0.0)
            }
            Sizes::Cone { off, angle } => {
                let (sin, cos) = (sin(angle), cos(angle));
                row[4] = -1.0;
                row[5] = -at.out * sin - at.along * cos;
                (at.out * cos - at.along * sin - off, cos, -sin)
            }
            Sizes::Ring {
                radius,
                along,
                tube,
            } => {
                let (a, b) = (at.out - radius, at.along - along);
                let long = hypot(a, b).max(1e-300);
                row[4] = -a / long;
                row[5] = -b / long;
                row[6] = -1.0;
                (long - tube, a / long, b / long)
            }
        };
        let (cx, cy) = (at.way.dot(x), at.way.dot(y));
        // the axis moves sideways, or leans over around its base point
        let lean = at.out * by_along - at.along * by_out;
        row[0] = -by_out * cx;
        row[1] = -by_out * cy;
        row[2] = lean * cx;
        row[3] = lean * cy;
        (off, row)
    }

    fn stepped(self, x: V3, y: V3, by: Row) -> Self {
        let base = self.at.through + x * by[0] + y * by[1];
        let way = self.at.direction.vector();
        let sizes = match self.sizes {
            Sizes::Ball { radius } => {
                return Self {
                    at: Axis {
                        through: base + way * by[2],
                        direction: self.at.direction,
                    },
                    sizes: Sizes::Ball {
                        radius: radius + by[3],
                    },
                };
            }
            Sizes::Cylinder { radius } => Sizes::Cylinder {
                radius: radius + by[4],
            },
            Sizes::Cone { off, angle } => Sizes::Cone {
                off: off + by[4],
                angle: angle + by[5],
            },
            Sizes::Ring {
                radius,
                along,
                tube,
            } => Sizes::Ring {
                radius: radius + by[4],
                along: along + by[5],
                tube: tube + by[6],
            },
        };
        let at = Axis {
            through: base,
            direction: Direction::of_unit((way + x * by[2] + y * by[3]).unit()),
        };
        Self { at, sizes }
    }

    /// How far the tip of a cone is from a point along each direction, and what each number changes
    /// about it
    fn tip_rows(self, x: V3, y: V3, p: V3) -> Option<[(f64, Row); 3]> {
        let Sizes::Cone { off, angle } = self.sizes else {
            return None;
        };
        let (sin, cos) = (sin(angle), cos(angle));
        let (way, back) = (self.at.direction.vector(), off / sin);
        let gap = self.at.through - way * back - p;
        let mut rows = [x, y, way].map(|d| (gap.dot(d), [0.0; MOST_SIZES]));
        for (i, (_, row)) in rows.iter_mut().take(2).enumerate() {
            row[i] = 1.0;
            row[i + 2] = -back;
        }
        rows[2].1[4] = -1.0 / sin;
        rows[2].1[5] = back * cos / sin;
        Some(rows)
    }

    fn cost(self, points: &[V3], tip: Option<V3>) -> f64 {
        let (x, y) = self.at.direction.sides();
        let square = |(off, _): (f64, Row)| off * off;
        let of_tip = tip.and_then(|p| self.tip_rows(x, y, p));
        let first = of_tip.into_iter().flatten().map(square).sum();
        points
            .iter()
            .fold(first, |sum, &p| sum + square(self.row(x, y, p)))
    }
}

/// Solves a symmetric system of `n` rows of which only the lower half is given, after its diagonal
/// grew by the share `damp`
fn solve_damped(square: &[Row; MOST_SIZES], right: Row, n: usize, damp: f64) -> Option<Row> {
    let mut low = *square;
    for r in 0..n {
        for c in 0..=r {
            let mut sum = square[r][c];
            if r == c {
                sum = sum * (1.0 + damp) + 1e-300;
            }
            for k in 0..c {
                sum -= low[r][k] * low[c][k];
            }
            if r != c {
                low[r][c] = sum / low[c][c];
            } else if sum > 0.0 {
                low[r][r] = sum.sqrt();
            } else {
                return None;
            }
        }
    }
    let mut x = right;
    for r in 0..n {
        for k in 0..r {
            x[r] -= low[r][k] * x[k];
        }
        x[r] /= low[r][r];
    }
    for r in (0..n).rev() {
        for k in r + 1..n {
            x[r] -= low[k][r] * x[k];
        }
        x[r] /= low[r][r];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// The circle through three places, as the axis through its middle that it turns around. `None` on a
/// line
pub(super) fn circle_around(a: V3, b: V3, c: V3) -> Option<Axis> {
    let (u, v) = (b - a, c - a);
    let up = u.cross(v);
    let size = up.dot(up);
    (size > 1e-20 * u.dot(u) * v.dot(v)).then(|| {
        let to = (up.cross(u) * v.dot(v) + v.cross(up) * u.dot(u)) * (0.5 / size);
        Axis {
            through: a + to,
            direction: Direction::of_unit(up.unit()),
        }
    })
}

/// The ball that some points lie on, by a linear fit: its center and radius
pub(super) fn ball_through(places: &[V3]) -> Option<(V3, f64)> {
    // points around a center satisfy 2 c.p = p.p + const, which is linear once the means are taken
    // off
    let o = places[0];
    let count = places.len() as f64;
    let (mut mean, mut square) = (ORIGIN, 0.0);
    for &p in places {
        let d = p - o;
        mean = mean + d * (1.0 / count);
        square += d.dot(d) / count;
    }
    let (mut fit, mut right) = (Moments::default(), ORIGIN);
    for &p in places {
        let d = p - o;
        fit.add(d - mean, 2.0);
        right = right + (d - mean) * (d.dot(d) - square);
    }
    let center = o + fit.solve(right)?;
    let radius = places
        .iter()
        .fold(0.0, |sum, &p| sum + (p - center).len() / count);
    Some((center, radius))
}
