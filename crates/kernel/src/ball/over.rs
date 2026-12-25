//! Whether a solid holds a ball that is wider than a limit, with a proof when it does not
//!
//! A ball inside can shrink toward the nearest place of the surface until it is only a little wider
//! than the limit, and it still touches the surface there. That place is on a facet, on an edge that
//! bends into the material or on a tip that points into it, and the middle of the ball lies straight
//! inward from it. So only these places are searched, and not the space inside
//!
//! A patch of such places is done when a single reason holds for all of it, and is cut in two
//! otherwise. The distance to a triangle is a convex function, so its largest value over a patch is
//! at a corner of the patch. Hence nothing is sampled, and every answer is a proof up to rounding
//!
//! A ball that fits can also slide in any one direction until the surface stops it. So only the
//! places that face this direction are searched, and it is chosen so that the slowest ones do not

mod corner;
mod patch;
#[cfg(test)]
mod tests;

use self::corner::LeftOut;
use self::patch::Patch;
use crate::ball::{InnerBall, facet_gap2};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::bulge::across_line;
use crate::gap::triangle_gap2;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::nearest::closest_on_triangle;
use crate::solid::Solid;
use crate::tree::BoxTree;
use crate::vector::{ORIGIN, V3, v3};
use crate::winding::Surrounding;

/// Whether a solid holds a ball that is wider than a limit
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BallOver {
    /// Proven: no ball inside has a larger radius than this, which is the one that was asked about,
    /// rounded up by 0.000002 mm
    Nowhere {
        /// In mm
        most: f64,
    },
    /// The same for all places but the corners of pressed walls, which only
    /// [`PressedCorners::LeaveOut`] gives. A ball is no larger than the walls leave room for there
    OnlyInCorners {
        /// The largest radius of a ball anywhere else, in mm
        elsewhere: f64,
        /// The largest radius that is possible in the corners that were left out, in mm. Nobody
        /// looked whether there is such a ball
        most: f64,
        /// Where that corner is
        corner: V3,
    },
    /// This one is
    Found(InnerBall),
    /// The search ended before it knew. This is the middle of a place that is left
    Unclear(V3),
}

/// What counts in the corners where walls meet, when the limit is for how deep two parts are pressed
/// into each other
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressedCorners {
    /// A ball in a corner counts like any other one
    Count,
    /// A ball counts when it reaches farther than the limit from all the walls that it is next to
    ///
    /// Two skins that are as thick as the limit and meet at a right angle leave room for a ball that
    /// is 17 percent wider, and three of them for one that is 27 percent wider. With what the search
    /// needs to end, 18 and 28 percent pass there. It is less at wider angles and more at sharper
    /// ones, up to 34 percent between two walls at 60 degrees, and up to 40 percent where a floor
    /// that is square to both meets them. All other balls count in full: next to one wall, between
    /// opposite ones, between those that meet at less than 60 degrees, and in front of a point whose
    /// walls leave more room than that, such as that of a spike with three sides. A wall
    /// that is not pressed by at most the limit beside the corner makes no corner, such as the end of
    /// a peg or the side of a tooth
    LeaveOut,
}

/// Balls whose radius is larger than the limit by less than this are not looked for, in mm. It is no
/// measured number. It makes up for [`ROUNDING`] and three things that are a quarter of this each at
/// most: edges that bend by so little that the middle of a ball moves by less than that, places
/// that a ball grazes on its way without being stopped, and patches that are smaller than that
const LOOSE: f64 = 1e-6;

/// More than the rounding of a distance, in mm. A coordinate up to 10 m from the origin is rounded by
/// 0.000000000002 mm, and a distance takes some ten steps with such numbers
const ROUNDING: f64 = 1e-9;

/// How much of the limit fits where a corner is told, at least
const NEARLY: f64 = 0.99;

/// A search ends after so many patches, and there are up to three of them. The slowest answer in the
/// tests takes 0.2 seconds, for skins that are exactly as deep as the limit
const MOST_PATCHES: usize = 30_000;

