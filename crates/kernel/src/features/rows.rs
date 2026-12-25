//! Holes and shafts with all their widths, one behind the other on one axis

use std::collections::HashSet;
use std::f64::consts::PI;

use crate::ids::{Table, id};
use crate::inspect_error::{InspectError, InspectErrorKind::Foreign};
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::topology::{FaceId, Topology};
use crate::trig::tan;
use crate::vector::V3;

use super::rims::{Arc, End, Reach, turned};
use super::walls::RoundWall;
use super::{Feature, FeatureKind, Find, NEAR, Search, WHOLE};
use crate::order::by_size;

/// Less of a circle than this is an arc in a wall, and not half of a hole that somebody cut through
const HALF_HOLE: f64 = 160.0;

/// Half of a pin is the round end of a plate. More of it is a shaft, also with a flat on either side
const HALF_PIN: f64 = 185.0;

/// A piece of a hole or a shaft that has one width, or a cone from one width to another
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundStep {
    /// The radius where it starts
    pub from: f64,
    /// The radius where it ends, which is the same one except on a cone
    pub to: f64,
    /// How long it is along the axis
    pub length: f64,
}

/// How a row of steps ends
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowEnd {
    /// At a right angle to the axis
    Level,
    /// On a slope. The row counts up to where the axis meets it
    Sloped,
    /// Somewhere else at each side, as where a hole runs into a round pin. The row counts as far as
    /// any side of it goes
    Uneven,
}

/// How long a slot is, and which way
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowLong {
    /// The whole length with both round ends
    pub length: f64,
    /// The way along it
    pub along: Direction,
}

/// A hole or a shaft with all its widths, one behind the other on one axis
///
/// `features` has a feature for each width, since each can be moved and resized on its own. This is
/// what they are together
#[derive(Clone, Debug, PartialEq)]
pub struct RoundRow {
    /// Where the axis meets the first end, which is the mouth of a hole or the free end of a shaft
    pub at: V3,
    /// The way from there to the other end
    pub axis: Direction,
    /// Whether it is a hole
    pub hollow: bool,
    /// The widths in the order of the way along the axis. At least one
    pub steps: Vec<RoundStep>,
    /// How it ends at the start and at the end
    pub ends: [RowEnd; 2],
    /// How much of the circle has a wall somewhere along its step, in degrees and for the step with
    /// the least. A flat that ends before the step does takes nothing off
    pub around: f64,
    /// The way out of a hole that is open along its side with all its steps, such as half of a
    /// screw hole at the edge of a plate. The round side of a pocket has none, since there are walls
    /// all around
    pub open: Option<Direction>,
    /// The radius of a round core that stands in a hole from one end to the other. The hole is a
    /// ring groove then
    pub core: Option<f64>,
    /// The length of a slot, which has flat walls between its round ends
    pub long: Option<RowLong>,
    /// The numbers of the features in it, in the order of the steps
    pub features: Vec<usize>,
}

impl RoundRow {
    /// The whole length of all steps
    pub fn length(&self) -> f64 {
        self.steps.iter().fold(0.0, |sum, s| sum + s.length)
    }

    /// The same row told from its other end
    #[must_use]
    pub fn turned(mut self) -> Self {
        self.at = self.at + self.axis.vector() * self.length();
        self.axis = self.axis.reversed();
        for s in &mut self.steps {
            (s.from, s.to) = (s.to, s.from);
        }
        self.steps.reverse();
        self.ends.reverse();
        self.features.reverse();
        self
    }

    /// The radius at a place along the axis, counted from `at`
    pub fn radius_at(&self, along: f64) -> f64 {
        let mut start = 0.0;
        for s in &self.steps {
            if along <= start + s.length {
                let part = ((along - start) / s.length).clamp(0.0, 1.0);
                return s.from + (s.to - s.from) * part;
            }
            start += s.length;
        }
        self.steps.last().map_or(0.0, |s| s.to)
    }
}

/// A flat face along a shaft, such as the one on the shaft of a motor, which a hub has to follow
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftFlat {
    /// How far it is from the axis
    pub off: f64,
    /// The way that it looks
    pub toward: Direction,
    /// Where it starts along the axis, from the `at` of the row
    pub from: f64,
    /// Where it ends
    pub to: f64,
    /// How wide it is across the shaft
    pub width: f64,
    /// Whether it reaches from one round side to the other. Without that it is the bottom of a
    /// groove for a key, or a step
    pub whole: bool,
}

impl ShaftFlat {
    /// Whether two flats are equally far from the axis and at the same place along it, whichever way
    /// they look
    pub fn is_like(&self, b: &Self) -> bool {
        (self.off - b.off).abs() < NEAR
            && (self.from - b.from).abs() < NEAR
            && (self.to - b.to).abs() < NEAR
    }

