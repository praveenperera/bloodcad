//! Edits of any feature or flat face in a part from a workshop
//!
//! Nothing says what the part would be with other sizes from the start, so the judge asks points
//! near the change, and takes the edit back

use bloodcad_kernel::trig::hypot;
use bloodcad_kernel::{
    Bounds, EdgeFinish, FaceReach, Feature, FeatureKind, HoleEnd, RoundRow, RowEnd, Solid, Surface,
    Topology, Triangle, V3, closest_on_triangle, v3,
};

use super::{FACETS, Findings, Source, Tried, Wanted, other_features};
use crate::dice::Dice;
use crate::machined::{Machined, MachinedPart};

/// The edit of a seed
enum Change {
    /// A round hole or boss gets another radius
    Resize { feature: Feature, radius: f64 },
    /// A feature moves
    Move { feature: Feature, by: V3 },
    /// A flat face moves the way it looks. The place is on it
    Push { at: V3, out: V3, by: f64 },
    /// An edge gets another shape
    Finish {
        feature: Feature,
        finish: EdgeFinish,
    },
}

/// An edited part
pub(super) struct Work {
    pub(super) tried: Tried,
    change: Change,
    /// Whether the middle of a face that moves is farther from all others than it moves
    is_clear: bool,
}

impl Change {
    fn of(d: &mut Dice, part: &Solid) -> Option<Self> {
        let kind = d.pick(4);
        let numbers = [
            d.between(0.0, 1.0),
            d.between(0.0, 1.0),
            d.between(0.0, 1.0),
        ];
        let by = -1.5 + 4.0 * numbers[0];
        if kind == 0 {
            let t = part.triangles().nth(d.row(part.triangle_count()))?;
            let [a, b, c] = part.triangle(t);
            return Some(Self::Push {
                at: (a + b + c) * (1.0 / 3.0),
                out: part.normal(t).unit(),
                by,
            });
        }
        let topology = part.topology().ok()?;
        let all = topology.features();
        if all.is_empty() {
            return None;
        }
        let feature = all.get(d.row(all.len()))?.clone();
        Some(match (kind, feature.kind()) {
            (
                _,
                FeatureKind::Round { .. } | FeatureKind::Chamfer { .. } | FeatureKind::Cone { .. },
            ) => {
                let size = 0.2 + 1.5 * numbers[1];
                let finish = match kind {
                    1 => EdgeFinish::Sharp,
                    2 => EdgeFinish::Round(size),
                    _ => EdgeFinish::Bevel(size),
                };
                Self::Finish { feature, finish }
            }
            (1, FeatureKind::Hole { radius, .. } | FeatureKind::Boss { radius, .. }) => {
                Self::Resize {
                    feature,
                    radius: radius * (0.5 + numbers[1]),
                }
            }
            _ => {
                let axis = feature.axis().map_or(v3(0.0, 0.0, 1.0), |a| a.vector());
                let side = if axis.x.abs() < 0.5 {
                    v3(1.0, 0.0, 0.0).cross(axis).unit()
                } else {
                    v3(0.0, 1.0, 0.0).cross(axis).unit()
                };
                let up = axis.cross(side);
                let by = side * (6.0 * numbers[1] - 3.0) + up * (6.0 * numbers[2] - 3.0);
                Self::Move { feature, by }
            }
        })
    }

    fn done(&self, part: &Solid) -> Result<Solid, String> {
        match self {
            Self::Resize { feature, radius } => part
                .resize_feature(feature, 2.0 * radius)
                .map_err(|e| e.to_string()),
            Self::Move { feature, by } => {
                part.move_feature(feature, *by).map_err(|e| e.to_string())
            }
            Self::Push { at, by, .. } => part
                .faces_at(&[*at], FaceReach::Flat)
                .map_err(|e| e.to_string())
                .and_then(|face| part.push_faces(&face, *by).map_err(|e| e.to_string())),
            Self::Finish { feature, finish } => part
                .change_edge(feature, *finish)
                .map_err(|e| e.to_string()),
        }
    }

    fn is_clear_in(&self, part: &Solid) -> bool {
        let Self::Push { at, by, .. } = *self else {
            return false;
        };
        let Ok(face) = part.faces_at(&[at], FaceReach::Flat) else {
            return false;
        };
        let Ok(own) = face.triangles_on(part) else {
            return false;
        };
        let mut others = part.triangles().filter(|t| !own.contains(t));
        others
            .all(|t| (closest_on_triangle(at, part.triangle(t)) - at).len() > 2.0 * by.abs() + 0.2)
    }

