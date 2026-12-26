//! Finds places for round pins, and makes the pins and their holes

use std::collections::HashMap;
use std::f64::consts::PI;

use feruscad_kernel::{
    self as kernel, Affine2, AtLeast, AtMost, Bounds2, Direction, Loop, Profile, RoundOptions,
    Section, ShapeError, Tolerance, V2, V3, cylinder, loft, triangle_gap2, v2, v3,
};
use feruscad_units::Length;

use crate::fault::{FaultCode, Result};
use crate::joint::Pins;
use crate::printer::{Fit, Gap, Printer};
use crate::require::{GAP_WITHIN, GapLimits};
use crate::text::tidy;

use super::touch::{Circle, Touch};
use super::{Between, Cutter, Fence, LAP, ON_PLANE};

/// How far a hole goes on behind its pin, for glue and dust. A wider gap than this one is there too
const END: f64 = 0.5;

/// Pins in numbers, for the gaps of a printer
pub(super) struct PinTool {
    radius: f64,
    /// Between a pin and its hole, with all allowances
    gap: f64,
    depth: f64,
    wall: f64,
    count: usize,
    fixed: bool,
    /// What the gap was asked as
    pub(super) wanted: Gap,
    pub(super) upright_holes: bool,
}

/// Whether pins with this gap in the model go in with force, and may touch their holes
fn presses(wanted: Gap, gap: f64) -> bool {
    wanted == Gap::Fit(Fit::Press) && tidy(gap - GAP_WITHIN) <= 0.0
}

/// A hole through the cut, with its axis at this place
pub(super) struct Pin {
    pub(super) at: V2,
    pub(super) between: Between,
}

impl PinTool {
    pub(super) fn new(p: &Pins, cutter: &Cutter, printer: &Printer, bias: Length) -> Result<Self> {
        let allowance = if p.upright_holes {
            printer.hole(Length::ZERO).in_mm() / 2.0
        } else {
            0.0
        };
        let gap = printer.gap_with(p.gap, bias).in_mm() + allowance;
        let diameter = p.diameter.in_mm();
        if gap.abs() >= diameter / 4.0 {
            let reason = format!(
                "the gap of {} does not go with the pins of seam {}",
                Length::mm(gap),
                cutter.number
            );
            return Err(cutter.refused(FaultCode::BadOptions, reason));
        }
        if !presses(p.gap, gap) {
            GapLimits::for_gap(printer, p.gap, bias, allowance, GAP_WITHIN)
                .map_err(|e| cutter.no_gap(&e))?;
        }
        Ok(Self {
            radius: diameter / 2.0,
            gap,
            depth: p.depth.in_mm(),
            wall: p.wall.in_mm(),
            count: p.count,
            fixed: p.fixed,
            wanted: p.gap,
            upright_holes: p.upright_holes,
        })
    }

    /// Whether the pins are part of the piece behind the plane
    pub(super) fn is_fixed(&self) -> bool {
        self.fixed
    }

    /// Whether the fit is one with force. A press fit in a hole that prints much smaller is a gap in
    /// the model, and is measured as one
    pub(super) fn presses(&self) -> bool {
        presses(self.wanted, self.gap)
    }

    /// Whether a fixed press pin needs to pull the cut faces apart so touching faces (`0 mm`)
    /// cannot satisfy `[least, most]` vacuously. Deeper overlaps stay unpulled so short pins keep
    /// their full cylindrical shaft in the hole
    pub(super) fn pulls_press(&self) -> bool {
        tidy(self.gap + GAP_WITHIN) >= 0.0
    }

    pub(super) fn depth(&self) -> f64 {
        self.depth
    }

    /// How far the holes reach away from the plane
    pub(super) fn reach(&self) -> f64 {
        self.depth + END.max(self.gap)
    }

    /// A pin prints upright, on the chamfered end of a round
    pub(super) fn least_contact(&self) -> f64 {
        PI * self.radius * self.radius / 2.0
    }

    /// The hole through both pieces
    pub(super) fn hole(&self, at: V2) -> std::result::Result<kernel::Solid, ShapeError> {
        round(self.radius + self.gap, 2.0 * self.reach(), at)
    }

    /// A pin of its own, which reaches into both pieces
    pub(super) fn loose_pin(&self, at: V2) -> std::result::Result<kernel::Solid, ShapeError> {
        let edge = self.edge();
        self.shape(
            at,
            &[
                (self.radius - edge, -self.depth),
                (self.radius, edge - self.depth),
            ],
        )
    }

    /// A pin that grows out of the piece behind the plane
    pub(super) fn fixed_pin(&self, at: V2) -> std::result::Result<kernel::Solid, ShapeError> {
        self.shape(at, &[(self.radius, -LAP)])
    }

    /// The chamfer at the end of a pin
    fn edge(&self) -> f64 {
        (self.radius * 0.2).min(0.5)
    }