    /// Whether they look the same way too
    fn is_beside(&self, b: &Self) -> bool {
        (self.toward.vector() - b.toward.vector()).len() < 1e-5 && self.is_like(b)
    }
}

id! {
    /// A row while the features are put in order
    RowId
}

/// All holes and shafts of a solid
pub(super) struct Rows {
    pub(super) all: Table<RowId, RoundRow>,
    /// The row that each face is in
    pub(super) homes: Table<FaceId, Option<RowId>>,
}

/// Two walls have one direction when it differs by less than this in radians, or moves the end of the
/// shorter one by less than this in mm
const LEAN: f64 = 1e-4;

/// One round wall on the way to a row
#[derive(Clone, Debug)]
struct RowPiece {
    /// From its point at the level of the origin
    axis: Axis,
    hollow: bool,
    /// Where it lies along the axis
    reach: Reach,
    /// The radius at its lower end
    start: f64,
    /// The radius at its upper end
    end: f64,
    around: f64,
    faces: Vec<FaceId>,
}

impl RowPiece {
    fn is_straight(&self) -> bool {
        self.start == self.end
    }

    /// Whether a piece starts where this one ends, on the same axis and the same side
    fn leads_to(&self, next: &Self) -> bool {
        let gap = next.axis.at(next.reach.low) - self.axis.at(self.reach.high);
        self.hollow == next.hollow
            && gap.dot(self.axis.direction.vector()).abs() <= NEAR
            && self.shares_axis(next)
    }

    /// Whether both have one axis, as seen where the other one starts
    ///
    /// The axis of a wall from a file leans a little, and the more the shorter the wall is. That is
    /// nothing at the wall, and much at the origin when the part is far from it
    fn shares_axis(&self, next: &Self) -> bool {
        let way = self.axis.direction.vector();
        let gap = next.axis.at(next.reach.low) - self.axis.through;
        let lean = way.cross(next.axis.direction.vector()).len();
        let long = |p: &Self| p.reach.high - p.reach.low;
        gap.cross(way).len() <= NEAR && lean * long(self).min(long(next)).min(1.0) <= LEAN
    }

    /// Where it lies along the axis of the row that it is in
    ///
    /// In a part from a file its own axis leans a little against that one, so that both count from
    /// other places
    fn reach_on(&self, axis: Axis) -> Reach {
        let way = axis.direction.vector();
        if way.cross(self.axis.direction.vector()).len() <= 1e-9 {
            return self.reach;
        }
        let along = |at: f64| self.axis.at(at).dot(way);
        Reach {
            low: along(self.reach.low),
            high: along(self.reach.high),
        }
    }

    /// How far the width jumps from this piece to the next one
    fn step_to(&self, next: &Self) -> f64 {
        (self.end - next.start).abs()
    }
}

/// How round walls end on one side, and where along the axis
type EndPlace = (RowEnd, f64);

impl Search<'_, '_> {
    /// All holes and shafts, with the row that each face is in
    pub(super) fn rows(&self, walls: &[RoundWall]) -> Rows {
        let mut pieces: Vec<RowPiece> = walls
            .iter()
            .filter_map(|w| self.straight_piece(w))
            .collect();
        pieces.extend(self.cone_pieces());
        pieces.sort_by(|a, b| by_size(&a.reach.low, &b.reach.low));
        let mut out = Rows {
            all: Table::new(),
            homes: Table::filled(self.t().faces().len(), None),
        };
        for group in grouped(&pieces) {
            let own: Vec<&RowPiece> = group.into_iter().map(|i| &pieces[i]).collect();
            let row = out.all.push(self.row_of(&own, walls));
            for &f in own.iter().flat_map(|p| &p.faces) {
                out.homes[f] = Some(row);
            }
        }
        for find in self.finds.iter() {
            if let Some(slot) = self.slot_row(find) {
                let row = out.all.push(slot);
                for &f in &find.faces {
                    out.homes[f] = Some(row);
                }
            }
        }
        out
    }

    fn straight_piece(&self, w: &RoundWall) -> Option<RowPiece> {
        // the round ends of a slot are no holes, and that of a plate is no shaft. Notches can take
        // off half of one all around
        if let Some(FeatureKind::Slot { .. }) = self.kind_at(w.faces[0]) {
            return None;
        }
        let is_little = w.covered < if w.hollow { HALF_HOLE } else { HALF_PIN };
        let is_arc =
            w.hollow || w.covered < HALF_HOLE || self.t().gap_around(&w.faces, w.axis).0 > 120.0;
        if is_little && is_arc {
            return None;
        }
        let axis = w.axis.at_origin_level();
        Some(RowPiece {
            axis,
            hollow: w.hollow,
            reach: self.t().reach_along(&w.faces, axis),
            start: w.radius,
            end: w.radius,
            around: w.covered,
            faces: w.faces.clone(),
        })
    }

