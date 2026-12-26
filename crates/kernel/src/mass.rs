//! What volume, surface and edges of a solid weigh in at, and where they balance

use std::cmp::Ordering;

use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{BadNumber, Empty, NotFound},
};
use crate::moments::Moments;
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::topology::Topology;
use crate::vector::{ORIGIN, V3};

/// How a body resists turning around the axes through its center, for a density of 1
///
/// The unit is mm⁵. `xx` belongs to a turn around x, and `xy` is minus the integral of x times y.
/// Multiply by a density in g/mm³ for g mm²
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inertia {
    /// Around x
    pub xx: f64,
    /// Around y
    pub yy: f64,
    /// Around z
    pub zz: f64,
    /// Between x and y
    pub xy: f64,
    /// Between x and z
    pub xz: f64,
    /// Between y and z
    pub yz: f64,
}

/// What the volume of a solid weighs in at
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeProps {
    /// Volume in mm³
    pub volume: f64,
    /// The point where the solid balances
    pub center: V3,
    /// Around the center
    pub inertia: Inertia,
}

/// What a thin skin over a surface weighs in at
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceProps {
    /// Area in mm²
    pub area: f64,
    /// The point where the skin balances
    pub center: V3,
}

/// What thin wires along edges weigh in at
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearProps {
    /// Length in mm
    pub length: f64,
    /// The point where the wires balance
    pub center: V3,
}

/// A box turned along the main axes of a solid
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MainBox {
    /// The middle of the box
    pub center: V3,
    /// The directions of its sides, in the order of `size`. Each is at right angles to the others,
    /// and the third is the first turned onto the second by the right-hand rule
    pub axes: [Direction; 3],
    /// The lengths of its sides in mm, the longest first
    pub size: [f64; 3],
}

/// The densest solids at room temperature stay far below this, in g/cm³
const MOST_DENSITY: f64 = 100.0;

/// A density that a material can have, above 0 and at most 100 g/cm³
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialDensity(f64);

impl MaterialDensity {
    /// Takes g/cm³, such as 1.24 for PLA
    pub fn new(density: f64) -> Result<Self, InspectError> {
        if density > 0.0 && density <= MOST_DENSITY {
            Ok(Self(density))
        } else {
            Err(BadNumber.into())
        }
    }
}

impl From<Moments> for Inertia {
    /// The inertia of a volume that is spread like this
    fn from(m: Moments) -> Self {
        Self {
            xx: m.yy + m.zz,
            yy: m.xx + m.zz,
            zz: m.xx + m.yy,
            xy: -m.xy,
            xz: -m.xz,
            yz: -m.yz,
        }
    }
}

impl From<Inertia> for Moments {
    /// The spread of the volume, from which the inertia comes
    fn from(i: Inertia) -> Self {
        let half = (i.xx + i.yy + i.zz) / 2.0;
        Self {
            xx: half - i.xx,
            yy: half - i.yy,
            zz: half - i.zz,
            xy: -i.xy,
            xz: -i.xz,
            yz: -i.yz,
        }
    }
}

impl Inertia {
    /// The resistance to a turn around a direction through the center
    fn around(self, d: V3) -> f64 {
        let m = Moments {
            xx: self.xx,
            yy: self.yy,
            zz: self.zz,
            xy: self.xy,
            xz: self.xz,
            yz: self.yz,
        };
        m.times(d).dot(d)
    }
}

impl VolumeProps {
    /// Weight in grams. The solid counts as filled
    pub fn grams(&self, density: MaterialDensity) -> f64 {
        self.volume * density.0 / 1000.0
    }

    /// Inertia around any axis, in mm⁵ for a density of 1
    pub fn inertia_around(&self, axis: Axis) -> f64 {
        let d = axis.direction.vector();
        let arm = (self.center - axis.through).cross(d).len();
        self.inertia.around(d) + self.volume * arm * arm
    }

    /// The same with each bit of volume counted this often, such as by a density
    #[must_use]
    pub fn times(self, weight: f64) -> Self {
        Self {
            volume: self.volume * weight,
            inertia: Moments::from(self.inertia).weighted(weight).into(),
            ..self
        }
    }