    /// A pin along z with a small chamfer at its upper end. `low` has the stops below that
    fn shape(&self, at: V2, low: &[(f64, f64)]) -> std::result::Result<kernel::Solid, ShapeError> {
        let edge = self.edge();
        let high = [
            (self.radius, self.depth - edge),
            (self.radius - edge, self.depth),
        ];
        let sections = low
            .iter()
            .chain(&high)
            .map(|&(radius, z)| {
                let circle = Loop::circle(radius)?.moved(Affine2::shift(at.x, at.y))?;
                Ok(Section::at_height(Profile::new(circle)?, z))
            })
            .collect::<std::result::Result<Vec<_>, ShapeError>>()?;
        loft(&sections, Tolerance::default())
    }

    /// The empty space around one pin when it is in its hole
    pub(super) fn space(&self) -> std::result::Result<f64, ShapeError> {
        let origin = V2::default();
        Ok(if self.fixed {
            // the pin begins inside of its own piece, and that much of it fills no hole
            round(self.radius + self.gap, self.reach(), origin)?.volume()
                - self.fixed_pin(origin)?.volume()
                + round(self.radius, LAP, origin)?.volume()
        } else {
            self.hole(origin)?.volume() - self.loose_pin(origin)?.volume()
        })
    }

    /// Finds the places where two pieces touch
    pub(super) fn places(
        &self,
        cutter: &Cutter,
        touch: &Touch,
        front: &kernel::Solid,
        back: &kernel::Solid,
        fences: &[Fence],
    ) -> Result<Vec<Pin>> {
        let hole = self.radius + self.gap.max(0.0);
        let need = hole + self.wall;
        let reach = self.reach();
        let room = Room {
            touch,
            reach,
            front: near_plane(front, reach + need),
            back: near_plane(back, reach + need),
            fences,
        };
        let circles = touch.circles();
        let mut good: Vec<V2> = Vec::new();
        let mut best = (touch.edges()[0][0], 0.0f64);
        let mut chosen: Vec<V2> = Vec::new();
        // places nearer to the edge only count when the middle of the material has too few
        for share in [1.0, 0.5, 0.0] {
            for (start, flat) in thinned(&middles(&circles, need, share), need / 2.0) {
                let (at, wide) = room.climb(start, flat, need);
                if wide > best.1 {
                    best = (at, wide);
                }
                if wide >= need - 1e-9 {
                    good.push(at);
                }
            }
            chosen = spread(&good, self.count, 2.0 * hole + self.wall);
            if chosen.len() == self.count {
                break;
            }
        }
        if chosen.len() < self.count {
            let diameter = Length::mm(2.0 * self.radius);
            // rounded apart, so that they never look the same
            let room = Length::mm(AtMost(best.1.max(0.0)).number());
            let need = Length::mm(AtLeast(need).number());
            let found = if good.is_empty() {
                format!(
                    "the widest place there has {} around the middle of a pin, and a pin of \
                     {diameter} with a wall of {} needs {}",
                    room,
                    Length::mm(self.wall),
                    need
                )
            } else {
                format!(
                    "there is room for {} of {} pins of {diameter}",
                    chosen.len(),
                    self.count
                )
            };
            let reason = format!(
                "seam {} cuts through material that is too thin for its pins: {found}",
                cutter.number
            );
            let mut fault = cutter
                .refused(FaultCode::NoRoom, reason)
                .at(cutter.place(v3(best.0.x, best.0.y, 0.0)))
                .hint("move the seam, or use smaller or fewer pins");
            if good.is_empty() {
                fault = fault.measured(room, need);
            }
            return Err(fault);
        }
        let between = Between {
            front: touch.front.cell,
            back: touch.back.cell,
        };
        Ok(chosen.into_iter().map(|at| Pin { at, between }).collect())
    }
}

/// A round bar along z, with its middle on the plane
fn round(radius: f64, height: f64, at: V2) -> std::result::Result<kernel::Solid, ShapeError> {
    let options = RoundOptions {
        at: v3(at.x, at.y, 0.0),
        axis: Direction::Z,
        centered: true,
        tolerance: Tolerance::default(),
    };
    cylinder(radius, height, options)
}

/// A triangle, and the box around it as seen along the pins
#[derive(Clone)]
pub(super) struct Wall {
    pub(super) corners: [V3; 3],
    pub(super) around: Bounds2,
}

impl Wall {
    /// Nothing of the triangle is closer to a line along the pins than this, squared
    fn least2(&self, at: V2) -> f64 {
        let (from, to) = (self.around.low(), self.around.high());
        let x = (from.x - at.x).max(at.x - to.x).max(0.0);
        let y = (from.y - at.y).max(at.y - to.y).max(0.0);
        x * x + y * y
    }
}