    fn words(&self) -> String {
        match self {
            Self::Resize { feature, radius } => format!("{feature} to radius {radius}"),
            Self::Move { feature, by } => format!("{feature} by {by:?}"),
            Self::Push { at, by, .. } => format!("the face at {at:?} by {by}"),
            Self::Finish { feature, finish } => format!("{feature} to {finish:?}"),
        }
    }
}

impl Work {
    pub(super) fn of(seed: u64, source: Source) -> Option<Self> {
        let mut d = Dice::new(seed);
        let family = Machined::ALL[d.row(Machined::ALL.len())];
        let part = source
            .hold(MachinedPart::build(family, seed).ok()?.solid)
            .ok()?;
        let change = Change::of(&mut d, &part)?;
        let after = change.done(&part);
        let is_clear = change.is_clear_in(&part);
        Some(Self {
            tried: Tried {
                what: change.words(),
                before: part,
                after,
            },
            change,
            is_clear,
        })
    }

    pub(super) fn judged(&self, seed: u64) -> Result<Findings, String> {
        let what = &self.tried.what;
        let made = match &self.tried.after {
            Ok(made) => made,
            Err(why) => return Err(format!("{what}: {why}")),
        };
        let mut v = Findings::default();
        v.check_soundness(what, made);
        let room = self.room();
        let size = room.size();
        let close = |d: &mut Dice| {
            if let Change::Push { at, out, by } = self.change
                && self.is_clear
                && d.one_in(3)
            {
                return at + out * d.between(-2.0 * by.abs(), 2.0 * by.abs());
            }
            let [x, y, z] = [size.x, size.y, size.z].map(|s| d.between(0.0, s));
            room.low + v3(x, y, z)
        };
        let mut d = Dice::new(seed ^ 0x5eed);
        v.check_points(&mut d, &self.tried, made, close, |p| self.wanted(room, p));
        if v.faults.is_empty() {
            self.check_way_back(made, &mut v);
            self.check_shape(made, &mut v);
        }
        Ok(v)
    }

    fn box_of(&self, triangles: &[Triangle]) -> Bounds {
        box_around(
            triangles
                .iter()
                .flat_map(|&t| self.tried.before.triangle(t)),
        )
    }

    /// Where the edit changes something. A face beside the one that moves can lean, so its edge
    /// goes farther than the face
    fn room(&self) -> Bounds {
        match &self.change {
            Change::Resize { feature, radius } => {
                let own = self.box_of(feature.triangles());
                let more = match feature.kind() {
                    FeatureKind::Hole { radius: r, .. } | FeatureKind::Boss { radius: r, .. } => {
                        (radius - r).abs()
                    }
                    _ => 0.0,
                };
                grown(own, 4.0 * more + 1.0)
            }
            Change::Move { feature, by } => {
                let own = self.box_of(feature.triangles());
                let there = Bounds {
                    low: own.low + *by,
                    high: own.high + *by,
                };
                grown(own.join(there), 1.0)
            }
            Change::Push { at, by, .. } => {
                let face = self.tried.before.faces_at(&[*at], FaceReach::Flat);
                let on = face
                    .ok()
                    .and_then(|f| f.triangles_on(&self.tried.before).ok().map(<[_]>::to_vec));
                grown(self.box_of(&on.unwrap_or_default()), 4.0 * by.abs() + 1.0)
            }
            Change::Finish { feature, .. } => grown(self.box_of(feature.triangles()), 4.0),
        }
    }

    fn wanted(&self, room: Bounds, p: V3) -> Wanted {
        if !holds(grown(room, FACETS), p) {
            return Wanted::AsBefore(p);
        }
        match &self.change {
            Change::Resize { feature, radius } => match plain_row(feature) {
                Some(row) => resized(&Room::of(feature, row), *radius, p),
                None => Wanted::Unsaid,
            },
            Change::Move { feature, by } => match feature.row() {
                Some(row) if is_all_of(feature, row) => moved(&Room::of(feature, row), *by, p),
                _ => Wanted::Unsaid,
            },
            Change::Push { at, out, by } if self.is_clear => pushed(*at, *out, *by, p),
            Change::Push { .. } | Change::Finish { .. } => Wanted::Unsaid,
        }
    }

