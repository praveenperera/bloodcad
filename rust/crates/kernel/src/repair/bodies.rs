//! What a repair does with closed surfaces: it drops specks, turns them outward and joins bodies

use crate::bounds::Bounds;
use crate::gap::Meeting;
use crate::ids::{Side, Table, Triangle};
use crate::solid::{Shell, Solid, Weaving};
use crate::tolerance::SPECK;

use super::bench::Origin;
use super::error::{RepairError, RepairErrorKind};
use super::report::{DroppedPiece, RepairReport};

/// The solid that comes out of a repair, with where its triangles come from
pub(super) struct Closed {
    pub(super) solid: Solid,
    pub(super) origin: Table<Triangle, Origin>,
}

/// What one closed surface goes around
#[derive(Clone, Copy)]
struct ShellSize {
    volume: f64,
    area: f64,
    triangles: usize,
    bounds: Bounds,
}

impl Closed {
    /// Leaves out surfaces that enclose next to nothing
    pub(super) fn without_specks(
        self,
        least: f64,
        report: &mut RepairReport,
    ) -> Result<Self, RepairError> {
        let Self { solid: s, origin } = self;
        let shells = s.shells();
        let none = ShellSize {
            volume: 0.0,
            area: 0.0,
            triangles: 0,
            bounds: Bounds::NONE,
        };
        let mut size: Table<Shell, ShellSize> = Table::filled(shells.count, none);
        let o = s.near();
        for (t, &i) in shells.of.numbered() {
            let (corners, n) = (s.triangle(t), s.normal(t));
            let mine = &mut size[i];
            mine.volume += (corners[0] - o).dot(n) / 6.0;
            mine.area += n.len() / 2.0;
            mine.triangles += 1;
            mine.bounds = mine.bounds.join(Bounds::of(&corners));
        }
        let gone = size.map(|x| x.volume.abs() < least || x.volume.abs() <= SPECK * x.area);
        if gone.iter().all(|&g| g) {
            return Err(RepairErrorKind::Nothing.at(o));
        }
        if !gone.iter().any(|&g| g) {
            return Ok(Self { solid: s, origin });
        }
        for i in gone.marked() {
            report.dropped.push(DroppedPiece {
                center: size[i].bounds.center(),
                // one that faces inward takes as much away
                volume: size[i].volume.abs(),
                triangles: size[i].triangles,
            });
        }
        let gone = shells.of.map(|&i| gone[i]);
        Ok(Self {
            origin: origin
                .numbered()
                .filter(|&(t, _)| !gone[t])
                .map(|(_, &o)| o)
                .collect(),
            solid: s.without(&gone),
        })
    }

    /// Turns over surfaces that face inward without lining a cavity, each with all that lies inside of
    /// it. So a body that is inside out keeps its cavities
    ///
    /// Two bodies can run into each other, and then a cavity of one may lie in the other too, or stick
    /// out of it. A surface that passes through another one is not inside of it, so only the body
    /// that holds a cavity as a whole says which way that faces. An inward one that is held by none and
    /// lies mostly in what it passes through is the cavity of a broken body, or a body that is inside
    /// out: nothing tells, so it is refused
    pub(super) fn faced_outward(self) -> Result<Self, RepairError> {
        let Self { solid: s, origin } = self;
        let shells = s.shells();
        let mut volume: Table<Shell, f64> = Table::filled(shells.count, 0.0);
        let o = s.near();
        for (t, &i) in shells.of.numbered() {
            volume[i] += (s.triangle(t)[0] - o).dot(s.normal(t));
        }
        if volume.iter().all(|&v| v >= 0.0) {
            return Ok(Self { solid: s, origin });
        }
        let parts = s.split_shells(&shells);
        let sizes = parts.map(|p| (p.bounds(), p.tree(0.0)));
        let crossings = s.crossing_shells(&shells);
        let crossing = |k: Shell, i: Shell| crossings.get(&[k.min(i), k.max(i)]).copied();
        let goes_around = |k: Shell, i: Shell| parts[k].turns_around(&sizes[k].1, &parts[i]) != 0;
        let is_around = |k: Shell, i: Shell| {
            k != i && sizes[k].0.holds(sizes[i].0) && crossing(k, i).is_none() && goes_around(k, i)
        };
        let around: Table<Shell, Vec<Shell>> = parts
            .ids()
            .map(|i| parts.ids().filter(|&k| is_around(k, i)).collect())
            .collect();
        // from the outside in
        let mut order: Vec<(usize, Shell)> = around.numbered().map(|(i, a)| (a.len(), i)).collect();
        order.sort_unstable();
        let mut flip: Table<Shell, bool> = Table::filled(shells.count, false);
        for (_, i) in order {
            let is_outward = |k: Shell, flip: &Table<Shell, bool>| (volume[k] > 0.0) != flip[k];
            if is_outward(i, &flip) {
                continue;
            }
            // each surface that faces outward leads into material, and each other one out of it
            let (into, out): (Vec<Shell>, Vec<Shell>) =
                around[i].iter().partition(|&&k| is_outward(k, &flip));
            if into.len() > out.len() {
                continue;
            }
            let sticks_out = parts
                .ids()
                .find_map(|k| crossing(k, i).filter(|_| goes_around(k, i)));
            if let Some(place) = sticks_out {
                return Err(RepairErrorKind::CrossesItself.at(place));
            }
            for k in parts.ids() {
                if k == i || around[k].contains(&i) {
                    flip[k] = !flip[k];
                }
            }
        }
        if !flip.iter().any(|&f| f) {
            return Ok(Self { solid: s, origin });
        }
        let is_over = shells.of.map(|&i| flip[i]);
        let turned = origin.numbered().map(|(t, o)| o.turned_by(is_over[t]));
        Ok(Self {
            origin: turned.collect(),
            solid: s.turned_over(&is_over),
        })
    }
}

