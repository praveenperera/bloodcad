//! How far overhangs reach out from what holds them

use std::collections::HashMap;

use super::air::Rank;
use super::places::SMALL_OVERHANG;
use super::sets::{Lists, Sets, by_key};
use super::{LayerHeight, ON_BED, OverhangAngle, flat_length};
use crate::bounds::Bounds;
use crate::ids::{PointId, Table, Triangle};
use crate::solid::Solid;
use crate::tree::{BoxTree, TreeKind, TreeNode};
use crate::trig::atan2;
use crate::vector::V3;

/// How an overhang is held, on a part that stands on the bed
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverhangHold {
    /// The place farthest from what holds it
    ///
    /// A ledge reaches as far as it is wide, and a bridge half as far as it is long
    Reaches {
        /// How far that is, seen from above, in mm
        far: f64,
        /// The place
        at: V3,
    },
    /// Nothing holds it when its layer is printed, as the lower side of an arm that starts in the
    /// air, or the lowest edge of a roof that sags between two walls
    Loose {
        /// A place that nothing holds
        at: V3,
    },
}

/// A side of a face that goes down from an edge by less than this, as a sine, does not hold what is
/// above the edge
const HOLDS: f64 = 0.01;
/// The search stops this close to the farthest place, as a share of the distance
const REACH_SHARE: f64 = 0.005;
/// The same in mm
const REACH_FINE: f64 = 0.01;
/// A wall holds what hangs up to this much below the top of it, in mm, as that is about one layer
pub(super) const HELD_BELOW: f64 = 0.2;

/// A straight line between two places
pub(super) type Line = [V3; 2];

/// Faces that hang and belong together
#[derive(Default)]
pub(super) struct HangingPlace {
    pub(super) area: f64,
    pub(super) faces: Vec<[V3; 3]>,
    /// The lines that hold them, which lie on the bed or on top of a wall
    pub(super) held: Vec<Line>,
    /// The other edges around them, where nothing does
    pub(super) free: Vec<Line>,
}

/// The number of a hanging place
type PlaceNumber = usize;

/// A face that goes down from an edge of a place that hangs
#[derive(Clone, Copy)]
struct Wall {
    place: PlaceNumber,
    line: Line,
    top: f64,
    /// Its lowest corner
    foot: PointId,
}

/// Cuts a triangle in two across the side that is the longest seen from above
pub(super) fn halves(q: [V3; 3]) -> [[V3; 3]; 2] {
    let lengths = [
        flat_length(q[0], q[1]),
        flat_length(q[1], q[2]),
        flat_length(q[2], q[0]),
    ];
    let k = if lengths[0] >= lengths[1] && lengths[0] >= lengths[2] {
        0
    } else if lengths[1] >= lengths[2] {
        1
    } else {
        2
    };
    let (a, b, c) = (q[k], q[(k + 1) % 3], q[(k + 2) % 3]);
    let half = (a + b) * 0.5;
    [[a, half, c], [half, b, c]]
}

/// Where the second of two halves has the corner that both of them are new to
const NEW_CORNER: usize = 0;

/// A piece of a face with what a search needs to know about all of it
pub(super) struct Patch {
    pub(super) middle: V3,
    /// No place on it is farther from the middle, seen from above
    pub(super) size: f64,
    pub(super) lowest: f64,
}

impl Patch {
    pub(super) fn of(q: [V3; 3]) -> Self {
        let middle = (q[0] + q[1] + q[2]) * (1.0 / 3.0);
        Self {
            middle,
            size: q
                .iter()
                .fold(0.0, |size: f64, &p| size.max(flat_length(middle, p))),
            lowest: q[0].z.min(q[1].z).min(q[2].z),
        }
    }
}

