//! Edits of any feature or flat face in a part from a workshop
//!
//! Nothing says what the part would be with other sizes from the start, so the judge asks points
//! near the change, and takes the edit back

use bloodcad_kernel::{
    Bounds, Direction, EdgeFinish, FaceReach, Feature, FeatureKind, Solid, Surface, Topology,
    Triangle, V3, closest_on_triangle, v3,
};

use super::tubes::{CLEAR, Others, Room, Tube, box_around, grown, holds, is_all_of, plain_row};
use super::{FACETS, Findings, Source, Tried, Wanted, other_features};
use crate::dice::Dice;
use crate::machined::{Machined, MachinedPart};

/// The edit of a seed
enum Change {
    /// A round hole or boss gets another radius
    Resize { feature: Feature, radius: f64 },
    /// A feature moves
    Move { feature: Feature, by: V3 },
    /// A flat face moves the way it looks. The place is on it. A round wall gets wider or narrower
    /// as a whole when one of its facets is chosen, and then it is that of a feature
    Push {
        at: V3,
        out: V3,
        by: f64,
        round: Option<Feature>,
    },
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
    others: Others,
    source: Source,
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
            let topology = part.topology().ok()?;
            let all = topology.features();
            let is_round = topology.faces().iter().any(|f| {
                matches!(f.surface(), Surface::Cylinder { .. }) && f.triangles().contains(&t)
            });
            let is_its_wall = |f: &&Feature| {
                is_round && radius_of(f.kind()).is_some() && f.triangles().contains(&t)
            };
            return Some(Self::Push {
                at: (a + b + c) * (1.0 / 3.0),
                out: part.normal(t).unit(),
                by,
                round: all.iter().find(is_its_wall).cloned(),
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

    /// The feature that it means, if any
    fn feature(&self) -> Option<&Feature> {
        match self {
            Self::Resize { feature, .. }
            | Self::Move { feature, .. }
            | Self::Finish { feature, .. } => Some(feature),
            Self::Push { round, .. } => round.as_ref(),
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
        let others = Others::of(&part, change.feature());
        Some(Self {
            tried: Tried {
                what: change.words(),
                before: part,
                after,
            },
            change,
            is_clear,
            others,
            source,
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
            if let Change::Push { at, out, by, .. } = self.change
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
                let more = radius_of(feature.kind()).map_or(0.0, |r| (radius - r).abs());
                grown(self.whole(feature), 4.0 * more + 1.0)
            }
            Change::Move { feature, by } => {
                let own = self.whole(feature);
                let there = Bounds {
                    low: own.low + *by,
                    high: own.high + *by,
                };
                grown(own.join(there), 1.0)
            }
            Change::Push {
                by,
                round: Some(wall),
                ..
            } => grown(self.whole(wall), 4.0 * by.abs() + 1.0),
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

    /// The box around a feature with all widths on its axis, so with the head of a hole
    fn whole(&self, feature: &Feature) -> Bounds {
        let own = self.box_of(feature.triangles());
        feature.row().map_or(own, |row| {
            let tube = Tube::of(feature, row);
            own.join(tube.bounds())
        })
    }

    fn wanted(&self, room: Bounds, p: V3) -> Wanted {
        if !holds(grown(room, FACETS), p) {
            return Wanted::AsBefore(p);
        }
        // other holes stay where they are, also where this one closes or comes
        match self.changed(p) {
            Wanted::Material if self.others.may_open(p) => Wanted::Unsaid,
            Wanted::AsBefore(q)
                if q != p && (self.others.may_open(p) || self.others.may_open(q)) =>
            {
                Wanted::Unsaid
            }
            wanted => wanted,
        }
    }

    /// What the edit alone wants at a point near it
    fn changed(&self, p: V3) -> Wanted {
        let before = &self.tried.before;
        let wider = |feature: &Feature, radius: f64| match plain_row(feature) {
            Some(row) => Room::of(feature, row, before).resized(radius, p),
            None => Wanted::Unsaid,
        };
        match &self.change {
            Change::Resize { feature, radius } => wider(feature, *radius),
            Change::Push {
                by,
                round: Some(wall),
                ..
            } => match wall.kind() {
                FeatureKind::Hole { radius, .. } => wider(wall, radius - by),
                FeatureKind::Boss { radius, .. } => wider(wall, radius + by),
                _ => Wanted::Unsaid,
            },
            Change::Move { feature, by } => match feature.row() {
                Some(row) if is_all_of(feature, row) => {
                    Room::of(feature, row, before).moved(*by, p, &self.others)
                }
                _ => Wanted::Unsaid,
            },
            Change::Push { at, out, by, .. } if self.is_clear => pushed(*at, *out, *by, p),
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
        // and two bosses can start at one place
        let radius = match &self.change {
            Change::Resize { radius, .. } => Some(*radius),
            _ => radius_of(feature.kind()),
        };
        let gap = |f: &&Feature| {
            let other = radius_of(f.kind()).zip(radius);
            (f.at() - feature.at() - by).len() + other.map_or(0.0, |(a, b)| (a - b).abs())
        };
        let axis = feature.axis().map_or(V3::default(), Direction::vector);
        let is_near = |f: &&Feature| {
            let way = f.at() - feature.at() - by;
            (way - axis * way.dot(axis)).len() < 0.5 * by.len() + 0.1
        };
        let alike = all
            .iter()
            .filter(|f| same_sort(f.kind(), feature.kind()) && is_near(f));
        let Some(now) = alike.min_by(|a, b| gap(a).total_cmp(&gap(b))) else {
            // the triangles of a file tell no straight side of a slot that is narrower than a facet of
            // its round end
            match (self.source, feature.kind()) {
                (Source::File, FeatureKind::Slot { open: true, .. }) => v.is_one_way = true,
                _ => v.faults.push(format!("{what}: gone from the list")),
            }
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

fn radius_of(kind: FeatureKind) -> Option<f64> {
    match kind {
        FeatureKind::Hole { radius, .. } | FeatureKind::Boss { radius, .. } => Some(radius),
        _ => None,
    }
}

fn same_sort(a: FeatureKind, b: FeatureKind) -> bool {
    std::mem::discriminant(&a) == std::mem::discriminant(&b)
}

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