impl Solid {
    /// Turns over the marked triangles, which have to be whole surfaces
    fn turned_over(&self, is_over: &Table<Triangle, bool>) -> Self {
        // side `k` of a triangle that is turned over is the one that was at 2 - k
        let new_place = |h: Side| {
            let t = h.triangle();
            if is_over[t] { t.side(2 - h.place()) } else { h }
        };
        let weaving = Weaving {
            // turned over, side 0 still starts at corner 0 and runs to what was corner 2
            corners: self
                .corners()
                .ids()
                .map(|h| {
                    let t = h.triangle();
                    let k = if is_over[t] {
                        (3 - h.place()) % 3
                    } else {
                        h.place()
                    };
                    self.corners()[t.side(k)]
                })
                .collect(),
            pair: self
                .pair()
                .ids()
                .map(|h| new_place(self.pair()[new_place(h)]))
                .collect(),
        };
        Self::from_sides(self.points(), weaving, None)
    }

    /// Joins bodies that share volume. Bodies that are clear of each other or only touch stay as they
    /// are
    pub(super) fn with_bodies_joined(self, report: &mut RepairReport) -> Result<Self, RepairError> {
        let bodies = self.bodies();
        if bodies.len() == 1 {
            return Ok(self);
        }
        // bodies that hang together through overlaps have the same group, which is the lowest number
        // among them
        let mut group: Vec<usize> = (0..bodies.len()).collect();
        let boxes: Vec<Bounds> = bodies.iter().map(Self::bounds).collect();
        for i in 0..bodies.len() {
            for j in i + 1..bodies.len() {
                let is_overlap =
                    || matches!(bodies[i].meeting(&bodies[j]), Meeting::Overlaps { .. });
                if group[i] == group[j] || !boxes[i].touches(boxes[j]) || !is_overlap() {
                    continue;
                }
                let (low, high) = (group[i].min(group[j]), group[i].max(group[j]));
                for g in group.iter_mut().filter(|g| **g == high) {
                    *g = low;
                }
            }
        }
        if group.iter().enumerate().all(|(i, &g)| i == g) {
            return Ok(self);
        }
        let mut parts: Vec<Self> = Vec::new();
        for first in 0..bodies.len() {
            let members: Vec<usize> = (0..bodies.len()).filter(|&i| group[i] == first).collect();
            let Some((_, others)) = members.split_first() else {
                continue;
            };
            let mut one = bodies[first].clone();
            if !others.is_empty() {
                // a Boolean cannot mend a body that is broken itself
                for &i in &members {
                    if let Some(place) = bodies[i].self_crossing() {
                        return Err(RepairErrorKind::CrossesItself.at(place));
                    }
                }
                for &i in others {
                    one = one
                        .union(&bodies[i])
                        .map_err(|e| RepairError::of_boolean(e, boxes[i].center()))?;
                }
                report.joined += members.len().saturating_sub(one.bodies().len());
            }
            // the groups are clear of each other or only touch, so their surfaces stand side by side
            parts.push(one);
        }
        Ok(Self::gathered(&parts))
    }
}