    /// Whether an edge has the shape that it should have got
    fn check_shape(&self, made: &Solid, v: &mut Findings) {
        let Change::Finish { feature, finish } = &self.change else {
            return;
        };
        let what = &self.tried.what;
        let Ok(t) = made.topology() else {
            v.faults.push(format!("{what}: no topology"));
            return;
        };
        let all = t.features();
        let is_there = |f: &&Feature| (f.at() - feature.at()).len() < 4.0;
        let mut near = all.iter().filter(is_there);
        let is_right = match *finish {
            // another edge near it may be round
            EdgeFinish::Sharp => !near.any(|f| f.to_string() == feature.to_string()),
            EdgeFinish::Round(size) => near.any(|f| match f.kind() {
                FeatureKind::Round { radius, .. } => (radius - size).abs() < 0.02,
                _ => false,
            }),
            // beside a short wall a bevel is only a side of its pocket, so its width is what counts
            EdgeFinish::Bevel(size) if matches!(feature.kind(), FeatureKind::Round { .. }) => {
                has_bevel(&t, feature, size)
            }
            EdgeFinish::Bevel(_) => near.any(|f| {
                matches!(
                    f.kind(),
                    FeatureKind::Chamfer { .. }
                        | FeatureKind::Cone { .. }
                        | FeatureKind::Hole { .. }
                )
            }),
        };
        if !is_right {
            v.faults.push(format!("{what}: the edge has another shape"));
        }
    }

    /// Takes a resize or a move back, which should give the part from before
    fn check_way_back(&self, made: &Solid, v: &mut Findings) {
        let (feature, by) = match &self.change {
            Change::Resize { feature, .. } => (feature, V3::default()),
            Change::Move { feature, by } => (feature, *by),
            Change::Push { .. } | Change::Finish { .. } => return,
        };
        let what = &self.tried.what;
        let Ok(t) = made.topology() else {
            v.faults.push(format!("{what}: no topology"));
            return;
        };
        let all = t.features();
        // a slot that is open at its end gets longer or shorter, and its middle goes by half of that
        let gap = |f: &&Feature| (f.at() - feature.at() - by).len();
        let alike = all.iter().filter(|f| same_sort(f.kind(), feature.kind()));
        let Some(now) = alike.min_by(|a, b| gap(a).total_cmp(&gap(b))) else {
            v.faults.push(format!("{what}: gone from the list"));
            return;
        };
        let back = match (&self.change, feature.kind()) {
            (
                Change::Resize { .. },
                FeatureKind::Hole { radius, .. } | FeatureKind::Boss { radius, .. },
            ) => made.resize_feature(now, 2.0 * radius),
            _ => made.move_feature(now, -by),
        };
        let Ok(back) = back else {
            v.is_one_way = true;
            return;
        };
        let before = &self.tried.before;
        let share = back.volume() / before.volume() - 1.0;
        if share.abs() > 1e-3 {
            v.faults
                .push(format!("{what}: {share} more volume after the way back"));
        }
        if let Some(difference) = other_features(&back, before) {
            v.faults.push(format!("{what}, and back: {difference}"));
        }
    }
}

fn same_sort(a: FeatureKind, b: FeatureKind) -> bool {
    std::mem::discriminant(&a) == std::mem::discriminant(&b)
}

/// The row of a feature of one width with level ends all around
fn plain_row(f: &Feature) -> Option<&RoundRow> {
    f.row().filter(|r| {
        r.steps.len() == 1
            && is_all_of(f, r)
            && r.steps[0].from == r.steps[0].to
            && r.ends == [RowEnd::Level; 2]
            && r.core.is_none()
    })
}

/// Whether a row has nothing but this one feature. The steps of a shaft are features of their own
fn is_all_of(feature: &Feature, row: &RoundRow) -> bool {
    row.long.is_none() && row.around > 359.0 && row.features.iter().all(|&i| i == feature.number())
}

/// How far a point lies along the axis of a row and from it
fn on_axis(row: &RoundRow, p: V3) -> (f64, f64) {
    let along = (p - row.at).dot(row.axis.vector());
    (along, (p - row.at - row.axis.vector() * along).len())
}

/// Farther than this from a wall, a point is clear of its facets
const CLEAR: f64 = 2.0 * FACETS;

/// Whether a flat face cuts a right corner where an edge was, this far along both walls
fn has_bevel(t: &Topology, edge: &Feature, size: f64) -> bool {
    let (Some(axis), FeatureKind::Round { length, .. }) = (edge.axis(), edge.kind()) else {
        return false;
    };
    let want = size * 2f64.sqrt() * length;
    t.faces().iter().any(|f| {
        matches!(f.surface(), Surface::Flat { outward, .. }
            if outward.vector().dot(axis.vector()).abs() < 1e-3)
            && (f.center() - edge.at()).len() < 4.0
            && (f.area() / want - 1.0).abs() < 0.02
    })
}

