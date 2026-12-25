//! Pairs of walls that lead down into each other, of which only the lowest needs a cut

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use super::between::Between;
use super::extent::Extents;
use super::sides::{Sides, Wall};
use super::{Pinch, PinchKind, PinchSearch, SAME, ThinPlace};
use crate::budget::{Limit, step};
use crate::ids::PointId;

/// Joins the pairs that lead down into each other, and keeps the lowest of each valley
pub(super) fn bottoms(
    sides: &Sides<'_>,
    pairs: HashMap<[Wall; 2], Between>,
    search: PinchSearch<'_>,
) -> Result<Vec<Pinch>, Limit> {
    let below = search.below;
    // in one order, whatever the table does. The lowest of each group comes first
    let mut pairs: Vec<Between> = pairs.into_values().collect();
    pairs.sort_by(|a, b| a.least.total_cmp(&b.least).then(a.walls.cmp(&b.walls)));
    let mut valleys = Valleys::new(sides, &pairs)?;
    let shown = valleys.shown(sides, &pairs);
    let mut out: Vec<Option<Pinch>> = vec![None; pairs.len()];
    let reaches: Vec<[f64; 2]> = pairs.iter().map(|p| p.reach(sides, below)).collect();
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &[from, to]) in reaches.iter().enumerate() {
        let bottom = valleys.bottom_of(i);
        members.entry(bottom).or_default().push(i);
        // the bottom itself comes before all that lead to it only within its group, so it is made
        // by whoever comes first
        let pinch = out[bottom].get_or_insert_with(|| {
            let lowest = &pairs[shown[bottom]];
            lowest.pinch(sides, below, lowest.kind(sides))
        });
        pinch.reach = [pinch.reach[0].min(from), pinch.reach[1].max(to)];
    }
    for (i, pair) in pairs.iter().enumerate() {
        if let Some(pinch) = &mut out[valleys.bottom_of(i)]
            && !matches!(pinch.kind, PinchKind::Tip | PinchKind::Floor)
        {
            add_beside(sides, pair, search, pinch);
        }
    }
    let mut extents = Extents::new(sides, &pairs, &reaches, search);
    for (bottom, pinch) in out.iter_mut().enumerate() {
        let Some(pinch) = pinch else { continue };
        pinch.extent = match pinch.kind {
            PinchKind::Upright | PinchKind::Floor => continue,
            PinchKind::Tip => extents.of_ridge(&members[&bottom])?,
            PinchKind::Waist | PinchKind::Edge => extents.of_waist(&members[&bottom])?,
        };
    }
    let mut out: Vec<Pinch> = out.into_iter().flatten().collect();
    for pinch in &mut out {
        let from = pinch.place.at.z;
        let far = |p: &ThinPlace| (p.at.z - from).abs();
        pinch
            .beside
            .sort_by(|a, b| far(a).total_cmp(&far(b)).then(b.at.z.total_cmp(&a.at.z)));
    }
    // a way down along a ridge can lead from where it stands on something to where it ends in air
    for (i, pair) in pairs.iter().enumerate().filter(|(_, p)| p.is_foot(sides)) {
        let foot = pair.pinch(sides, below, PinchKind::Waist);
        out.push(Pinch {
            reach: reaches[i],
            extent: extents.of_waist(&[i])?,
            ..foot
        });
    }
    Ok(out)
}

/// Keeps the thinnest place at each of the heights beside a pinch that a pair of it has
fn add_beside(sides: &Sides<'_>, pair: &Between, search: PinchSearch<'_>, pinch: &mut Pinch) {
    let [low, high] = pair.heights;
    let middle = pinch.place.at.z;
    for height in search
        .beside
        .iter()
        .flat_map(|far| [middle + far, middle - far])
    {
        if height <= low || height >= high {
            continue;
        }
        let place = pair.place(sides, height);
        if place.width >= search.below {
            continue;
        }
        match pinch.beside.iter_mut().find(|p| p.at.z == height) {
            Some(known) if place.width < known.width => *known = place,
            Some(_) => {}
            None => pinch.beside.push(place),
        }
    }
}

/// Which pair each one leads to
struct Valleys {
    /// Pairs of one width that touch are one group, which its lowest number stands for
    group: Vec<usize>,
    /// Where each group goes on
    down: Vec<Option<usize>>,
}

/// The pairs whose walls touch the same two places, by their numbers. Those go from thin to wide
///
/// Hundreds of facets can meet at one corner, as at the top of a dome, and every pair of them asks
/// for all others. So they are kept together, and nothing goes through all of them for each pair
#[derive(Default)]
struct Meeting {
    walls: Meet,
    crests: Meet,
}

#[derive(Default)]
struct Meet {
    pairs: Vec<usize>,
    /// Up to here, each one is in a group with the next one if their widths allow it
    joined: usize,
}

