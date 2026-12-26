//! Directions to look from, and planes that open parts up

use std::f64::consts::PI;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{Bounds, V3, v3};

use crate::error::SheetError;
use crate::words::{place, short};

const X: V3 = v3(1.0, 0.0, 0.0);
const Y: V3 = v3(0.0, 1.0, 0.0);
const Z: V3 = v3(0.0, 0.0, 1.0);

pub(crate) fn radians(degrees: f64) -> f64 {
    degrees * PI / 180.0
}

/// One of the three axes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    pub fn unit(self) -> V3 {
        match self {
            Self::X => X,
            Self::Y => Y,
            Self::Z => Z,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }

    pub fn of(self, p: V3) -> f64 {
        match self {
            Self::X => p.x,
            Self::Y => p.y,
            Self::Z => p.z,
        }
    }

    /// The axis that a unit vector runs along, in either direction
    pub fn along(v: V3) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.of(v).abs() > 1.0 - 1e-12)
    }
}

/// How far the 32-bit coordinates of a file can be off along a unit vector, for parts in this box
///
/// Only the axes along that vector count. A thin part may be far out along another one
pub(crate) fn rounding(b: Bounds, along: V3) -> f64 {
    let far = (-b.low).high(b.high).high(b.low).high(-b.high);
    // two steps between neighboring 32-bit numbers at most, as a distance has two ends
    1e-6 * b.size().len()
        + 1.2e-7 * (along.x.abs() * far.x + along.y.abs() * far.y + along.z.abs() * far.z)
}

/// A direction to look from, without perspective
///
/// All three are unit vectors at right angles, and `toward` points to the viewer
#[derive(Clone, Copy, Debug)]
pub(crate) struct Camera {
    pub right: V3,
    pub up: V3,
    pub toward: V3,
}

impl Camera {
    /// Looks from the direction `toward`, with z up. Straight views from above or below have y or -y
    /// up
    pub fn from(toward: V3) -> Self {
        let t = toward.unit();
        if t.x.abs() < 1e-9 && t.y.abs() < 1e-9 {
            let s = if t.z > 0.0 { 1.0 } else { -1.0 };
            return Self {
                right: X,
                up: v3(0.0, s, 0.0),
                toward: v3(0.0, 0.0, s),
            };
        }
        let right = v3(-t.y, t.x, 0.0).unit();
        Self {
            right,
            up: t.cross(right),
            toward: t,
        }
    }

    /// The point as seen: x to the right, y up and z toward the viewer
    #[inline]
    pub fn see(&self, p: V3) -> V3 {
        v3(p.dot(self.right), p.dot(self.up), p.dot(self.toward))
    }

    /// Whether both directions of the picture run along an axis, so that rulers make sense
    pub fn is_square(&self) -> bool {
        Axis::along(self.right).is_some() && Axis::along(self.up).is_some()
    }
}

/// A plane that opens parts up. Material on the side of `away` is gone, and the viewer looks at the
/// cut from there
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub(crate) through: V3,
    pub(crate) away: V3,
}

impl Cut {
    /// Cuts at this x and takes away what is beyond it, to be seen from the right
    pub fn x(place: f64) -> Self {
        Self {
            through: X * place,
            away: X,
        }
    }

    /// Cuts at this y and takes away what is before it, to be seen from the front
    pub fn y(place: f64) -> Self {
        Self {
            through: Y * place,
            away: v3(0.0, -1.0, 0.0),
        }
    }

    /// Cuts at this z and takes away what is above it, to be seen from the top
    pub fn z(place: f64) -> Self {
        Self {
            through: Z * place,
            away: Z,
        }
    }

    /// Cuts through a place and takes away the side that `away` points to. Fails if that has no
    /// length, or one that is no number
    pub fn plane(through: V3, away: V3) -> Result<Self, SheetError> {
        // the square of a very long one is no number any more
        if !through.is_finite() || !(1e-9..f64::INFINITY).contains(&away.len()) {
            return Err(SheetError::NoDirection);
        }
        Ok(Self {
            through,
            away: away.unit(),
        })
    }

    /// The same plane with the other side taken away
    #[must_use]
    pub fn flipped(self) -> Self {
        Self {
            away: -self.away,
            ..self
        }
    }

    /// A point of the plane
    pub fn through(&self) -> V3 {
        self.through
    }

    /// Which side is gone, as a unit vector
    pub fn away(&self) -> V3 {
        self.away
    }

    pub(crate) fn name(&self) -> String {
        match Axis::along(self.away) {
            Some(axis) => format!("{} = {}", axis.name(), short(axis.of(self.through))),
            None => format!("a slant through {}", place(self.through)),
        }
    }
}

/// A direction to look from that does not depend on a cut
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// From -y
    Front,
    /// From +y
    Back,
    /// From -x
    Left,
    /// From +x
    Right,
    /// From +z
    Top,
    /// From -z
    Bottom,
    /// From above, over the corner between the front and the right side
    Corner,
}

impl Side {
    /// The view of whole parts from here
    pub fn view(self) -> View {
        match self {
            Self::Front => View::Front,
            Self::Back => View::Back,
            Self::Left => View::Left,
            Self::Right => View::Right,
            Self::Top => View::Top,
            Self::Bottom => View::Bottom,
            Self::Corner => View::Corner,
        }
    }

