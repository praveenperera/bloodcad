//! Corners where the pressed walls of two parts meet, in which a wider ball may fit

use super::patch::Patch;
use super::{Look, ROUNDING, Search};
use crate::ball::facet_gap2;
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::bulge::across_line;
use crate::ids::{Id, Triangle};
use crate::vector::{ORIGIN, V3};

/// How much farther from the walls of a corner a ball may reach than the limit, as a share of it. A
/// corner of skins that are exactly as thick as the limit would need patches without end otherwise
const CORNER_SLACK: f64 = 0.0075;

/// The sharpest corner of pressed walls has 60 degrees, as in a peg with three sides. This is the
/// cosine between the directions of its walls, with room for rounding. Between walls that are closer
/// to being opposite, a ball counts, as in a skin
///
/// How much wider a ball may be is computed for each corner. The middle of a ball of radius r is at
/// least r away from each wall and has to go at most D - r farther from each, with D being the limit
/// and its slack. The shortest way that does so is F (D - r) long, where F is that of a step of 1, so
/// a ball that ends before has 2 r < 2 D F / (1 + F). F is the root of 2 for two walls at a right
/// angle, the root of 3 for three, and 2 for two walls at 60 degrees
const SHARPEST: f64 = -0.501;

/// F in the narrowest corner that is one, with room for rounding. It is the root of 5 for two walls
/// at 60 degrees with a floor that is square to both, where a ball is 39.2 percent wider at most.
/// Three walls that all lean toward each other leave more room, up to nearly twice the limit in
/// front of the point of a spike, and a ball counts there
const NARROWEST: f64 = 2.24;

/// Walls that turn by less than 35 degrees from each other are on one side of a corner, like the
/// facets of a round wall, as the cosine between their directions. No peg with equal sides turns by
/// this much, so rounding does not decide about one
const SAME_SIDE: f64 = 0.82;

/// Walls that turn by less than 20 degrees make no corner, as the cosine between their directions. A
/// ball between them is at most 0.8 percent wider than their skin, and it counts
const FLATTEST: f64 = 0.94;

/// A flat wall that a ball is next to
#[derive(Clone, Copy)]
struct Wall {
    /// Points into the material and has length one
    inward: V3,
    /// Where its plane lies along that direction
    from: f64,
}

impl Wall {
    fn is_same(&self, other: &Self) -> bool {
        (self.inward - other.inward).len() < 1e-6 && (self.from - other.from).abs() < 1e-5
    }

    fn height(&self, p: V3) -> f64 {
        p.dot(self.inward) - self.from
    }
}

/// What a search leaves out next to pressed walls
#[derive(Clone, Copy)]
pub(super) struct LeftOut {
    /// The largest radius that walls as deep as the limit leave room for there, in mm
    pub(super) most: f64,
    /// The middle of a ball there
    pub(super) corner: V3,
}