    fn cone_pieces(&self) -> Vec<RowPiece> {
        let t = self.t();
        let mut out = Vec::new();
        let mut done: HashSet<FaceId> = HashSet::new();
        for (id, f) in t.faces().numbered() {
            let Surface::Cone {
                axis: line,
                degrees,
                hollow,
            } = f.surface()
            else {
                continue;
            };
            if done.contains(&id) {
                continue;
            }
            // a cut can part it, and a groove all around makes two of it
            let is_same = |g: &FaceId| {
                matches!(self.rims.surface(*g),
                    Surface::Cone { axis: other, degrees: theirs, hollow: side }
                        if side == hollow
                            && (theirs - degrees).abs() < 1e-3
                            && (other.through - line.through).len() < NEAR
                            && other.direction.vector().dot(line.direction.vector()) > 0.999)
            };
            let same: Vec<FaceId> = t.faces().ids().filter(is_same).collect();
            let faces = t.band_of(id, &same, line);
            done.extend(&faces);
            let around = t.covered_around(&faces, line);
            if around < if hollow { HALF_HOLE } else { HALF_PIN } {
                continue;
            }
            let axis = line.at_origin_level();
            let reach = t.reach_along(&faces, axis);
            let tip = line.through.dot(axis.direction.vector());
            let slope = tan(degrees * PI / 180.0);
            out.push(RowPiece {
                axis,
                hollow,
                reach,
                start: slope * (reach.low - tip).abs(),
                end: slope * (reach.high - tip).abs(),
                around,
                faces,
            });
        }
        out
    }

    /// The row of a slot, which has one step
    fn slot_row(&self, find: &Find) -> Option<RoundRow> {
        let FeatureKind::Slot {
            width,
            length,
            open,
            ..
        } = find.kind
        else {
            return None;
        };
        let axis = find.axis?;
        let Surface::Flat { outward, .. } = self.rims.surface(find.faces[1]) else {
            return None;
        };
        let line = Axis {
            through: find.at,
            direction: axis,
        };
        // the floor comes behind both round ends and both flat walls
        let round = &find.faces[..if open { 1 } else { 4 }];
        let (low, high) = (
            self.row_end(round, line, End::Low),
            self.row_end(round, line, End::High),
        );
        let along = outward.vector().cross(axis.vector()).unit();
        Some(RoundRow {
            at: line.at(low.1),
            axis,
            hollow: true,
            steps: vec![RoundStep {
                from: width / 2.0,
                to: width / 2.0,
                length: high.1 - low.1,
            }],
            ends: [low.0, high.0],
            around: 360.0,
            open: None,
            core: None,
            long: Some(RowLong {
                length,
                along: Direction::of_unit(along).upward(),
            }),
            features: Vec::new(),
        })
    }