/// The room that a round hole or boss takes up
struct Room<'a> {
    row: &'a RoundRow,
    /// Whether half a ball of the same radius goes on where the wall ends
    has_ball: bool,
}

impl<'a> Room<'a> {
    fn of(feature: &Feature, row: &'a RoundRow) -> Self {
        let has_ball = matches!(
            feature.kind(),
            FeatureKind::Hole {
                floor: HoleEnd::Ball,
                ..
            }
        );
        Self { row, has_ball }
    }

    /// How deep a point lies in it with this radius. Below zero outside
    fn depth(&self, radius: f64, p: V3) -> f64 {
        let (along, radial) = on_axis(self.row, p);
        let beyond = along - self.row.length();
        if self.has_ball && beyond > 0.0 {
            return radius - hypot(radial, beyond);
        }
        let wall = (radius - radial).min(along);
        if self.has_ball {
            wall
        } else {
            wall.min(-beyond)
        }
    }
}

fn resized(room: &Room, radius: f64, p: V3) -> Wanted {
    let was = room.depth(room.row.steps[0].from, p);
    let is = room.depth(radius, p);
    if was.abs() < CLEAR || is.abs() < CLEAR {
        Wanted::Unsaid
    } else if (was > 0.0) == (is > 0.0) {
        Wanted::AsBefore(p)
    } else if room.row.hollow == (is > 0.0) {
        Wanted::Nothing
    } else {
        Wanted::Material
    }
}

/// The middle of a face that moves, where nothing else is near
fn pushed(at: V3, out: V3, by: f64, p: V3) -> Wanted {
    let up = (p - at).dot(out);
    let is_beside = (p - at - out * up).len() > 0.1;
    if is_beside || up.abs() < CLEAR || (up - by).abs() < CLEAR || up.abs() > 2.0 * by.abs() {
        Wanted::Unsaid
    } else if by > 0.0 && up > 0.0 && up < by {
        Wanted::Material
    } else if by < 0.0 && up < 0.0 && up > by {
        Wanted::Nothing
    } else {
        Wanted::AsBefore(p)
    }
}

fn moved(room: &Room, by: V3, p: V3) -> Wanted {
    let steps = &room.row.steps;
    let widest = steps.iter().fold(0.0, |w: f64, s| w.max(s.from).max(s.to));
    let is_one_wide = steps.iter().all(|s| s.from == widest && s.to == widest);
    let (there, here) = (room.depth(widest, p - by), room.depth(widest, p));
    if there.abs() < CLEAR || here.abs() < CLEAR {
        return Wanted::Unsaid;
    }
    match (there > 0.0, here > 0.0) {
        (false, false) => Wanted::AsBefore(p),
        // holes in a boss stay where they are
        (true, true) if !room.row.hollow && is_one_wide => Wanted::AsBefore(p),
        (true, false) if !room.row.hollow && is_one_wide => Wanted::Material,
        (true, _) => Wanted::AsBefore(p - by),
        (false, true) if room.row.hollow => Wanted::Material,
        (false, true) => Wanted::Nothing,
    }
}

fn box_around(points: impl Iterator<Item = V3>) -> Bounds {
    let far = v3(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let none = Bounds {
        low: far,
        high: -far,
    };
    points.fold(none, |b, p| Bounds {
        low: v3(b.low.x.min(p.x), b.low.y.min(p.y), b.low.z.min(p.z)),
        high: v3(b.high.x.max(p.x), b.high.y.max(p.y), b.high.z.max(p.z)),
    })
}

fn grown(b: Bounds, by: f64) -> Bounds {
    let more = v3(by, by, by);
    Bounds {
        low: b.low - more,
        high: b.high + more,
    }
}

fn holds(b: Bounds, p: V3) -> bool {
    b.holds(Bounds { low: p, high: p })
}

#[cfg(test)]
mod tests {
    use bloodcad_kernel::EdgeFinish;

    use super::{Change, Source, Work};

    #[test]
    fn the_judge_notices_a_bevel_of_another_size() {
        for seed in [199, 359] {
            let mut w = Work::of(seed, Source::Built).unwrap();
            assert!(w.judged(seed).unwrap().faults.is_empty(), "{seed}");
            let Change::Finish {
                finish: EdgeFinish::Bevel(size),
                ..
            } = &mut w.change
            else {
                panic!("{seed} bevels no edge");
            };
            *size *= 1.05;
            assert_eq!(w.judged(seed).unwrap().faults.len(), 1, "{seed}");
        }
    }
}