impl Search<'_> {
    /// Whether a ball that is wider than the limit counts at none of the places of a patch, as they
    /// are all in one corner of pressed walls
    ///
    /// Farther than the limit from all of the walls, there is the corner of the other part, with
    /// walls that are pressed as deep as they may. A ball counts when it reaches a place there. All
    /// such places that the balls of the patch can reach are outside of the material, so a ball that
    /// counts would be cut by the surface
    pub(super) fn is_in_corner(&mut self, patch: &Patch) -> Result<Option<LeftOut>, Limit> {
        let walls = self.corner_at(patch)?;
        let Some(around) = patch.around_ways().filter(|_| !walls.is_empty()) else {
            return Ok(None);
        };
        // for a step of one from each wall
        let far = way_beyond(&walls.iter().map(|w| (w.inward, 1.0)).collect::<Vec<_>>());
        let Some(far) = far.map(V3::len).filter(|&far| far <= NARROWEST) else {
            return Ok(None);
        };
        let deep = self.pressed_by();
        let to_beyond = |middle: V3| {
            let missing = walls.iter().map(|w| (w.inward, deep - w.height(middle)));
            way_beyond(&missing.collect::<Vec<_>>())
        };
        let most = deep * far / (1.0 + far);
        let ends = [self.radius, most];
        let ways = around.iter().flat_map(|&w| ends.map(|radius| w * radius));
        let middles: Vec<V3> = ways
            .flat_map(|w| patch.at.iter().map(move |&p| p + w))
            .collect();
        // one place beyond the walls, and a box around it and all balls that lies along the patch
        let (way, middle) = (patch.way().0, patch.middle());
        let place = middle + way * most;
        let Some(beyond) = to_beyond(place) else {
            return Ok(None);
        };
        let place = place + beyond;
        let long = patch.longest();
        let long = long - way * long.dot(way);
        let (long, aside) = if long.len() > ROUNDING {
            (long.unit(), way.cross(long.unit()))
        } else {
            across_line(way)
        };
        let mut bounds = Bounds::point(place);
        let mut planes: Vec<(V3, f64)> = walls
            .iter()
            .map(|w| (w.inward, w.from + deep - ROUNDING))
            .collect();
        for &p in &middles {
            bounds = bounds.join(Bounds::point(p).grown(most));
        }
        for along in [way, long, aside] {
            for along in [along, -along] {
                let least = middles.iter().map(|p| p.dot(along) - most);
                planes.push((along, least.fold(place.dot(along), f64::min) - ROUNDING));
            }
        }
        self.find_near(bounds, ROUNDING);
        step(self.near.len())?;
        for &t in &self.near {
            if meets(self.solid.triangle(Triangle::new(t as usize)), &planes) {
                return Ok(None);
            }
        }
        let is_outside = self.around.winding(place, &mut self.stack) < 0.5;
        Ok(is_outside.then(|| LeftOut {
            most,
            corner: middle + way * most,
        }))
    }

    /// Cuts a patch whose middle is in a corner while not all of it is, where the corner ends
    pub(super) fn cut_at_end(&mut self, patch: &Patch) -> Result<Look, Limit> {
        let (way, middle) = (patch.way().0, patch.middle());
        let mut is_out = |at: V3| {
            let there = Patch::new(vec![at], vec![way]);
            self.is_in_corner(&there).map(|found| found.is_none())
        };
        let mut out = None;
        for &p in &patch.at {
            if is_out(p)? {
                out = Some(p);
                break;
            }
        }
        let Some(out) = out else {
            let straight = Patch::new(patch.at.clone(), vec![way]);
            return Ok(Look::Cut(if self.is_in_corner(&straight)?.is_some() {
                patch.cut_ways()
            } else {
                patch.cut_longest()
            }));
        };
        if patch.at.len() < 3 {
            return Ok(Look::Cut(patch.cut_longest()));
        }
        // it ends across a wall or along all of them, which a step in only one of these ways tells
        let walls = self.corner_at(&Patch::new(vec![middle], vec![way]))?;
        let across = walls
            .iter()
            .map(|w| w.inward - way * w.inward.dot(way))
            .fold(ORIGIN, |a, b| if b.len() > a.len() { b } else { a })
            .unit();
        let step = across * (out - middle).dot(across);
        let there = Patch::new(vec![middle + step], vec![way]);
        let along = if self.is_in_corner(&there)?.is_none() {
            across
        } else {
            way.cross(across)
        };
        Ok(Look::Cut(patch.cut_along(along)))
    }

    /// The pressed walls that all places of a patch are next to, when they make a corner. None
    /// otherwise, which is an empty list
    fn corner_at(&mut self, patch: &Patch) -> Result<Vec<Wall>, Limit> {
        let way = patch.way().0;
        let deep = self.pressed_by();
        let places = patch.at.iter().copied().chain([patch.middle()]);
        let mut walls: Option<Vec<Wall>> = None;
        for p in places {
            let at = p + way * self.radius;
            // in a sharp corner, a ball next to one wall may be farther from the other one
            let Some(mut there) = self.walls_at(at, 2.0 * deep)? else {
                return Ok(Vec::new());
            };
            if let Some(walls) = &walls {
                there.retain(|w| walls.iter().any(|x| x.is_same(w)));
            }
            // the end of a peg only makes a ball next to it smaller, so it needs no skin of its own
            let there = self.pressed_ones(at, &there, deep);
            let turns = |w: &Wall, x: &Wall| w.inward.dot(x.inward);
            let pairs = || {
                let each = there.iter().enumerate();
                each.flat_map(|(i, w)| there[i + 1..].iter().map(move |x| turns(w, x)))
            };
            let is_corner = pairs().any(|t| t < FLATTEST) && pairs().all(|t| t >= SHARPEST);
            if !is_corner {
                return Ok(Vec::new());
            }
            walls = Some(there);
        }
        Ok(walls.unwrap_or_default())
    }

    /// How deep the walls of a corner may be pressed, in mm
    fn pressed_by(&self) -> f64 {
        2.0 * self.radius * (1.0 + CORNER_SLACK)
    }

    /// The flat walls straight below a place inside, no farther than `far`. None when two of them
    /// are opposite to each other, which makes no corner
    fn walls_at(&mut self, at: V3, far: f64) -> Result<Option<Vec<Wall>>, Limit> {
        self.find_near(Bounds::point(at), far);
        step(self.near.len())?;
        let mut walls: Vec<Wall> = Vec::new();
        for &t in &self.near {
            let t = Triangle::new(t as usize);
            let corners = self.solid.triangle(t);
            let inward = self.inward[t];
            let from = corners[0].dot(inward);
            let height = at.dot(inward) - from;
            if !(-ROUNDING..=far).contains(&height)
                || facet_gap2(at, corners).sqrt() > height + ROUNDING
            {
                continue;
            }
            let wall = Wall { inward, from };
            if walls.iter().any(|w| w.is_same(&wall)) {
                continue;
            }
            if walls.iter().any(|w| w.inward.dot(inward) < SHARPEST) {
                return Ok(None);
            }
            walls.push(wall);
        }
        Ok(Some(walls))
    }

    /// Those of the walls of a corner that are a skin of their own which is no thicker than `deep`:
    /// away from the others there is material close to it, and none farther in
    ///
    /// `at` is in the corner
    fn pressed_ones(&mut self, at: V3, walls: &[Wall], deep: f64) -> Vec<Wall> {
        let mut is_pressed = |wall: &Wall| {
            let mut far: Vec<Wall> = Vec::new();
            for w in walls {
                if w.inward.dot(wall.inward) < SAME_SIDE
                    && far.iter().all(|f| f.inward.dot(w.inward) < SAME_SIDE)
                {
                    far.push(*w);
                }
            }
            let mut is_inside = |height: f64| {
                let wanted: Vec<(V3, f64)> = [(wall, height)]
                    .into_iter()
                    .chain(far.iter().map(|w| (w, 2.0 * deep)))
                    .map(|(w, high)| (w.inward, high - (at.dot(w.inward) - w.from)))
                    .collect();
                let way = way_by(&wanted)?;
                Some(self.around.winding(at + way, &mut self.stack) > 0.5)
            };
            is_inside(deep / 2.0) == Some(true) && is_inside(deep) == Some(false)
        };
        walls.iter().copied().filter(|w| is_pressed(w)).collect()
    }
}