    /// Tells the row of some pieces, in their order along the axis
    fn row_of(&self, pieces: &[&RowPiece], walls: &[RoundWall]) -> RoundRow {
        let (first, last) = (pieces[0], pieces[pieces.len() - 1]);
        let (axis, hollow) = (first.axis, first.hollow);
        let low = self.row_end(&first.faces, axis, End::Low);
        let high = self.row_end(&last.faces, axis, End::High);
        let mut narrowest = first;
        let (mut around, mut least) = (360.0_f64, f64::INFINITY);
        for &p in pieces {
            if p.around < narrowest.around {
                narrowest = p;
            }
            around = around.min(p.around);
            least = least.min(p.start.max(p.end));
        }
        // a cone gets wider on the way to a slope, so it has no place for one
        let end_of = |p: &RowPiece, (end, place): EndPlace, own: f64| match end {
            _ if p.is_straight() => (end, place),
            RowEnd::Sloped => (RowEnd::Uneven, own),
            RowEnd::Level | RowEnd::Uneven => (end, own),
        };
        let (start_end, start) = end_of(first, low, first.reach.low);
        let (stop_end, stop) = end_of(last, high, last.reach_on(axis).high);
        let step = |(i, p): (usize, &&RowPiece)| {
            let own = p.reach_on(axis);
            let from = if i == 0 { start } else { own.low };
            let to = if i + 1 == pieces.len() {
                stop
            } else {
                own.high
            };
            RoundStep {
                from: p.start,
                to: p.end,
                length: to - from,
            }
        };
        let is_core = |w: &&RoundWall| {
            let is_inside = !w.hollow && w.radius < least && w.covered >= WHOLE;
            if !is_inside || !axis.is_same_line(w.axis, w.radius) {
                return false;
            }
            let reach = self.t().reach_along(&w.faces, axis);
            reach.low < first.reach.low + NEAR && reach.high > last.reach_on(axis).high - NEAR
        };
        // where several stand in each other, the last one
        let core = walls.iter().rfind(is_core).filter(|_| hollow);
        // a pocket has walls all around, also where one of them is half round
        let is_shut = |p: &&RowPiece| {
            let is_side = |x: &Find| {
                matches!(x.kind, FeatureKind::Pocket { .. }) && x.faces.contains(&p.faces[0])
            };
            self.finds.iter().any(is_side) || self.t().gap_around(&p.faces, axis).0 <= 360.0 - WHOLE
        };
        let is_open = hollow && !pieces.iter().any(is_shut);
        let row = RoundRow {
            at: axis.at(start),
            axis: axis.direction,
            hollow,
            steps: pieces.iter().enumerate().map(step).collect(),
            ends: [start_end, stop_end],
            around,
            open: is_open.then(|| self.t().gap_around(&narrowest.faces, axis).1),
            core: core.map(|w| w.radius),
            long: None,
            features: Vec::new(),
        };
        // the narrowest hole knows where a drill comes from, and a pin where it stands
        let mut way: Option<(f64, Direction)> = None;
        for p in pieces {
            let find = self.owner[p.faces[0]].and_then(|k| self.finds[k].axis);
            if let Some(d) = find
                && way.is_none_or(|(r, _)| p.start < r)
            {
                way = Some((p.start, d));
            }
        }
        let is_backward =
            way.is_some_and(|(_, d)| (d.vector().dot(axis.direction.vector()) > 0.0) != hollow);
        if is_backward { row.turned() } else { row }
    }

    /// How round walls end on one side, and where along the axis
    pub(super) fn row_end(&self, walls: &[FaceId], axis: Axis, at: End) -> EndPlace {
        let t = self.t();
        let most = t.reach_along(walls, axis).at(at);
        let ends = self.rims.wall_ends(walls, axis);
        let end = ends.at(at);
        // an eighth of the circle at one height is an end, where flats or grooves may take off the
        // rest
        let (mut level, mut least) = (0.0, most);
        // most of a slot has to end there, since its long walls take up a small part of the circle
        let (mut flat, mut whole) = (0.0, 0.0);
        let is_flat = |&f: &FaceId| matches!(self.rims.surface(f), Surface::Flat { .. });
        let is_long = walls.iter().any(is_flat);
        let mut places: Vec<V3> = Vec::new();
        for r in &end.touching {
            let e = self.rims.edge(r);
            let path = e.points();
            for (i, &p) in path.iter().enumerate() {
                let one = axis.view(p);
                places.push(p);
                least = match at {
                    End::High => least.min(one.along),
                    End::Low => least.max(one.along),
                };
                if i + 1 == path.len() && !e.is_closed() {
                    continue;
                }
                let next = path[(i + 1) % path.len()];
                let two = axis.view(next);
                let run = if is_long { (next - p).len() } else { 0.0 };
                whole += run;
                if (one.along - most).abs() > 2.0 * NEAR || (two.along - most).abs() > 2.0 * NEAR {
                    continue;
                }
                flat += run;
                level += Arc::over(&[turned(axis, one), turned(axis, two)]).size;
            }
        }
        // a cone has no rim at its tip
        let is_cone = matches!(self.rims.surface(walls[0]), Surface::Cone { .. });
        if places.is_empty() && !is_cone {
            return (RowEnd::Uneven, most);
        }
        if (most - least).abs() < 2.0 * NEAR {
            return (RowEnd::Level, most);
        }
        let longest = self.rims.longest(end, walls);
        let beyond = longest.map(|r| (r, self.rims.surface(r.other)));
        if let Some((_, Surface::Flat { through, outward })) = beyond {
            let (out, way) = (outward.vector(), axis.direction.vector());
            let is_on = |p: &V3| (*p - through).dot(out).abs() < 2.0 * NEAR;
            if out.dot(way).abs() > 1e-3 && places.iter().all(is_on) {
                let place = (through - axis.through).dot(out) / out.dot(way);
                return (RowEnd::Sloped, place);
            }
        }
        if level * 180.0 / PI >= t.covered_around(walls, axis) / 8.0 && 2.0 * flat >= whole {
            return (RowEnd::Level, most);
        }
        // only the facets go up and down where the wall runs into a ball or a ring
        let runs_on = match beyond {
            Some((_, Surface::Sphere { center, radius, .. })) => {
                (axis.view(center).along - most).abs() < 0.05 * radius
            }
            Some((r, Surface::Torus { .. })) => r.smooth,
            _ => false,
        };
        let end = if runs_on {
            RowEnd::Level
        } else {
            RowEnd::Uneven
        };
        (end, most)
    }
}