impl HangingPlace {
    /// Takes what is `layer` or more above the bed. The line where that starts holds it, since the
    /// first layer lies on the bed there
    fn add(&mut self, face: [V3; 3], layer: f64) {
        // a ball touches the bed at one corner, without an edge
        self.held
            .extend(face.iter().filter(|p| p.z.abs() <= ON_BED).map(|&p| [p, p]));
        if !face.iter().any(|p| p.z < layer) {
            self.take(face);
            return;
        }
        let mut above: Vec<V3> = Vec::new();
        let mut line: Vec<V3> = Vec::new();
        for k in 0..3 {
            let (p, q) = (face[k], face[(k + 1) % 3]);
            if p.z >= layer {
                above.push(p);
            }
            if p.z == layer {
                line.push(p);
            }
            if p.z < layer && q.z > layer || p.z > layer && q.z < layer {
                let cut = p + (q - p) * ((layer - p.z) / (q.z - p.z));
                above.push(cut);
                line.push(cut);
            }
        }
        if let (Some(&from), Some(&to)) = (line.first(), line.last()) {
            self.held.push([from, to]);
        }
        for k in 2..above.len() {
            self.take([above[0], above[k - 1], above[k]]);
        }
    }

    fn take(&mut self, face: [V3; 3]) {
        let [a, b, c] = face;
        self.area += (b - a).cross(c - a).len() / 2.0;
        self.faces.push(face);
    }

    /// The place that is the farthest from the walls below, unless none is farther than `known`
    fn farthest(&self, known: f64) -> OverhangHold {
        let mut rails = Rails::new(&self.held);
        let (mut far, mut at) = (known, self.faces[0][0]);
        for &face in &self.faces {
            // each piece with the corners that no larger piece had
            let mut open: Vec<([V3; 3], &[usize])> = vec![(face, &[0, 1, 2])];
            while let Some((q, new)) = open.pop() {
                let Patch {
                    middle,
                    size,
                    lowest,
                } = Patch::of(q);
                for p in new.iter().map(|&k| q[k]).chain([middle]) {
                    let Some(away) = rails.nearest(p, p.z + HELD_BELOW) else {
                        return OverhangHold::Loose { at: p };
                    };
                    if away > far {
                        (far, at) = (away, p);
                    }
                }
                // walls that hold the lowest corner hold all of the piece, and nothing on it is
                // farther from them than its middle by more than its size
                let Some(away) = rails.nearest(middle, lowest + HELD_BELOW) else {
                    return OverhangHold::Loose { at: middle };
                };
                if away + size > far + REACH_FINE.max(far * REACH_SHARE) {
                    // the last one goes first, and both have the same new corner
                    let [later, next] = halves(q);
                    open.extend([(later, &[][..]), (next, &[NEW_CORNER][..])]);
                }
            }
        }
        OverhangHold::Reaches { far, at }
    }
}

/// The upper edges of walls, in a tree
pub(super) struct Rails {
    lines: Vec<Line>,
    nodes: Vec<TreeNode>,
    stack: Vec<u32>,
}

impl Rails {
    pub(super) fn new(lines: &[Line]) -> Self {
        let BoxTree { order, nodes, .. } = BoxTree::new(lines.iter().map(Bounds::of).collect());
        Self {
            lines: order.iter().map(|&i| lines[i as usize]).collect(),
            nodes,
            stack: Vec::new(),
        }
    }