impl Valleys {
    /// The pairs go from thin to wide
    fn new(sides: &Sides<'_>, pairs: &[Between]) -> Result<Self, Limit> {
        let mut by_wall: HashMap<Wall, Vec<usize>> = HashMap::new();
        for (i, pair) in pairs.iter().enumerate() {
            for wall in pair.walls {
                by_wall.entry(wall).or_default().push(i);
            }
        }
        let mut out = Self {
            group: (0..pairs.len()).collect(),
            down: vec![None; pairs.len()],
        };
        let mut at_corners: HashMap<[PointId; 2], Meeting> = HashMap::new();
        let mut lower: Vec<(usize, usize)> = Vec::new();
        for (i, pair) in pairs.iter().enumerate() {
            for height in pair.lowest_heights(sides) {
                let near = sides.near(pair.walls, height);
                let [first, second] =
                    [0, 1].map(|k| sides.touching(pair.walls[k], near.ends[k].at_height(height)));
                let meet = || Meeting::of(pairs, &by_wall, &first.walls, &second.walls);
                let mut alone;
                let meeting = match (first.corner, second.corner) {
                    (Some(a), Some(b)) => match at_corners.entry([a, b]) {
                        Entry::Occupied(known) => known.into_mut(),
                        Entry::Vacant(new) => new.insert(meet()?),
                    },
                    _ => {
                        alone = meet()?;
                        &mut alone
                    }
                };
                let same = if pair.is_wall {
                    &mut meeting.walls
                } else {
                    &mut meeting.crests
                };
                for (a, b) in same.join_like(pairs, pair.least) {
                    out.join(a, b);
                }
                lower.extend(meeting.lowest_for(pairs, pair).map(|j| (i, j)));
            }
        }
        for (i, j) in lower {
            let (from, to) = (out.group_of(i), out.group_of(j));
            // a crest goes on into a wall of the same width, and all others only down, so no way
            // comes back to where it was
            let goes_down =
                pairs[to].least < pairs[from].least || pairs[to].is_wall && !pairs[from].is_wall;
            let is_better = |now: usize| pairs[to].least < pairs[now].least;
            if goes_down && from != to && out.down[from].is_none_or(is_better) {
                out.down[from] = Some(to);
            }
        }
        Ok(out)
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.group_of(a), self.group_of(b));
        self.group[a.max(b)] = a.min(b);
    }

    fn group_of(&mut self, of: usize) -> usize {
        let mut at = of;
        while self.group[at] != at {
            self.group[at] = self.group[self.group[at]];
            at = self.group[at];
        }
        at
    }

    /// The pair that shows what each group is, by the first of the group. Where a ridge ends in air
    /// at one place and stands on something at another, that is one that stands
    fn shown(&mut self, sides: &Sides<'_>, pairs: &[Between]) -> Vec<usize> {
        let mut out: Vec<usize> = (0..pairs.len()).collect();
        // the first of a group comes before all others. Only what closes can end in air
        for (i, pair) in pairs
            .iter()
            .enumerate()
            .take_while(|(_, p)| p.least <= SAME)
        {
            let group = self.group_of(i);
            if out[group] == group && !pair.ends_in_air(sides) {
                out[group] = i;
            }
        }
        out
    }

    fn bottom_of(&mut self, of: usize) -> usize {
        let mut at = self.group_of(of);
        while let Some(next) = self.down[at] {
            at = next;
        }
        at
    }
}

impl Meeting {
    fn of(
        pairs: &[Between],
        by_wall: &HashMap<Wall, Vec<usize>>,
        first: &[Wall],
        second: &[Wall],
    ) -> Result<Self, Limit> {
        let second: HashSet<Wall> = second.iter().copied().collect();
        let mut all: Vec<usize> = Vec::new();
        for wall in first {
            let own = by_wall.get(wall).map_or(&[][..], Vec::as_slice);
            step(own.len())?;
            all.extend(own.iter().copied().filter(|&j| {
                let [one, two] = pairs[j].walls;
                second.contains(if one == *wall { &two } else { &one })
            }));
        }
        all.sort_unstable();
        all.dedup();
        let mut out = Self::default();
        for j in all {
            let meet = if pairs[j].is_wall {
                &mut out.walls
            } else {
                &mut out.crests
            };
            meet.pairs.push(j);
        }
        Ok(out)
    }

    /// The thinnest wall and the thinnest crest that a pair can go on into without getting wider. A
    /// wall goes on only into a wall
    fn lowest_for(&self, pairs: &[Between], pair: &Between) -> impl Iterator<Item = usize> {
        let wall = self.walls.pairs.first();
        let crest = self.crests.pairs.first().filter(|_| !pair.is_wall);
        let goes_on = move |j: &usize| pairs[*j].least <= pair.least + SAME;
        wall.into_iter().chain(crest).copied().filter(goes_on)
    }
}

impl Meet {
    /// Pairs that follow each other among those that are as wide as this one. Each comes only once,
    /// as the widths that are asked for only rise
    fn join_like(&mut self, pairs: &[Between], width: f64) -> impl Iterator<Item = (usize, usize)> {
        let from = self
            .pairs
            .partition_point(|&j| pairs[j].least < width - SAME);
        let to = self
            .pairs
            .partition_point(|&j| pairs[j].least <= width + SAME);
        let from = from.max(self.joined);
        self.joined = from.max(to.saturating_sub(1));
        (from + 1..to).map(move |k| (self.pairs[k - 1], self.pairs[k]))
    }
}