/// The pieces that follow each other, by their places in the list. The list goes by where they start
fn grouped(pieces: &[RowPiece]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        // two of them can end at one height, one around the other. The next one goes on from the
        // wall that is closer
        let mut home: Option<(usize, f64)> = None;
        for (k, group) in groups.iter().enumerate() {
            let last = &pieces[group[group.len() - 1]];
            let step = last.step_to(p);
            if !last.leads_to(p) || home.is_some_and(|(_, least)| step >= least) {
                continue;
            }
            // and two can start there
            let is_closer =
                |q: &RowPiece| q.hollow == p.hollow && last.step_to(q) < step && q.shares_axis(p);
            let mut beside = pieces[i + 1..]
                .iter()
                .take_while(|q| q.reach.low - p.reach.low <= NEAR);
            if !beside.any(is_closer) {
                home = Some((k, step));
            }
        }
        match home {
            Some((k, _)) => groups[k].push(i),
            None => groups.push(vec![i]),
        }
    }
    groups
}

/// A flat with its two sides, as seen along the axis
struct SeenFlat {
    flat: ShaftFlat,
    across: Reach,
}

impl Topology<'_> {
    /// The flat faces along the shaft that a boss belongs to. Any other feature has none
    pub fn flats_on(&self, f: &Feature) -> Result<Vec<ShaftFlat>, InspectError> {
        if f.grouping() != self.grouping() {
            return Err(Foreign.into());
        }
        Ok(f.row().map_or(Vec::new(), |row| self.flats_along(row)))
    }

    /// The flat faces along a shaft of this solid. A hole has none
    pub fn flats_along(&self, row: &RoundRow) -> Vec<ShaftFlat> {
        if row.hollow {
            return Vec::new();
        }
        let all: Vec<SeenFlat> = self
            .faces()
            .ids()
            .filter_map(|id| self.flat_beside(id, row))
            .collect();
        let mut out: Vec<ShaftFlat> = Vec::new();
        for SeenFlat { flat, across } in &all {
            // it may come in pieces side by side, which only count as one when they reach across the
            // shaft
            let beside = all.iter().filter(|o| o.flat.is_beside(flat));
            let all_across = beside.fold(*across, |r, o| r.with(o.across));
            let wide = row.radius_at((flat.from + flat.to) / 2.0);
            let half = (wide * wide - flat.off * flat.off).max(0.0).sqrt();
            let whole = (all_across.high - half).abs() < 0.1 && (all_across.low + half).abs() < 0.1;
            if whole && out.iter().any(|o| o.whole && o.is_beside(flat)) {
                continue;
            }
            out.push(ShaftFlat {
                width: if whole { all_across.size() } else { flat.width },
                whole,
                ..*flat
            });
        }
        out
    }

    fn flat_beside(&self, id: FaceId, row: &RoundRow) -> Option<SeenFlat> {
        let face = &self.faces()[id];
        let Surface::Flat { through, outward } = face.surface() else {
            return None;
        };
        let line = Axis {
            through: row.at,
            direction: row.axis,
        };
        let (out, way) = (outward.vector(), row.axis.vector());
        let off = (through - row.at).dot(out);
        if out.dot(way).abs() > 1e-6 || off < NEAR {
            return None;
        }
        let along = self.reach_along(&[id], line);
        if along.low < -NEAR || along.high > row.length() + NEAR {
            return None;
        }
        // a post beside a thin step is no part of the shaft, even if it stands on a wide one
        let is_inside = |p: V3| {
            let seen = line.view(p);
            let around = [seen.along - NEAR, seen.along + NEAR].map(|x| row.radius_at(x));
            seen.out <= around[0].max(around[1]) + NEAR
        };
        let mut corners = face
            .triangles()
            .iter()
            .flat_map(|&t| self.solid().triangle(t));
        if !corners.all(is_inside) {
            return None;
        }
        let across = self.reach_along(
            &[id],
            Axis {
                through: row.at,
                direction: Direction::of_unit(way.cross(out)),
            },
        );
        let flat = ShaftFlat {
            off,
            toward: outward,
            from: along.low,
            to: along.high,
            width: across.size(),
            whole: false,
        };
        Some(SeenFlat { flat, across })
    }
}