/// Every so many cuts, a patch is cut across its longest side, whatever is in the way of the ball
const PLAIN_CUT: u32 = 8;

const AXES: [V3; 3] = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];

impl Solid {
    /// Whether a ball fits inside that is wider than one of this radius
    ///
    /// In contrast to [`widest_ball`](Self::widest_ball), which finds a wide ball and may miss a
    /// wider one, it proves that there is none
    ///
    /// Fails only when the budget is used up
    pub fn ball_over(&self, radius: f64, corners: PressedCorners) -> Result<BallOver, Limit> {
        let size = self.bounds().size();
        if radius >= size.x.min(size.y).min(size.z) / 2.0 {
            return Ok(BallOver::Nowhere {
                most: radius + 2.0 * LOOSE,
            });
        }
        let radius = radius.max(0.0);
        let mut search = Search::new(self, radius);
        let found = search.run(Places::Facing(search.slide()))?;
        // most solids have no ball that is any wider, so nobody has to know where their corners are
        if corners == PressedCorners::Count || !matches!(found, BallOver::Found(_)) {
            return Ok(found);
        }
        // a ball that counts could slide into a corner, so all places are searched
        let beside = search.run(Places::BesideCorners)?;
        let (BallOver::Nowhere { most: elsewhere }, Some(left)) = (beside, search.left_out) else {
            return Ok(beside);
        };
        search.radius = left.most;
        Ok(match search.run(Places::Facing(search.slide()))? {
            BallOver::Nowhere { most } => BallOver::OnlyInCorners {
                elsewhere,
                most,
                corner: left.corner,
            },
            other => other,
        })
    }
}

/// What is in the way of the balls of a patch
enum Way {
    /// Every one of them is cut by the surface
    Blocked,
    /// This triangle cuts the ball in the middle, and not the one at this place
    Partly { triangle: Triangle, open: V3 },
    /// Nothing cuts the ball in the middle
    Free,
}

/// Which places are searched
#[derive(Clone, Copy)]
enum Places {
    /// Those that stop a ball that slides in this direction
    Facing(V3),
    /// All of them, but for the corners of pressed walls
    BesideCorners,
}

struct Search<'s> {
    solid: &'s Solid,
    radius: f64,
    tree: BoxTree,
    around: Surrounding,
    /// The direction into the material at each triangle
    inward: Table<Triangle, V3>,
    stack: Vec<u32>,
    near: Vec<u32>,
    /// The widest corner that was left out
    left_out: Option<LeftOut>,
}

impl<'s> Search<'s> {
    fn new(solid: &'s Solid, radius: f64) -> Self {
        let tree = solid.tree(0.0);
        let inward = solid
            .triangles()
            .map(|t| solid.normal(t).unit() * -1.0)
            .collect::<Vec<_>>();
        Self {
            around: Surrounding::of(solid, &tree),
            solid,
            radius,
            tree,
            inward: inward.into(),
            stack: Vec::new(),
            near: Vec::new(),
            left_out: None,
        }
    }

    /// A direction in which a ball slides to places that take little time
    ///
    /// Any direction gives a right answer. A ball at a narrow facet, such as the end of a thin skin,
    /// is stopped by the walls beside it, and to prove that for all of them takes many patches. The
    /// large facets of a skin mostly need one
    fn slide(&self) -> V3 {
        let facets: Vec<(f64, V3, f64)> = self
            .solid
            .triangles()
            .map(|t| {
                let [a, b, c] = self.solid.triangle(t);
                let long = (b - a).len().max((c - b).len()).max((a - c).len());
                let area = self.solid.normal(t).len();
                let is_narrow = area < 4.0 * self.radius * long;
                (area, self.inward[t], if is_narrow { 8.0 } else { 1.0 })
            })
            .collect();
        let time = |along: V3| {
            let facing = facets.iter().filter(|f| f.1.dot(along) < -1e-6);
            facing.map(|f| f.2).sum::<f64>()
        };
        let mut best = (time(AXES[0]), AXES[0]);
        let mut tried = vec![AXES[0]];
        let mut offer = |along: V3| {
            if tried.len() < 8 && tried.iter().all(|t| t.dot(along).abs() < 0.99) {
                tried.push(along);
                let time = time(along);
                if time < best.0 {
                    best = (time, along);
                }
            }
        };
        offer(AXES[1]);
        offer(AXES[2]);
        let mut large: Vec<usize> = (0..facets.len()).collect();
        large.sort_by(|&a, &b| facets[b].0.total_cmp(&facets[a].0));
        for i in large {
            offer(facets[i].1);
        }
        best.1
    }

