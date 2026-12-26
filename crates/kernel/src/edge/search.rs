//! The search for the largest size that works, after the one that was asked for did not

use std::f64::consts::PI;

use crate::edge::error::{EdgeTrouble, LargestEdge, NoEdgeRoom};
use crate::edge::narrow::{GroupId, TightSpot, narrowest};
use crate::edge::order::both_sides;
use crate::edge::walk::midway;
use crate::edge::wish::{EdgeWish, Measure, thousandths};
use crate::edge::work::{EdgeForm, EdgeShape};
use crate::ids::{Id, Side, Table};
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::vector::{V3, v3};

/// The work of all tries together, in triangles of the solid that a try copies. It was about 2
/// seconds of the first engine, and stays so that both name the same sizes
const SEARCH_WORK: usize = 130_000;
/// A facet of a new round, along one side, is as much work as this many triangles, and what goes
/// around it as much as `SIDE_FACETS` more
const FACET_WORK: usize = 8;
const SIDE_FACETS: usize = 4;
/// A corner where inner and outer edges meet is as much work as this many triangles
const MIXED_WORK: usize = 60_000;

pub(super) struct EdgeSearch<'a> {
    solid: &'a Solid,
    sides: &'a [Side],
    wish: &'a EdgeWish,
    tolerance: Tolerance,
    /// The whole edges, in groups that go on without a corner. Never empty
    groups: Table<GroupId, Vec<Side>>,
    /// The work that it may still do, so that a refusal does not take much longer than the build
    /// itself
    left: usize,
}

/// What a search found
pub(super) struct Found {
    pub(super) spot: TightSpot,
    pub(super) largest: LargestEdge,
}

/// The largest size that works, and the smallest one that failed
struct Largest {
    size: LargestEdge,
    failed: EdgeWish,
}

/// One percent of a number of hundredths, or one of them
fn one_percent(n: u64) -> u64 {
    if n < 200 { 1 } else { n / 100 }
}

fn hundredths(n: u64) -> f64 {
    n as f64 / 100.0
}

impl<'a> EdgeSearch<'a> {
    pub(super) fn new(
        solid: &'a Solid,
        sides: &'a [Side],
        wish: &'a EdgeWish,
        tolerance: Tolerance,
    ) -> Self {
        Self {
            solid,
            sides,
            wish,
            tolerance,
            groups: solid.edge_groups(sides),
            left: SEARCH_WORK,
        }
    }

    /// The same search with as much time as it takes
    pub(super) fn patient(self) -> Self {
        Self {
            left: usize::MAX,
            ..self
        }
    }

    pub(super) fn refusal(mut self) -> NoEdgeRoom {
        let Found { spot, largest } = self.limit();
        NoEdgeRoom {
            place: v3(
                thousandths(spot.at.x),
                thousandths(spot.at.y),
                thousandths(spot.at.z),
            ),
            why: spot.why,
            largest,
        }
    }

    /// Whether a size works on these sides, or `None` when to try it would take too long
    pub(super) fn works(&mut self, sides: &[Side], wish: &EdgeWish) -> Option<bool> {
        let Ok(form) = wish.form(self.solid, sides) else {
            return Some(false);
        };
        self.left = self.left.checked_sub(self.work_of(sides, &form))?;
        Some(form.built(self.solid, sides, self.tolerance).is_ok())
    }

    /// About how much work it is to build this, in triangles of the solid that it copies
    fn work_of(&self, sides: &[Side], form: &EdgeForm) -> usize {
        let s = self.solid;
        let radius = match form {
            EdgeForm::All(EdgeShape::Flat { .. }) => 0.0,
            EdgeForm::All(EdgeShape::Round(stops)) => {
                stops.iter().map(|x| x.radius).fold(0.0, f64::max)
            }
            EdgeForm::Each(radii) => radii.iter().flatten().copied().fold(0.0, f64::max),
        };
        let facets = if radius > 0.0 {
            self.tolerance.facets(radius, 0.5 * PI)
        } else {
            1
        };
        let whole = s.whole_edges(sides);
        let mixed = form.mixed_corners(s, &both_sides(s, &whole)).len();
        s.triangle_count() + FACET_WORK * (facets + SIDE_FACETS) * whole.len() + MIXED_WORK * mixed
    }

    fn narrowest(&self, wish: &EdgeWish, skipped: &[GroupId]) -> Option<TightSpot> {
        narrowest(self.solid, &self.groups, wish, skipped)
    }

    /// The largest size that works on all edges, and what is in the way of a larger one
    pub(super) fn limit(&mut self) -> Found {
        let first = self.narrowest(self.wish, &[]);
        let share = first.map_or(1.0, |spot| spot.share);
        let Largest { size, failed } = match self.wish {
            EdgeWish::Round(asked) => {
                self.most_that_works(Measure::Radius { asked: *asked }, share)
            }
            EdgeWish::Flat(asked) => {
                self.most_that_works(Measure::Chamfer { asked: *asked }, share)
            }
            EdgeWish::Stops(_) => self.most_that_works(Measure::Every, share),
            EdgeWish::Each(radii) => {
                // only the radius at the spot gets smaller, if that is enough
                let at_spot = first.and_then(|spot| {
                    let own = self.groups[spot.group].iter().filter_map(|&h| radii[h]);
                    own.reduce(f64::max)
                });
                at_spot
                    .map(|asked| self.most_that_works(Measure::InPlaceOf { asked }, share))
                    .filter(|one| one.size != LargestEdge::NotFound)
                    .unwrap_or_else(|| self.most_that_works(Measure::Every, share))
            }
        };
        // a place that has room for the size that just failed is not the one that limits it
        let spot = self
            .limiting(&failed)
            .or_else(|| first.filter(|_| size == LargestEdge::Unsure))
            .unwrap_or_else(|| self.unseen(&failed));
        Found {
            spot,
            largest: size,
        }
    }