/// The triangles of a cell that a joint of this length can come close to, without the face on the
/// plane
pub(super) fn near_plane(s: &kernel::Solid, within: f64) -> Vec<Wall> {
    let points = s.points();
    s.triangles()
        .map(|t| t.sides().map(|side| points[s.corners()[side]]))
        .filter(|q| {
            let low = q[0].z.min(q[1].z).min(q[2].z);
            let high = q[0].z.max(q[1].z).max(q[2].z);
            let is_near = low <= within && high >= -within;
            is_near && (low <= -ON_PLANE || high >= ON_PLANE)
        })
        .map(|corners| {
            let [a, b, c] = corners.map(|p| v2(p.x, p.y));
            Wall {
                corners,
                around: Bounds2::around(a).with(b).with(c),
            }
        })
        .collect()
}

/// What limits a pin where two pieces touch
struct Room<'a> {
    touch: &'a Touch,
    reach: f64,
    front: Vec<Wall>,
    back: Vec<Wall>,
    fences: &'a [Fence],
}

impl Room<'_> {
    /// How far the axis of a hole is from the surface of both pieces and from the other seams
    fn around_axis(&self, at: V2) -> f64 {
        let middle = v3(at.x, at.y, 0.0);
        let (up, down) = (v3(at.x, at.y, self.reach), v3(at.x, at.y, -self.reach));
        let mut best = f64::INFINITY;
        for (walls, end) in [(&self.front, up), (&self.back, down)] {
            for w in walls {
                if w.least2(at) < best {
                    best = best.min(triangle_gap2([middle, end, end], w.corners));
                }
            }
        }
        self.fences.iter().fold(best.sqrt(), |room, f| {
            let a = (up - f.at).dot(f.normal);
            let b = (down - f.at).dot(f.normal);
            let own = if a * b <= 0.0 {
                0.0
            } else {
                a.abs().min(b.abs()) - f.width
            };
            room.min(own)
        })
    }

    /// Moves a place to one with more room beside it, since walls that lean leave more room there.
    /// `flat` is the room on the plane
    fn climb(&self, start: V2, flat: f64, need: f64) -> (V2, f64) {
        let mut at = start;
        let mut room = flat.min(self.around_axis(at));
        let mut step = need / 2.0;
        while flat >= need && room < need && step > 0.1 {
            let mut next = (at, room);
            for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let p = at + v2(x, y) * step;
                if !self.touch.holds(p) {
                    continue;
                }
                let there = self.touch.edge_gap(p).min(self.around_axis(p));
                if there > next.1 {
                    next = (p, there);
                }
            }
            if next.1 > room {
                (at, room) = next;
            } else {
                step /= 2.0;
            }
        }
        (at, room)
    }
}

/// Places for the middle of a pin with their distance to the edge, one in each circle where a pin
/// fits
///
/// With `share` 1 they are the middles of the circles, which have the most room. A round bar has
/// only one of those. With 0 they are as close to the edge as a pin may be, and `need` is the
/// distance that it needs
fn middles(circles: &[Circle], need: f64, share: f64) -> Vec<(V2, f64)> {
    let place = |c: &Circle| {
        let far = if c.radius > need {
            need + (c.radius - need) * share
        } else {
            c.radius
        };
        (c.edge + c.inward * far, far)
    };
    circles.iter().map(place).collect()
}

/// The widest place of each square of this size, since looking at all of them takes long and finds
/// no more room
fn thinned(middles: &[(V2, f64)], size: f64) -> Vec<(V2, f64)> {
    let mut out: Vec<(V2, f64)> = Vec::new();
    let mut seen: HashMap<[i64; 2], usize> = HashMap::new();
    for &(at, flat) in middles {
        let square = [at.x, at.y].map(|x| (x / size).floor() as i64);
        let i = *seen.entry(square).or_insert(out.len());
        match out.get_mut(i) {
            // a hair more is rounding, and must not change the choice
            Some(known) if flat > known.1 + 1e-6 => *known = (at, flat),
            Some(_) => {}
            None => out.push((at, flat)),
        }
    }
    out
}

/// Up to `count` places far from each other, and at least `apart`
fn spread(places: &[V2], count: usize, apart: f64) -> Vec<V2> {
    let Some(&first) = places.first() else {
        return Vec::new();
    };
    let share = 1.0 / places.len() as f64;
    let middle = places.iter().fold(V2::default(), |sum, &p| sum + p * share);
    let mut out: Vec<V2> = Vec::new();
    while out.len() < count {
        // one pin alone goes to the middle, and several start at the place farthest from it
        let mut best = (first, f64::NEG_INFINITY);
        for &p in places {
            let far = if !out.is_empty() {
                let gaps = out.iter().map(|&q| p.distance_to(q));
                gaps.fold(f64::INFINITY, f64::min)
            } else if count == 1 {
                -p.distance_to(middle)
            } else {
                p.distance_to(middle)
            };
            // a hair more is rounding, and must not change the choice
            if far > best.1 + 1e-6 {
                best = (p, far);
            }
        }
        if !out.is_empty() && best.1 < apart {
            break;
        }
        out.push(best.0);
    }
    out
}