    /// How far a place is from the nearest stretch of a line that is no higher than `top`, seen
    /// from above. `None` when there is none
    pub(super) fn nearest(&mut self, V3 { x, y, .. }: V3, top: f64) -> Option<f64> {
        if self.lines.is_empty() {
            return None;
        }
        let mut best = f64::INFINITY;
        self.stack.clear();
        self.stack.push(0);
        while let Some(i) = self.stack.pop() {
            let TreeNode {
                bounds: Bounds { low, high },
                kind,
            } = self.nodes[i as usize];
            if low.z > top {
                continue;
            }
            let dx = (low.x - x).max(x - high.x).max(0.0);
            let dy = (low.y - y).max(y - high.y).max(0.0);
            if dx * dx + dy * dy >= best {
                continue;
            }
            let (first, count) = match kind {
                TreeKind::Leaf { first, count } => (first, count),
                TreeKind::Branch { right } => {
                    self.stack.extend([right, i + 1]);
                    continue;
                }
            };
            for &[a, b] in &self.lines[TreeKind::leaf(first, count)] {
                let (p, q) = if a.z <= b.z { (a, b) } else { (b, a) };
                if p.z > top {
                    continue;
                }
                let along = q - p;
                let printed = if q.z <= top {
                    1.0
                } else {
                    (top - p.z) / along.z
                };
                let flat2 = along.x * along.x + along.y * along.y;
                let t = if flat2 > 0.0 {
                    (((x - p.x) * along.x + (y - p.y) * along.y) / flat2)
                        .max(0.0)
                        .min(printed)
                } else {
                    0.0
                };
                let (gx, gy) = (p.x + t * along.x - x, p.y + t * along.y - y);
                best = best.min(gx * gx + gy * gy);
            }
        }
        (best < f64::INFINITY).then(|| best.sqrt())
    }
}

impl Solid {
    /// How far the overhangs of a part reach out from the walls that carry them, `None` when
    /// nothing hangs
    ///
    /// It looks at the faces that [`overhang`](Self::overhang) counts, and tells about the place
    /// that is worst off. Each layer is printed over the air from the wall below its edge, so this
    /// distance and not the area decides whether it holds. A long ledge is no worse than a short
    /// one. A wall that starts in the air itself does not count, and others only up to the height
    /// that is printed by then, so a sloping roof reaches from its lower wall all the way to the
    /// other
    ///
    /// What is less than `layer` above the bed lies on it, as in [`air_starts`](Self::air_starts),
    /// and holds what grows out of it. Without a layer only what touches the bed does. Places up
    /// to [`SMALL_OVERHANG`] do not count. The distance is up to 0.5 % too small. It is measured
    /// straight, also over a gap between two arms
    pub fn overhang_reach(
        &self,
        angle: OverhangAngle,
        layer: Option<LayerHeight>,
    ) -> Option<OverhangHold> {
        let mut worst = None;
        let mut most = -1.0;
        for p in self.hanging_places(angle, layer) {
            if p.area <= SMALL_OVERHANG {
                continue;
            }
            match p.farthest(most) {
                loose @ OverhangHold::Loose { .. } => return Some(loose),
                reaches @ OverhangHold::Reaches { far, .. } => {
                    if far > most {
                        most = far;
                        worst = Some(reaches);
                    }
                }
            }
        }
        worst
    }

    /// The faces that `overhang` counts, by the places where they hang together, with the edges
    /// around each place
    pub(super) fn hanging_places(
        &self,
        angle: OverhangAngle,
        layer: Option<LayerHeight>,
    ) -> Vec<HangingPlace> {
        let layer = layer.map_or(0.0, LayerHeight::mm);
        let hanging = self.hanging(angle);
        let mut sets = self.joined_corners(&hanging);
        let mut number: HashMap<PointId, PlaceNumber> = HashMap::new();
        let mut places: Vec<HangingPlace> = Vec::new();
        // the sides of those faces, by their two corners
        let mut sides: HashMap<[PointId; 2], PlaceNumber> = HashMap::new();
        for t in hanging {
            let i = *number
                .entry(self.place_of(t, &mut sets))
                .or_insert(places.len());
            if i == places.len() {
                places.push(HangingPlace::default());
            }
            places[i].add(self.triangle(t), layer);
            let [a, b, c] = t.sides().map(|h| self.corners()[h]);
            sides.extend([([a, b], i), ([b, c], i), ([c, a], i)]);
        }
        let mut walls: Vec<Wall> = Vec::new();
        for (h, &a) in self.corners().numbered() {
            let b = self.corners()[h.after()];
            let (p, q) = (self.points()[a], self.points()[b]);
            // a part that lies on a round side starts at an edge on the bed, between two faces
            // that hang
            let is_on_bed = p.z.abs() <= ON_BED && q.z.abs() <= ON_BED;
            if !is_on_bed && sides.contains_key(&[a, b]) {
                continue;
            }
            let Some(&place) = sides.get(&[b, a]) else {
                continue;
            };
            let along = (q - p).unit();
            let side = self.corner(h.before()) - p;
            let away = side - along * side.dot(along);
            if is_on_bed {
                places[place].held.push([p, q]);
            } else if away.z < -HOLDS * away.len() {
                walls.push(Wall {
                    place,
                    line: [p, q],
                    top: p.z.max(q.z),
                    foot: self.lowest_corner(h.triangle()),
                });
            } else {
                places[place].free.push([p, q]);
            }
        }
        let (standing, others) = self.standing(&walls, layer);
        for w in standing {
            places[w.place].held.push(w.line);
        }
        for w in others {
            places[w.place].free.push(w.line);
        }
        places
    }

