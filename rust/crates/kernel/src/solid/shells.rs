//! The separate surfaces of a solid, and whether each faces the right way

use std::f64::consts::PI;

use super::Solid;
use crate::bounds::Bounds;
use crate::ids::{Id, Side, Table, Triangle, id};
use crate::mesh::{six_volumes, volume_inside};
use crate::tolerance::{JOIN, LEVEL};
use crate::trig::atan2;
use crate::vector::V3;

id! {
    /// A connected surface of a solid. The outside and each cavity are separate ones
    Shell
}

/// The connected surface of each triangle
#[derive(Clone, Debug)]
pub(crate) struct Shells {
    pub(crate) of: Table<Triangle, Shell>,
    pub(crate) count: usize,
}

/// The triangle at the end of the way down from `t`. Shortens the way for the next time
fn lowest(lower: &mut Table<Triangle, Triangle>, t: Triangle) -> Triangle {
    let mut k = t;
    while lower[k] != k {
        lower[k] = lower[lower[k]];
        k = lower[k];
    }
    k
}

/// The connected surfaces, from the pairs of edges
pub(crate) fn shells_of(pair: &Table<Side, Side>) -> Shells {
    // every triangle leads to one with a lower number in its surface, and the lowest one to itself.
    // Going over the sides in order stays close in memory, where a walk from neighbor to neighbor
    // jumps
    let mut lower: Table<Triangle, Triangle> = (0..pair.len() / 3).map(Triangle::new).collect();
    for t in (0..pair.len() / 3).map(Triangle::new) {
        let mut own = t;
        for other in t.sides().map(|h| pair[h].triangle()) {
            if other < t {
                let far = lowest(&mut lower, other);
                lower[own.max(far)] = own.min(far);
                own = own.min(far);
            }
        }
    }
    let mut of: Table<Triangle, Shell> = Table::with_capacity(lower.len());
    let mut count = 0;
    for (t, &down) in lower.numbered() {
        let shell = if down == t {
            count += 1;
            Shell::new(count - 1)
        } else {
            // the way down only leads to triangles that have their surface already
            of[down]
        };
        of.push(shell);
    }
    Shells { of, count }
}

/// How much of the view from `p` a triangle fills, of 4 pi in all. Negative from behind (Van
/// Oosterom and Strackee 1983)
pub(crate) fn solid_angle(t: [V3; 3], p: V3) -> f64 {
    let [a, b, c] = t.map(|q| q - p);
    let (x, y, z) = (a.len(), b.len(), c.len());
    2.0 * atan2(
        a.dot(b.cross(c)),
        x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y,
    )
}

/// The triangles of each surface of a solid, and the box around them
pub(crate) struct ShellBoxes {
    members: Table<Shell, Vec<Triangle>>,
    boxes: Table<Shell, Bounds>,
}

/// A closed surface of a solid: the outside of a body, or the wall of a sealed hollow
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedSurface {
    /// What it goes around in mm³, below zero for a hollow
    pub volume: f64,
    /// The box around it
    pub bounds: Bounds,
}

impl Solid {
    /// The connected surfaces
    pub(crate) fn shells(&self) -> Shells {
        shells_of(self.pair())
    }

    /// Number of separate closed surfaces. A sealed cavity counts as one
    pub fn shell_count(&self) -> usize {
        self.shells().count
    }

    /// Every closed surface, at least one
    pub fn closed_surfaces(&self) -> Vec<ClosedSurface> {
        let all = self.shell_boxes(&self.shells());
        let own = all.members.iter().zip(all.boxes.iter());
        own.map(|(own, &bounds)| {
            let triangles = own.iter().map(|&t| self.triangle(t));
            ClosedSurface {
                volume: volume_inside(triangles, self.triangle(own[0])[0]),
                bounds,
            }
        })
        .collect()
    }

    /// Whether each surface lies in the open and faces outward, or lies in material and faces
    /// inward
    ///
    /// The volume of all surfaces together cannot tell, as a large one hides a small one that is
    /// wrong
    pub(crate) fn has_outside_out(&self) -> bool {
        let shells = self.shells();
        if shells.count == 1 {
            return self.volume() > 0.0;
        }
        let all = self.shell_boxes(&shells);
        all.boxes.ids().all(|i| self.is_right_way(&all, i))
    }

    pub(crate) fn shell_boxes(&self, shells: &Shells) -> ShellBoxes {
        let mut members: Table<Shell, Vec<Triangle>> = Table::filled(shells.count, Vec::new());
        for (t, &shell) in shells.of.numbered() {
            members[shell].push(t);
        }
        let boxes = members.map(|m| {
            m.iter()
                .fold(Bounds::NONE, |b, &t| b.join(Bounds::of(&self.triangle(t))))
        });
        ShellBoxes { members, boxes }
    }

    /// Whether surface `i` lies in the open and faces outward, or lies in material and faces inward
    pub(crate) fn is_right_way(&self, all: &ShellBoxes, i: Shell) -> bool {
        let own = &all.members[i];
        let six = six_volumes(
            own.iter().map(|&t| self.triangle(t)),
            self.triangle(own[0])[0],
        );
        if six == 0.0 {
            return false;
        }
        let wanted = if six > 0.0 { 0.0 } else { 1.0 };
        // where surfaces touch, a spot can land on the wrong side. A surface that faces the wrong
        // way is wrong everywhere, so one spot that agrees is enough
        let tries = own.len().min(64);
        (0..tries).any(|k| {
            let t = own[k * own.len() / tries];
            let [a, b, c] = self.triangle(t);
            // just below the surface, as nothing can be said about a spot that lies on another one.
            // A very thin wall has room only for the smaller step
            [LEVEL, JOIN].iter().any(|&depth| {
                let spot = (a + b + c) * (1.0 / 3.0) - self.normal(t).unit() * depth;
                let mut around = 0.0;
                for (j, room) in all.boxes.numbered() {
                    if j != i && room.touches(Bounds::point(spot)) {
                        let sum = all.members[j]
                            .iter()
                            .fold(0.0, |sum, &f| sum + solid_angle(self.triangle(f), spot));
                        around += (sum / (4.0 * PI)).round();
                    }
                }
                around == wanted
            })
        })
    }
}