    /// The place that stops this size, if one is seen
    ///
    /// The look at the faces can be wrong about an edge, for example where the work goes on beyond
    /// the end of a face. So the edge also has to fail alone, as long as there is time to try it
    fn limiting(&mut self, wish: &EdgeWish) -> Option<TightSpot> {
        let mut cleared = Vec::new();
        while let Some(spot) = self.narrowest(wish, &cleared) {
            if spot.why == EdgeTrouble::Together || self.groups.len() == 1 {
                return Some(spot);
            }
            let alone = self.groups[spot.group].clone();
            if self.works(&alone, wish) != Some(true) {
                return Some(spot);
            }
            cleared.push(spot.group);
        }
        None
    }

    /// Tries whole hundredths below the size that was asked for, so that the one that it names is
    /// short and has been built. It begins at the share of the size that should fit
    fn most_that_works(&mut self, measure: Measure, share: f64) -> Largest {
        let asked = measure.asked();
        // `low` works, unless it is 0, and `high` does not
        let mut low = 0_u64;
        let mut high = (asked * 100.0 - 1e-6).ceil().max(1.0) as u64;
        let mut failed = self.wish.clone();
        let mut guess = Some((asked * share * 100.0 + 1e-6).floor().max(0.0) as u64);
        while high - low > one_percent(low) {
            let n = guess
                .filter(|&g| g > low && g < high)
                .unwrap_or(u64::midpoint(low, high));
            let wish = self.wish.with(measure, hundredths(n));
            match self.works(self.sides, &wish) {
                None => break,
                Some(true) => {
                    low = n;
                    // just above a good guess nothing works
                    guess = (guess == Some(n)).then(|| n + one_percent(n));
                }
                Some(false) => {
                    high = n;
                    failed = wish;
                    guess = None;
                }
            }
        }
        let size = if low > 0 {
            measure.largest(hundredths(low))
        } else if high > 1 {
            LargestEdge::Unsure
        } else {
            LargestEdge::NotFound
        };
        Largest { size, failed }
    }

    /// A place on the edges that stop a size, when nothing is seen in its way
    ///
    /// Two edges that work alone and not together stop each other
    fn unseen(&mut self, wish: &EdgeWish) -> TightSpot {
        let s = self.solid;
        // when that takes too long, any of the edges stands for all
        let found = if self.groups.len() > 1 {
            self.tight_groups(wish).unwrap_or_default()
        } else {
            Vec::new()
        };
        let group = found.first().copied().unwrap_or(GroupId::new(0));
        let first = &self.groups[group];
        let mut spot = TightSpot {
            at: s.chain_middle(first),
            why: EdgeTrouble::NotSeen,
            share: 1.0,
            group,
        };
        if let &[_, second, ..] = &found[..] {
            spot.why = EdgeTrouble::Together;
            let points_of = |group: &'_ [Side]| {
                let ends = |&h: &Side| [s.corners()[h], s.corners()[h.after()]];
                group.iter().flat_map(ends).collect::<Vec<_>>()
            };
            let others = points_of(&self.groups[second]);
            let shared = points_of(first).into_iter().rfind(|p| others.contains(p));
            if let Some(p) = shared {
                spot.at = s.points()[p];
            }
        }
        spot
    }

    /// A few groups that do not work without each other, when all of them together do not
    ///
    /// The last group of the shortest start of the list that fails is one of them. The groups before
    /// it are searched again together with those found. Gives `None` when that takes too long
    fn tight_groups(&mut self, wish: &EdgeWish) -> Option<Vec<GroupId>> {
        let mut found: Vec<GroupId> = Vec::new();
        let mut rest = self.groups.len();
        loop {
            let own: Vec<Side> = found
                .iter()
                .flat_map(|&i| self.groups[i].iter().copied())
                .collect();
            if rest == 0 || !found.is_empty() && !self.works(&own, wish)? {
                return Some(found);
            }
            // the first `low` groups work and the first `high` do not
            let (mut low, mut high) = (0, rest);
            while high - low > 1 {
                let middle = usize::midpoint(low, high);
                let mut some = own.clone();
                some.extend(self.groups.iter().take(middle).flatten());
                if self.works(&some, wish)? {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            rest = high - 1;
            found.push(GroupId::new(rest));
        }
    }
}

impl Solid {
    /// The sides in groups that go on without a corner
    fn edge_groups(&self, sides: &[Side]) -> Table<GroupId, Vec<Side>> {
        let mut seen = Table::filled(self.corners().len(), false);
        let mut out = Table::default();
        for &h in sides {
            if seen[h] {
                continue;
            }
            let group = self.whole_edges(&[h]);
            for &k in &group {
                seen[k] = true;
                seen[self.pair()[k]] = true;
            }
            out.push(group);
        }
        out
    }

    /// The middle of the longest side of a chain
    fn chain_middle(&self, chain: &[Side]) -> V3 {
        let mut longest = chain[0];
        for &h in chain {
            if self.side_length(h) > self.side_length(longest) {
                longest = h;
            }
        }
        midway(self.corner(longest), self.corner(longest.after()))
    }
}