    fn run(&mut self, places: Places) -> Result<BallOver, Limit> {
        // nobody knows which places a triangle without an area touches
        if let Some((t, _)) = self.inward.numbered().find(|(_, n)| n.len() == 0.0) {
            return Ok(BallOver::Unclear(self.solid.triangle(t)[0]));
        }
        // a ball that slides all through the solid gets closer to the surface by a quarter of
        // `LOOSE` at most where it moves away from every place that it touches, or nearly so
        let grazing = -LOOSE / (4.0 * self.solid.bounds().size().len());
        let is_searched = |patch: &Patch| match places {
            Places::BesideCorners => true,
            Places::Facing(along) => patch
                .around_ways()
                .is_none_or(|ways| ways.iter().any(|w| w.dot(along) < grazing)),
        };
        let mut open = self.tips()?;
        open.extend(self.edges());
        open.extend(self.facets());
        open.retain(is_searched);
        let mut left = MOST_PATCHES + open.len();
        let mut unknown = None;
        while let Some(patch) = open.pop() {
            step(1)?;
            if left == 0 {
                return Ok(BallOver::Unclear(patch.middle()));
            }
            left -= 1;
            let is_beside = matches!(places, Places::BesideCorners);
            match self.look(&patch, is_beside)? {
                Look::Done => {}
                Look::Found(ball) => return Ok(BallOver::Found(ball)),
                Look::Cut(halves) => open.extend(halves.into_iter().filter(is_searched)),
                // another place may still tell that one fits
                Look::TooSmall => unknown = Some(patch.middle()),
            }
        }
        Ok(unknown.map_or(
            BallOver::Nowhere {
                most: self.radius + 2.0 * LOOSE,
            },
            BallOver::Unclear,
        ))
    }