/// The shortest way that goes so far along each of up to three directions
fn way_by(wanted: &[(V3, f64)]) -> Option<V3> {
    match *wanted {
        [(a, x)] => Some(a * x),
        [(a, x), (b, y)] => {
            let dot = a.dot(b);
            let wide = 1.0 - dot * dot;
            (wide > 1e-6).then(|| a * ((x - dot * y) / wide) + b * ((y - dot * x) / wide))
        }
        [(a, x), (b, y), (c, z)] => {
            let volume = a.dot(b.cross(c));
            let sum = b.cross(c) * x + c.cross(a) * y + a.cross(b) * z;
            (volume.abs() > 1e-6).then(|| sum * (1.0 / volume))
        }
        _ => None,
    }
}

/// The shortest way to a place that is farther than the limit from all walls. For each wall, there is
/// the direction away from it and how much is missing to the limit. None when nobody found it, as for
/// three walls that nearly share a line
///
/// Two or three walls decide it. Leaving the others out only makes the way shorter, so the longest
/// one of all choices is right when it gets past all walls
pub(super) fn way_beyond(missing: &[(V3, f64)]) -> Option<V3> {
    let mut longest = ORIGIN;
    let mut offer = |way: V3| {
        if way.len() > longest.len() {
            longest = way;
        }
    };
    for (i, &(a, x)) in missing.iter().enumerate() {
        offer(a * x.max(0.0));
        for (j, &(b, y)) in missing.iter().enumerate().skip(i + 1) {
            // how much of each direction the shortest way takes, which cannot be less than nothing
            let dot = a.dot(b);
            let wide = 1.0 - dot * dot;
            if wide < 1e-9 {
                continue;
            }
            let (s, t) = ((x - dot * y) / wide, (y - dot * x) / wide);
            if s >= 0.0 && t >= 0.0 {
                offer(a * s + b * t);
            }
            // the same for three walls
            for &(c, z) in &missing[j + 1..] {
                let volume = a.dot(b.cross(c));
                if volume.abs() < 1e-6 {
                    continue;
                }
                let (bc, ca, ab) = (b.cross(c), c.cross(a), a.cross(b));
                let way = (bc * x + ca * y + ab * z) * (1.0 / volume);
                if [bc, ca, ab].iter().all(|n| way.dot(*n) * volume >= 0.0) {
                    offer(way);
                }
            }
        }
    }
    let is_past = |&(a, x): &(V3, f64)| longest.dot(a) >= x - ROUNDING / 2.0;
    missing.iter().all(is_past).then_some(longest)
}

/// Whether a triangle has a place that is on the inner side of all planes, each with the direction to
/// that side and where it lies along it
fn meets(corners: [V3; 3], planes: &[(V3, f64)]) -> bool {
    let is_past = |&(n, from): &(V3, f64)| corners.iter().all(|c| c.dot(n) < from);
    if planes.iter().any(is_past) {
        return false;
    }
    let mut rest = corners.to_vec();
    for &(n, from) in planes {
        let height = |p: V3| p.dot(n) - from;
        let mut kept = Vec::with_capacity(rest.len() + 1);
        for (i, &p) in rest.iter().enumerate() {
            let q = rest[(i + 1) % rest.len()];
            let (x, y) = (height(p), height(q));
            if x >= 0.0 {
                kept.push(p);
            }
            if (x >= 0.0) != (y >= 0.0) {
                kept.push(p + (q - p) * (x / (x - y)));
            }
        }
        if kept.is_empty() {
            return false;
        }
        rest = kept;
    }
    true
}