    /// Whether the plane of a cut is a line from here, so that its face does not show
    pub fn is_edge_on(self, cut: Cut) -> bool {
        self.view().camera().toward.dot(cut.away).abs() < 1e-9
    }

    /// The same view of parts that are cut open. What stands between the viewer and the plane goes away, and
    /// where the plane is seen edge on, what lies past it on its axis
    pub fn section(self, cut: Cut) -> View {
        let is_right = if self.is_edge_on(cut) {
            cut.away.x + cut.away.y + cut.away.z > 0.0
        } else {
            self.view().camera().toward.dot(cut.away) > 0.0
        };
        View::Section(self, if is_right { cut } else { cut.flipped() })
    }
}

/// One picture on a sheet
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// From -y
    Front,
    /// From +y
    Back,
    /// From -x
    Left,
    /// From +x
    Right,
    /// From +z
    Top,
    /// From -z
    Bottom,
    /// From above, over the corner between the front and the right side
    Corner,
    /// From below, over the corner between the back and the left side
    Under,
    /// Straight at a cut
    Cut(Cut),
    /// At a cut from a corner
    Opened(Cut),
    /// Parts that are cut open, from a side that need not face the cut. [`Side::section`] makes it with the
    /// half gone that is in the way
    Section(Side, Cut),
}

/// How far the views over a corner look down, and how far they turn to the side, in degrees
const LEAN: f64 = 30.0;
const TURN: f64 = 35.0;

fn over_corner(x: f64, y: f64, z: f64) -> V3 {
    let level = cos(radians(LEAN));
    v3(
        x * sin(radians(TURN)) * level,
        y * cos(radians(TURN)) * level,
        z * sin(radians(LEAN)),
    )
}

impl View {
    pub(crate) fn camera(self) -> Camera {
        Camera::from(match self {
            Self::Front => -Y,
            Self::Back => Y,
            Self::Left => -X,
            Self::Right => X,
            Self::Top => Z,
            Self::Bottom => -Z,
            Self::Corner => over_corner(1.0, -1.0, 1.0),
            Self::Under => over_corner(-1.0, 1.0, -1.0),
            Self::Cut(c) => c.away,
            Self::Section(side, _) => return side.view().camera(),
            Self::Opened(c) => {
                // the usual corner if it looks at the cut, or else the one that does so best
                let mut best = over_corner(1.0, -1.0, 1.0);
                if best.dot(c.away) < 0.4 {
                    for z in [1.0, -1.0] {
                        for y in [-1.0, 1.0] {
                            for x in [1.0, -1.0] {
                                let other = over_corner(x, y, z);
                                if other.dot(c.away) > best.dot(c.away) + 1e-9 {
                                    best = other;
                                }
                            }
                        }
                    }
                }
                best
            }
        })
    }

    pub(crate) fn cut(self) -> Option<Cut> {
        match self {
            Self::Cut(c) | Self::Opened(c) | Self::Section(_, c) => Some(c),
            _ => None,
        }
    }

    /// The name of the view, and where it looks from
    pub(crate) fn title(self) -> (&'static str, String) {
        let (name, from) = match self {
            Self::Front => ("FRONT", "from -y"),
            Self::Back => ("BACK", "from +y"),
            Self::Left => ("LEFT", "from -x"),
            Self::Right => ("RIGHT", "from +x"),
            Self::Top => ("TOP", "from +z"),
            Self::Bottom => ("BOTTOM", "from -z"),
            Self::Corner => ("CORNER", "from above, front right"),
            Self::Under => ("UNDER", "from below, back left"),
            Self::Cut(c) => return ("CUT", format!("at {}", c.name())),
            Self::Opened(c) => return ("CUT OPEN", format!("at {}", c.name())),
            Self::Section(side, c) => {
                let (name, from) = side.view().title();
                return (name, format!("cut at {}, {from}", c.name()));
            }
        };
        (name, from.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Side; 7] = [
        Side::Front,
        Side::Back,
        Side::Left,
        Side::Right,
        Side::Top,
        Side::Bottom,
        Side::Corner,
    ];

    #[test]
    fn a_section_takes_away_what_stands_before_the_viewer() {
        for side in ALL {
            for cut in [Cut::x(3.0), Cut::y(3.0), Cut::z(3.0)] {
                let view = side.section(cut);
                let left = view.cut().unwrap().away;
                assert!(view.camera().toward.dot(left) > -1e-9, "{view:?}");
                // which side a caller names makes no difference
                assert_eq!(view, side.section(cut.flipped()), "{view:?}");
            }
        }
        // edge on it is what lies past the plane
        let away = |view: View| view.cut().unwrap().away;
        assert_eq!(away(Side::Front.section(Cut::z(5.0))), Z);
        assert_eq!(away(Side::Top.section(Cut::y(5.0))), Y);
    }

    #[test]
    fn a_section_says_where_it_is_cut_and_from_where_it_is_seen() {
        let (name, from) = Side::Front.section(Cut::z(5.0)).title();
        assert_eq!((name, from.as_str()), ("FRONT", "cut at z = 5, from -y"));
    }
}