    fn facets(&self) -> impl Iterator<Item = Patch> + '_ {
        let facet = |t| Patch::new(self.solid.triangle(t).to_vec(), vec![self.inward[t]]);
        self.solid.triangles().map(facet)
    }

    /// Whether the surface bends into the material at an edge, by more than rounding
    fn bends_inward(&self, h: Side) -> bool {
        let other = self.solid.pair()[h];
        let (own, next) = (self.inward[h.triangle()], self.inward[other.triangle()]);
        let along = self.solid.corner(h.after()) - self.solid.corner(h);
        let is_flat = (own - next).len() < ROUNDING;
        !is_flat && own.cross(next).dot(along) <= ROUNDING * along.len()
    }

    /// Whether an edge bends by so little that a ball which touches it hardly moves when it touches
    /// one of the facets instead. That takes no more than a part of [`LOOSE`]
    ///
    /// The tips at its ends need more than that: two other edges of one may point in opposite
    /// directions, and then a ball may turn far around it while each edge bends by nearly nothing
    fn is_nearly_flat(&self, h: Side) -> bool {
        let other = self.solid.pair()[h];
        let (own, next) = (self.inward[h.triangle()], self.inward[other.triangle()]);
        (own - next).len() * (self.radius + LOOSE) < LOOSE / 4.0
    }

    fn edges(&self) -> impl Iterator<Item = Patch> + '_ {
        let sides = self.solid.pair().numbered();
        sides
            .filter(|&(h, &other)| h < other && self.bends_inward(h) && !self.is_nearly_flat(h))
            .flat_map(|(h, &other)| {
                let ends = [self.solid.corner(h), self.solid.corner(h.after())];
                let along = (ends[1] - ends[0]).unit();
                let [own, next] = [h, other].map(|h| self.inward[h.triangle()]);
                // the arc may be nearly a half circle, where the sum of its ends has no direction,
                // but that of the ways across both triangles has
                let middle = if own.dot(next) < 0.0 {
                    own.cross(along) - next.cross(along)
                } else {
                    own + next
                };
                let middle = middle.unit();
                [[own, middle], [middle, next]].map(|w| Patch::new(ends.to_vec(), w.to_vec()))
            })
    }

    /// The points that stick into the material. All of the surface around such a point lies behind
    /// it, as seen from the middle of a ball that touches it
    fn tips(&self) -> Result<Vec<Patch>, Limit> {
        let points = self.solid.points().len();
        let mut bent = Table::<PointId, usize>::filled(points, 0);
        for (h, &point) in self.solid.corners().numbered() {
            let pair = self.solid.pair()[h];
            // each edge once for each of its ends
            bent[point] += usize::from(self.bends_inward(h.min(pair)));
        }
        let mut around = Table::<PointId, Vec<V3>>::filled(points, Vec::new());
        for (h, &point) in self.solid.corners().numbered() {
            if bent[point] > 2 {
                let along = self.solid.corner(h.after()) - self.solid.corner(h);
                around[point].push(along.unit());
            }
        }
        let mut found = Vec::new();
        for (point, around) in around.numbered().filter(|(_, a)| !a.is_empty()) {
            let at = self.solid.points()[point];
            found.extend(
                ways_from(around)?
                    .into_iter()
                    .map(|w| Patch::new(vec![at], w.to_vec())),
            );
        }
        Ok(found)
    }

    fn look(&mut self, patch: &Patch, beside_corners: bool) -> Result<Look, Limit> {
        let least = self.radius + LOOSE;
        let seen = self.way_of(patch, least)?;
        if matches!(seen, Way::Blocked) {
            return Ok(Look::Done);
        }
        let ((way, spread), at) = (patch.way(), patch.middle());
        let single = Patch::new(vec![at], vec![way]);
        let in_middle = match seen {
            Way::Free => self.way_of(&single, least)?,
            _ => seen,
        };
        let is_free = matches!(in_middle, Way::Free);
        let mut is_corner = false;
        // a corner is left out only where such a ball nearly fits, so that no corner is told without
        // need. Without `nearly`, places at the edge of where it fits need cuts without end
        if beside_corners
            && (is_free || matches!(self.way_of(&single, NEARLY * self.radius)?, Way::Free))
        {
            if let Some(found) = self.is_in_corner(patch)? {
                if self.left_out.is_none_or(|left| found.most > left.most) {
                    self.left_out = Some(found);
                }
                return Ok(Look::Done);
            }
            is_corner = self.is_in_corner(&single)?.is_some();
        }
        if is_free && !is_corner {
            let center = at + way * least;
            // around an edge or a tip, the ball can be on the outer side
            if self.around.winding(center, &mut self.stack) < 0.5 {
                return Ok(Look::Done);
            }
            return Ok(Look::Found(self.grown(at, way, least)?));
        }
        if patch.longest().len().max(spread * least) < LOOSE / 8.0 {
            // the ball in the middle is cut by a hair, and one at the end may not be. Nobody asks for
            // one that is smaller than what the answer promises
            let promised = self.radius + 2.0 * LOOSE;
            let is_done = !is_free && matches!(self.way_of(patch, promised)?, Way::Blocked);
            return Ok(if is_done { Look::Done } else { Look::TooSmall });
        }
        if is_corner {
            return self.cut_at_end(patch);
        }
        Ok(Look::Cut(self.cut(patch, least, &in_middle)))
    }

    /// Cuts a patch where one half is likely to be done
    fn cut(&self, patch: &Patch, radius: f64, in_middle: &Way) -> [Patch; 2] {
        let (way, spread) = patch.way();
        let longest = patch.longest();
        // the middles of the balls differ by where they touch and by the way to there. Only what
        // moves them away from what is in the way helps
        let wide = |at: &[V3], along: V3| {
            let along = at.iter().map(|p| p.dot(along));
            let (low, high) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
                (low.min(x), high.max(x))
            });
            high - low
        };
        let by_place = |along: V3| wide(&patch.at, along);
        let by_way = |along: V3| radius * wide(&patch.ways, along);
        let away = match *in_middle {
            Way::Partly { triangle, open } => {
                let near = closest_on_triangle(open, self.solid.triangle(triangle));
                (open - near).unit()
            }
            Way::Blocked | Way::Free => ORIGIN,
        };
        // the first one ends the search where none of that helps
        if patch.cuts % PLAIN_CUT == PLAIN_CUT - 1 || by_place(away).max(by_way(away)) < ROUNDING {
            return if spread * radius > longest.len() {
                patch.cut_ways()
            } else {
                patch.cut_longest()
            };
        }
        if by_way(away) > by_place(away) {
            return patch.cut_ways();
        }
        patch.cut_along(if patch.at.len() == 2 {
            longest
        } else {
            away - way * away.dot(way)
        })
    }

    /// What is in the way of a ball of this radius that touches the surface in a place of the patch
    fn way_of(&mut self, patch: &Patch, radius: f64) -> Result<Way, Limit> {
        let (way, spread) = patch.way();
        if patch.longest().len() > 2.0 * radius && self.leaves(patch, way, spread, radius)? {
            return Ok(Way::Blocked);
        }
        let middle = patch.middle() + way * radius;
        let around = patch.around_ways();
        self.find_near(Bounds::point(middle), radius);
        step(self.near.len())?;
        // the triangle that is closest to all of them, with the middle that is farthest from it
        let mut best: Option<(f64, Triangle, V3)> = None;
        for &t in &self.near {
            let t = Triangle::new(t as usize);
            let corners = self.solid.triangle(t);
            if facet_gap2(middle, corners).sqrt() >= radius - ROUNDING {
                continue;
            }
            let (mut farthest, mut open) = (f64::INFINITY, middle);
            if let Some(around) = &around {
                let ways = around.iter().map(|&w| w * radius);
                let centers = ways.flat_map(|w| patch.at.iter().map(move |&p| p + w));
                // no farther than it takes to know that another one is better
                let enough = best.map_or(f64::INFINITY, |b| b.0 * b.0);
                let mut most = -1.0;
                for c in centers {
                    let gap2 = facet_gap2(c, corners);
                    if gap2 > most {
                        (most, open) = (gap2, c);
                    }
                    if most > enough {
                        break;
                    }
                }
                farthest = most.sqrt();
            }
            if farthest < radius - ROUNDING {
                return Ok(Way::Blocked);
            }
            if best.is_none_or(|b| farthest < b.0) {
                best = Some((farthest, t, open));
            }
        }
        if patch.longest().len() <= 2.0 * radius && self.leaves(patch, way, spread, radius)? {
            return Ok(Way::Blocked);
        }
        Ok(best.map_or(Way::Free, |(_, triangle, open)| Way::Partly {
            triangle,
            open,
        }))
    }

    /// Puts the triangles whose boxes are within `far` of a box into `near`
    fn find_near(&mut self, around: Bounds, far: f64) {
        self.near.clear();
        self.tree
            .collect(around.grown(far), &mut self.stack, &mut self.near);
    }

    /// Whether the way from each place through the middle of the ball leaves the material before it
    /// has gone all through the ball. The surface is then inside of each of the balls
    ///
    /// The far ends of all these ways form one piece, which is outside when it does not meet the
    /// surface and one place of it is outside
    fn leaves(&mut self, patch: &Patch, way: V3, spread: f64, radius: f64) -> Result<bool, Limit> {
        let ends: Vec<V3> = patch.at.iter().map(|&p| p + way * (2.0 * radius)).collect();
        let far = 2.0 * radius * spread + ROUNDING;
        self.find_near(Bounds::of(&ends), far);
        // a segment and a point are triangles without an area
        let last = ends[ends.len() - 1];
        let pieces = 1.max(ends.len().saturating_sub(2));
        for k in 0..pieces {
            let piece = [
                ends[0],
                *ends.get(k + 1).unwrap_or(&last),
                *ends.get(k + 2).unwrap_or(&last),
            ];
            let bounds = Bounds::of(&piece).grown(far);
            for &t in &self.near {
                step(8)?;
                let corners = self.solid.triangle(Triangle::new(t as usize));
                if self.tree.boxes[t as usize].touches(bounds)
                    && triangle_gap2(piece, corners) <= far * far
                {
                    return Ok(false);
                }
            }
        }
        Ok(self.around.winding(ends[0], &mut self.stack) < 0.5)
    }

    /// The widest ball that touches the surface in this place, when one of radius `fits` does
    fn grown(&mut self, at: V3, way: V3, fits: f64) -> Result<InnerBall, Limit> {
        let size = self.solid.bounds().size();
        let (mut low, mut high) = (fits, size.x.min(size.y).min(size.z) / 2.0);
        let place = Patch::new(vec![at], vec![way]);
        while high - low > LOOSE / 10.0 {
            let half = (low + high) / 2.0;
            if matches!(self.way_of(&place, half)?, Way::Free) {
                low = half;
            } else {
                high = half;
            }
        }
        Ok(InnerBall {
            center: at + way * low,
            radius: low,
        })
    }
}