    /// Volume, center and inertia of several parts as one body. Volume that two parts share counts
    /// twice
    pub fn together(parts: &[Self]) -> Result<Self, InspectError> {
        if parts.is_empty() {
            return Err(Empty.into());
        }
        let volume = parts.iter().fold(0.0, |sum, p| sum + p.volume);
        let sum = parts
            .iter()
            .fold(ORIGIN, |sum, p| sum + p.center * p.volume);
        let center = sum * (1.0 / volume);
        let mut spread = Moments::default();
        for p in parts {
            spread = spread.plus(p.inertia.into());
            spread.add(p.center - center, p.volume);
        }
        Ok(Self {
            volume,
            center,
            inertia: spread.into(),
        })
    }
}

impl Solid {
    /// Volume, center and inertia in one pass
    pub fn volume_props(&self) -> VolumeProps {
        // measuring from a point on the solid keeps the sums accurate far from the origin
        let o = self.near();
        let mut six = 0.0;
        let mut sum = ORIGIN;
        let mut spread = Moments::default();
        for t in self.places() {
            let [a, b, c] = t.map(|p| p - o);
            let v = a.dot(b.cross(c));
            let all = a + b + c;
            six += v;
            sum = sum + all * v;
            for p in [a, b, c, all] {
                spread.add(p, v / 120.0);
            }
        }
        let volume = six / 6.0;
        let center = sum * (1.0 / (4.0 * six));
        spread.add(center, -volume);
        VolumeProps {
            volume,
            center: o + center,
            inertia: spread.into(),
        }
    }

    /// Area and center of the whole surface
    pub fn surface_props(&self) -> SurfaceProps {
        let o = self.near();
        let mut area = 0.0;
        let mut sum = ORIGIN;
        for t in self.triangles() {
            let own = self.normal(t).len() / 2.0;
            area += own;
            for p in self.triangle(t) {
                sum = sum + (p - o) * (own / 3.0);
            }
        }
        SurfaceProps {
            area,
            center: o + sum * (1.0 / area),
        }
    }

    /// The box along the main axes of the inertia
    ///
    /// It fits a long part that lies at an angle, but it is not always the smallest box. A solid
    /// with equal inertia in two directions, such as a cube or a cylinder, has no main axes there,
    /// so the box takes any of them
    pub fn main_box(&self) -> MainBox {
        struct Extent {
            size: f64,
            axis: V3,
            middle: f64,
        }
        let o = self.near();
        let mut sides = Moments::from(self.volume_props().inertia)
            .main_axes()
            .map(|m| {
                let axis = largest_up(m.axis);
                let (low, high) = self
                    .points()
                    .iter()
                    .map(|&p| (p - o).dot(axis))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), d| {
                        (low.min(d), high.max(d))
                    });
                Extent {
                    size: high - low,
                    axis,
                    middle: (low + high) / 2.0,
                }
            });
        sides.sort_by(|a, b| b.size.partial_cmp(&a.size).unwrap_or(Ordering::Equal));
        let center = sides.iter().fold(o, |at, s| at + s.axis * s.middle);
        let [first, second, _] = &sides;
        MainBox {
            center,
            axes: [
                first.axis,
                second.axis,
                first.axis.cross(second.axis).unit(),
            ]
            .map(Direction::of_unit),
            size: sides.map(|s| s.size),
        }
    }
}

/// The direction or its opposite, so that its largest part is above zero
pub(crate) fn largest_up(a: V3) -> V3 {
    let big = if a.x.abs() >= a.y.abs() && a.x.abs() >= a.z.abs() {
        a.x
    } else if a.y.abs() >= a.z.abs() {
        a.y
    } else {
        a.z
    };
    if big < 0.0 { a * -1.0 } else { a }
}

impl Topology<'_> {
    /// Total length and center of all edges, each counted once. Fails with `NotFound` on a shape
    /// without edges, such as a sphere, and where none of them has a length
    pub fn linear_props(&self) -> Result<LinearProps, InspectError> {
        let first = self.edges().iter().next().ok_or(NotFound)?;
        let o = first.points()[0];
        let mut length = 0.0;
        let mut sum = ORIGIN;
        for e in self.edges() {
            length += e.length();
            sum = sum + (e.center() - o) * e.length();
        }
        if length == 0.0 {
            return Err(NotFound.at(o));
        }
        Ok(LinearProps {
            length,
            center: o + sum * (1.0 / length),
        })
    }
}