    fn lowest_corner(&self, t: Triangle) -> PointId {
        let [first, second, third] = t.sides().map(|h| self.corners()[h]);
        [second, third].into_iter().fold(first, |low, p| {
            if self.points()[p].z < self.points()[low].z {
                p
            } else {
                low
            }
        })
    }

    /// Which way the surface looks at each corner, on the whole. Above 0 it looks up
    fn looks(&self) -> Table<PointId, f64> {
        let mut looks: Table<PointId, f64> = Table::filled(self.points().len(), 0.0);
        for (h, &at) in self.corners().numbered() {
            let a = self.corner(h.after()) - self.points()[at];
            let b = self.corner(h.before()) - self.points()[at];
            let n = a.cross(b);
            if n.len() > 0.0 {
                looks[at] += n.z / n.len() * atan2(n.len(), a.dot(b));
            }
        }
        looks
    }

    /// The walls that stand on something, and then those of a piece that starts in the air and
    /// joins the rest higher up
    ///
    /// The surface is swept from the bed up. A corner whose neighbors are all higher starts a new
    /// piece. It stands when it lies on the bed, less than a layer above it, or is the bottom of a
    /// pit, and so does what it joins
    fn standing(&self, walls: &[Wall], layer: f64) -> (Vec<Wall>, Vec<Wall>) {
        if walls.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let order: Table<Rank, (f64, PointId)> = self.points_from_below();
        let count = order.len();
        let looks = self.looks();
        let pairs: Vec<(PointId, PointId)> = self
            .corners()
            .numbered()
            .map(|(h, &p)| (p, self.corners()[h.after()]))
            .collect();
        let beside = Lists::new(count, &pairs);
        let mut sets: Sets<PointId> = Sets::new(count);
        let mut seen: Table<PointId, bool> = Table::filled(count, false);
        let mut stands: Table<PointId, bool> = Table::filled(count, false);
        let mut tops: Vec<(f64, usize)> =
            walls.iter().enumerate().map(|(i, w)| (w.top, i)).collect();
        tops.sort_by(by_key);
        let mut rising = order.iter().peekable();
        tops.into_iter().map(|(_, w)| walls[w]).partition(|wall| {
            // the ceiling at the top of the wall joins pieces only from there on
            while let Some(&(z, c)) = rising.next_if(|(z, _)| *z < wall.top - ON_BED) {
                seen[c] = true;
                let mut is_new = true;
                for &other in beside.of(c) {
                    if !seen[other] || other == c {
                        continue;
                    }
                    is_new = false;
                    if let Some((stays, goes)) = sets.join(c, other) {
                        stands[stays] = stands[stays] || stands[goes];
                    }
                }
                if is_new {
                    stands[c] = z <= ON_BED || z < layer || looks[c] > 0.0;
                }
            }
            // a wall lower than the slack of the sweep is only the side of the place itself
            seen[wall.foot] && stands[sets.root(wall.foot)]
        })
    }
}