/// What one look at a patch gives
enum Look {
    /// No ball that counts touches the surface there
    Done,
    Found(InnerBall),
    Cut([Patch; 2]),
    /// It cannot be cut any more
    TooSmall,
}

/// The directions that lead away from all of these, or straight past them, as pieces of the sphere
/// with three corners each
///
/// None when there are only the directions of an arc or a single one, which belong to an edge or a
/// facet
fn ways_from(around: &[V3]) -> Result<Vec<[V3; 3]>, Limit> {
    let mut corners: Vec<V3> = Vec::new();
    for (i, &a) in around.iter().enumerate() {
        for &b in &around[i + 1..] {
            let way = a.cross(b);
            if way.len() < 1e-9 {
                step(1)?;
                continue;
            }
            for way in [way.unit(), way.unit() * -1.0] {
                let ahead = around.iter().position(|e| e.dot(way) > ROUNDING);
                step(ahead.unwrap_or(around.len() + corners.len()))?;
                if ahead.is_none() && corners.iter().all(|c| (*c - way).len() > ROUNDING) {
                    corners.push(way);
                }
            }
        }
    }
    if corners.len() < 3 {
        return Ok(Vec::new());
    }
    // at the tip of a thin blade, some corners are nearly opposite to each other, and their sum tells
    // nothing about the middle. Straight away from the edges is another choice
    let sums = [
        corners.iter().fold(ORIGIN, |sum, &c| sum + c).unit(),
        around.iter().fold(ORIGIN, |sum, &e| sum - e).unit(),
    ];
    let nearest = |way: V3| around.iter().map(|e| e.dot(way)).fold(-1.0, f64::max);
    let middle = if nearest(sums[1]) < nearest(sums[0]) {
        sums[1]
    } else {
        sums[0]
    };
    let (u, v) = across_line(middle);
    let turn = |c: &V3| crate::trig::atan2(c.dot(v), c.dot(u));
    corners.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
    let pieces = (0..corners.len()).map(|i| [middle, corners[i], corners[(i + 1) % corners.len()]]);
    Ok(pieces.collect())
}
