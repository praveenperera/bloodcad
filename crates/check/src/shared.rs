//! A ball that fits into two solids at once
//!
//! Whether solids overlap is asked at three places: of parts on their way, of parts and bodies at rest, and of the bodies of
//! one mesh. All of them ask here
//!
//! **Two solids without dents that share a ball are always found, however their surfaces lie to each other.** When none lies
//! in the other, two of their faces that are not parallel share a place, if only one of an edge or a corner. When one does,
//! each place of its surface will do. Such a place belongs to both solids, and from it the search goes on to the largest ball
//! behind the faces around it: each face that comes into the ball cuts it off, until it fits or gets too small. A solid
//! without dents lies behind all of its faces, so what is cut away was never in both
//!
//! Why two faces share a place: what both solids share is a solid without dents too. Would all of its surface belong to the
//! first one, it would be the first one, which then lies in the other. So some of its faces belong to the first one only and
//! others to the second one, and somewhere one of these ends at an edge, where a face of the other solid begins
//!
//! Beside a dent a face can take away material on its other side, and some of the room is lost. Then only the many places to
//! begin from help

use std::cell::Cell;

use crate::mesh::Triangle;
use crate::place::Place;
use crate::pocket::{Side, largest_ball};
use crate::point::{Bounds, Point, axis};
use crate::tree::Tree;

/// How much smaller than asked for a ball may be that still counts as fitting, for rounding
pub(crate) const SNUG: f64 = 0.99;

/// The most of the line between two of [`STOPS`]
pub(crate) const APART: f64 = 0.1;

/// Where on the line that two triangles share a ball that touches both is tried
///
/// The largest one gets no smaller, on the way to an end of the line, than in proportion to what is left of it. So at one of
/// the two stops beside the largest one there is still 1 - [`APART`] of it, unless a third face is in the way
const STOPS: [f64; 11] = [
    0.5, 0.212, 0.788, 0.02, 0.98, 0.404, 0.596, 0.308, 0.692, 0.116, 0.884,
];

/// Where on a triangle a place right below it is tried: the middle, near each corner and near each edge
pub(crate) const SPOTS: [[f64; 3]; 7] = [
    [0.34, 0.33, 0.33],
    [0.98, 0.01, 0.01],
    [0.01, 0.98, 0.01],
    [0.01, 0.01, 0.98],
    [0.495, 0.495, 0.01],
    [0.01, 0.495, 0.495],
    [0.495, 0.01, 0.495],
];

/// How far a face has to come into a ball to cut it off, in mm. It is more than the largest ball may reach beyond a face that
/// it is already behind, so each one cuts once
const CUT: f64 = 2e-9;

/// How many cutting rounds one room search may take before giving up
const MOST_STEPS: usize = 512;

/// How deep below a face the places are that both have to share before a ball is looked for there, as a part of its radius.
/// Parts that touch are rounded into each other by less
const SHALLOW: f64 = 0.1;

/// How far from a plane a corner may be that counts as lying in it, in mm, for the rounding of a place that was turned
pub(crate) const IN: f64 = 1e-9;

/// The least sine of the angle between two planes that have a line in common
const SLANT: f64 = 1e-9;

/// How far a place that was reckoned on a face may be on its other side, in mm
pub(crate) const ON: f64 = 1e-6;

/// Two solids at their places
pub(crate) trait Both {
    /// A box around everything that both can share
    fn around(&self) -> Bounds;

    /// Whether a place is in both
    fn has(&self, p: Point) -> bool;

    /// Whether no surface comes into the ball around a place, but for a hundredth of its radius
    fn is_clear(&self, p: Point, radius: f64) -> bool;

    /// Tells the faces that are within `reach` of a place
    fn near(&self, p: Point, reach: f64, tell: impl FnMut(Triangle));

    /// Tells the first face of each solid through which the way from a place in it to another one leaves it
    fn leaving(&self, p: Point, to: Point, tell: impl FnMut(Triangle));
}

/// Two solids, of which the first one may lie somewhere else
pub(crate) struct Placed<'a> {
    pub first: &'a Tree,
    pub second: &'a Tree,
    place: Place,
    back: Place,
    around: Bounds,
    /// Whether the second solid did not have the last place
    is_out_of_second: Cell<bool>,
}

impl<'a> Placed<'a> {
    pub(crate) fn new(first: &'a Tree, place: Place, second: &'a Tree) -> Self {
        let (one, two) = (place.around(first.bounds()), second.bounds());
        Self {
            first,
            second,
            place,
            back: place.back(),
            around: Bounds {
                low: one.low.highest(two.low),
                high: one.high.lowest(two.high),
            },
            is_out_of_second: Cell::new(true),
        }
    }
}

impl Placed<'_> {
    fn moved(&self, t: &Triangle) -> Triangle {
        Triangle::new(t.at.map(|p| self.place.point(p)), t.ids)
    }
}

impl Both for Placed<'_> {
    fn around(&self) -> Bounds {
        self.around
    }

    fn has(&self, p: Point) -> bool {
        // the one that did not have the last place most often does not have the next one either, and then the other one need
        // not be asked. Moving the place back to the tree is the same as moving the tree
        let is_in_first = || self.first.has_inside(self.back.point(p));
        if self.is_out_of_second.get() {
            self.second.has_inside(p) && {
                let is_in = is_in_first();
                self.is_out_of_second.set(is_in);
                is_in
            }
        } else {
            is_in_first() && {
                let is_in = self.second.has_inside(p);
                self.is_out_of_second.set(!is_in);
                is_in
            }
        }
    }

    fn is_clear(&self, p: Point, radius: f64) -> bool {
        is_clear(self.first, self.back.point(p), radius) && is_clear(self.second, p, radius)
    }

    fn near(&self, p: Point, reach: f64, mut tell: impl FnMut(Triangle)) {
        near(self.first, self.back.point(p), reach, |t| {
            tell(self.moved(t));
        });
        near(self.second, p, reach, |t| tell(*t));
    }

    fn leaving(&self, p: Point, to: Point, mut tell: impl FnMut(Triangle)) {
        let first = self
            .first
            .leaving(self.back.point(p), self.back.point(to), ON);
        if let Some(t) = first {
            tell(self.moved(t));
        }
        if let Some(t) = self.second.leaving(p, to, ON) {
            tell(*t);
        }
    }
}

/// What two faces have in common, of solids that are looked at
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Contact {
    /// There is a ball that touches both from inside
    Ball,
    /// They share a place
    Touch,
    Nothing,
}

/// How a search ended
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shared {
    /// There is a ball in both around this place
    Ball(Point),
    Nothing,
    /// Places were left over from which a ball could have been found, and nobody knows
    Untold,
}

/// The search for a ball in two solids, which remembers where there is none
///
/// Its steps tell only whether a ball was found, so that the caller can stop. What was found comes from [`Self::end`], which
/// also tells when the search ran out of tries
pub(crate) struct Search<B> {
    pub both: B,
    radius: f64,
    found: Option<Point>,
    /// The places that two faces share from which nothing was tried yet
    begins: Vec<Point>,
    /// The first one where faces only touch, along an edge or at a corner. Solids without dents need one place, and those that
    /// stand on each other have thousands of these
    touch: Option<Point>,
    pockets: Vec<Pocket>,
    /// How many places may still be followed further than to the faces right beside them. Solids without dents need one. A pin
    /// that is pressed a little into its hole has thousands, and none of them leads anywhere
    ///
    /// Nothing once there was one too many
    left: Option<usize>,
    /// Whether a place was not followed to its end
    is_untold: bool,
    /// How many balls were tried
    pub tried: u64,
}

/// A room in both solids that is too small for the ball
struct Pocket {
    /// The faces around it, measured from `from`
    sides: Vec<Side>,
    /// The place in both from which it was found
    from: Point,
}

/// What there is around a place
enum Room {
    Fits(Point),
    /// No ball fits, as the faces right beside the place show
    Touch,
    Small(Pocket),
    /// Rounding hid what is in the way of the ball
    Unknown,
}

impl<B: Both> Search<B> {
    pub(crate) fn new(both: B, radius: f64, most: usize) -> Self {
        Self {
            both,
            radius,
            found: None,
            begins: Vec::new(),
            touch: None,
            pockets: Vec::new(),
            left: Some(most),
            is_untold: false,
            tried: 0,
        }
    }

    /// Looks for a ball that touches two faces from inside, one of each solid. When there is none, a place that both faces
    /// share is kept for [`Self::along_lines`]
    pub(crate) fn beside(&mut self, s: &Triangle, t: &Triangle) -> Contact {
        let Some(line) = Line::of(s, t) else {
            let is_flush = (t.at[0] - s.at[0]).dot(s.normal()).abs() <= IN
                && s.normal().cross(t.normal()).len() < SLANT;
            return if is_flush {
                Contact::Touch
            } else {
                Contact::Nothing
            };
        };
        if line.stops(self.radius).any(|p| self.fits(p)) {
            return Contact::Ball;
        }
        if line.is_crossing {
            self.begins.extend(line.shared_by(s, t));
        } else if self.touch.is_none() {
            self.touch = line.shared_by(s, t);
        }
        Contact::Touch
    }

    /// Looks for a ball next to the places that two faces share, of those that were looked at so far
    pub(crate) fn along_lines(&mut self) -> bool {
        std::mem::take(&mut self.begins)
            .into_iter()
            .chain(self.touch.take())
            .any(|p| self.follow(p))
    }

    /// Looks for a ball next to a face of a solid which may lie in the other one
    pub(crate) fn within(&mut self, t: &Triangle) -> bool {
        let Some(n) = t.unit_normal() else {
            return false;
        };
        // a little below the face, as it may lie in one of the other solid
        let p = ((t.at[0] + t.at[1] + t.at[2]) * (1.0 / 3.0)).along(n, -ON);
        self.both.has(p) && self.follow(p)
    }

    /// Looks for a ball next to places right below a face
    pub(crate) fn below(&mut self, t: &Triangle) -> bool {
        SPOTS.iter().any(|w| self.below_spot(t, w))
    }

    /// The same for one of [`SPOTS`]
    pub(crate) fn below_spot(&mut self, t: &Triangle, w: &[f64; 3]) -> bool {
        let Some(n) = t.unit_normal() else {
            return false;
        };
        let on = (t.at[0] * w[0]).along(t.at[1], w[1]).along(t.at[2], w[2]);
        let p = on.along(n, -SHALLOW * self.radius);
        self.tried += 1;
        self.both.has(p) && self.follow(p)
    }

    /// Whether the ball around a place is in both
    pub(crate) fn fits(&mut self, p: Point) -> bool {
        self.tried += 1;
        // the second question takes longer to answer
        let is_in = self.both.has(p) && self.both.is_clear(p, self.radius);
        if is_in {
            self.found = Some(p);
        }
        is_in
    }

    /// What was found, or whether anything was left over
    pub(crate) fn end(&self) -> Shared {
        match self.found {
            Some(p) => Shared::Ball(p),
            None if self.is_untold => Shared::Untold,
            None => Shared::Nothing,
        }
    }

    /// Looks for a ball around a place that both have, also when it is on their surfaces
    fn follow(&mut self, p: Point) -> bool {
        let Some(left) = self.left.filter(|_| !self.is_closed(p)) else {
            return false;
        };
        match self.widest_near(p) {
            Room::Fits(middle) => {
                self.found = Some(middle);
                return true;
            }
            Room::Touch => return false,
            Room::Small(pocket) => self.pockets.push(pocket),
            Room::Unknown => self.is_untold = true,
        }
        self.left = left.checked_sub(1);
        self.is_untold |= self.left.is_none();
        false
    }

    /// Whether a place is in a room that is known to be too small, so that the same faces would come up again
    fn is_closed(&self, p: Point) -> bool {
        self.pockets.iter().any(|room| {
            let way = p - room.from;
            let is_behind = room
                .sides
                .iter()
                .all(|&(n, level)| n.dot(way) <= level + ON);
            // the faces around one tooth of a comb say nothing about the next one
            is_behind && !self.is_cut_off(p, room.from)
        })
    }

    /// Whether the straight way between two places goes out of a solid
    fn is_cut_off(&self, p: Point, to: Point) -> bool {
        let mut is_cut_off = false;
        self.both.leaving(p, to, |_| is_cut_off = true);
        is_cut_off
    }

    fn widest_near(&mut self, p: Point) -> Room {
        let both = self.both.around();
        let far = (both.high - both.low).len().max(self.radius);
        // keep all planes in coordinates around `p` so large offsets cancel before cutting and solving
        let mut sides: Vec<Side> = (0..3)
            .flat_map(|k| {
                let n = axis(k);
                [
                    (n, n.dot(both.high - p)),
                    (n * -1.0, (n * -1.0).dot(both.low - p)),
                ]
            })
            .collect();
        // a face that has the place on its other side belongs to a dent
        let side = |t: Triangle| {
            let n = t.unit_normal()?;
            let level = n.dot(t.at[0] - p);
            (0.0 < level + ON).then_some((n, level))
        };
        // a ball around the place reaches no farther, so most often this shows already that there is none
        self.both
            .near(p, 2.0 * self.radius, |t| sides.extend(side(t)));
        for step in 0..MOST_STEPS {
            let Some((off, room)) = largest_ball(&sides, far) else {
                return Room::Unknown;
            };
            let middle = p + off;
            if room < SNUG * self.radius {
                return if step == 0 {
                    // parts that only touch have two faces against each other there
                    Room::Touch
                } else {
                    Room::Small(Pocket { sides, from: p })
                };
            }
            self.tried += 1;
            let is_in = self.both.has(middle);
            if is_in && self.both.is_clear(middle, self.radius) {
                return Room::Fits(middle);
            }
            let cut = |t: Triangle| {
                // a face of a dent stays beyond the plane through its closest place, which has some of the room around `p`
                // behind it
                let side = side(t).or_else(|| {
                    let way = t.nearest(p) - p;
                    (way.len() > 0.0).then(|| (way.unit(), way.len()))
                });
                side.filter(|&(n, level)| n.dot(off) + room > level + CUT)
            };
            let count = sides.len();
            if !is_in {
                // whatever shape the solids have, the way from a place in both to one that is not goes out through a face
                self.both.leaving(p, middle, |t| sides.extend(cut(t)));
            }
            if sides.len() == count {
                let (both, radius) = (&self.both, self.radius);
                both.near(middle, radius, |t| sides.extend(cut(t)));
            }
            if sides.len() == count {
                break;
            }
        }
        // no face was found that the ball is in, or too many steps were needed
        Room::Unknown
    }
}

/// What two faces share that are not parallel. It is a single place where they only touch
pub(crate) struct Line {
    from: Point,
    way: Point,
    /// Whether one goes through the other, and not only up to it
    is_crossing: bool,
    /// From the line to the middle of a ball of radius 1 that touches both from inside. Nothing where they only touch, as there
    /// is most often no ball, and between faces that nearly oppose each other, as none is near the line
    back: Option<Point>,
}

impl Line {
    pub(crate) fn of(t: &Triangle, u: &Triangle) -> Option<Self> {
        let (m, n) = (t.normal(), u.normal());
        let line = m.cross(n);
        if line.len() < SLANT {
            return None;
        }
        let way = line * (1.0 / line.len());
        let (p, q) = (Slice::of(t, u.at[0], n, way), Slice::of(u, t.at[0], m, way));
        let (from, to) = (p.low.max(q.low), p.high.min(q.high));
        // written so that a face without area shares nothing
        let is_shared = from <= to + IN;
        if !is_shared {
            return None;
        }
        let open = 1.0 + m.dot(n);
        let is_crossing = p.is_through && q.is_through && from < to;
        Some(Self {
            from: p.on.along(way, from - p.on.dot(way)),
            way: way * (to - from),
            is_crossing,
            back: (is_crossing && open >= 1e-9).then(|| (m + n) * (-1.0 / open)),
        })
    }

    fn at(&self, part: f64) -> Point {
        self.from.along(self.way, part)
    }

    /// A place that is on both faces, if there is one
    ///
    /// Where a corner rests on a face at a flat angle, the line of both planes goes past it. A corner that is 0.000000001 mm
    /// off a face with a slope of 1 in 1000 is 0.000001 mm from that line, and from there the faces around the corner look like
    /// those of a dent. The nearest place of the other face, which is that corner, is then on both
    fn shared_by(&self, t: &Triangle, u: &Triangle) -> Option<Point> {
        let is_shared = |p: &Point| t.distance2(*p) <= ON * ON && u.distance2(*p) <= ON * ON;
        let p = self.at(0.5);
        let on_second = u.nearest(p);
        [p, on_second, t.nearest(p), t.nearest(on_second)]
            .into_iter()
            .find(is_shared)
    }

    /// The middles of balls of a radius that touch both faces beside the line
    pub(crate) fn stops(&self, radius: f64) -> impl Iterator<Item = Point> {
        self.back.into_iter().flat_map(move |back| {
            STOPS
                .into_iter()
                .map(move |stop| self.at(stop).along(back, radius))
        })
    }
}

/// Where a plane meets a triangle: a point on the line, and the ends along it
struct Slice {
    on: Point,
    low: f64,
    high: f64,
    /// Whether the triangle has corners in front of the plane and others behind or in it
    is_through: bool,
}

impl Slice {
    fn of(t: &Triangle, base: Point, normal: Point, way: Point) -> Self {
        let mut cut = Self {
            on: base,
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
            is_through: false,
        };
        let far = t.at.map(|p| (p - base).dot(normal));
        for k in 0..3 {
            let (p, q) = (t.at[k], t.at[(k + 1) % 3]);
            let (dp, dq) = (far[k], far[(k + 1) % 3]);
            let is_through = (dp > 0.0) != (dq > 0.0);
            let x = if is_through {
                p.along(q - p, dp / (dp - dq))
            } else if dp.abs() <= IN {
                p
            } else {
                continue;
            };
            cut = Self {
                on: x,
                low: cut.low.min(x.dot(way)),
                high: cut.high.max(x.dot(way)),
                is_through: cut.is_through || is_through,
            };
        }
        cut
    }
}

/// Whether a surface stays out of the ball around a place, but for a hundredth of its radius
pub(crate) fn is_clear(tree: &Tree, p: Point, radius: f64) -> bool {
    let clear = SNUG * SNUG * radius * radius;
    tree.distance2(p, clear) >= clear
}

/// Tells which faces are within `reach` of a place
pub(crate) fn near(tree: &Tree, p: Point, reach: f64, mut tell: impl FnMut(&Triangle)) {
    tree.search(
        |b| b.distance2(p) <= reach * reach,
        |_, t| {
            if t.distance2(p) <= reach * reach {
                tell(t);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::dents::{Deep, wrong};
    use crate::test_support::{brick, mesh};
    use crate::trig::tan;

    /// A ball of 0.01 mm in both, by the steps that a look takes, with as many tries as it needs
    fn end(a: &Tree, b: &Tree, skips_known_rooms: bool) -> Shared {
        let mut search = Search::new(Placed::new(a, Place::AS_IT_IS, b), 0.005, usize::MAX);
        let mut faces = Vec::new();
        for s in a.triangles.iter() {
            for j in b.meeting(s.bounds.grown(IN)) {
                let t = &b.triangles[j as usize];
                match search.beside(s, t) {
                    Contact::Ball => return search.end(),
                    Contact::Touch => faces.extend([*s, *t]),
                    Contact::Nothing => {}
                }
            }
        }
        let spots = SPOTS.iter().flat_map(|w| faces.iter().map(move |t| (t, w)));
        let begins = std::mem::take(&mut search.begins);
        let touch = search.touch.take();
        let forget = |search: &mut Search<_>| {
            if !skips_known_rooms {
                search.pockets.clear();
            }
        };
        for p in begins.into_iter().chain(touch) {
            forget(&mut search);
            if search.follow(p) {
                return search.end();
            }
        }
        for (t, w) in spots {
            forget(&mut search);
            if search.below_spot(t, w) {
                return search.end();
            }
        }
        for t in [a, b].map(|tree| &tree.triangles[0]) {
            forget(&mut search);
            if search.within(t) {
                break;
            }
        }
        search.end()
    }

    #[test]
    fn a_place_where_faces_only_touch_is_enough_to_begin_from() {
        // both have the same outline, so no face goes through another one
        let low = Tree::new(&mesh(&brick([0.0; 3], [10.0; 3])));
        for (deep, is_shared) in [
            (5.0, true),
            (0.04, true),
            (0.011, true),
            (0.009, false),
            (0.0, false),
        ] {
            let high = brick([0.0, 0.0, 10.0 - deep], [10.0, 10.0, 20.0]);
            let high = Tree::new(&mesh(&high));
            for (a, b) in [(&low, &high), (&high, &low)] {
                let mut search = Search::new(Placed::new(a, Place::AS_IT_IS, b), 0.005, 1);
                for s in a.triangles.iter() {
                    for t in b.triangles.iter() {
                        assert_ne!(search.beside(s, t), Contact::Ball, "{deep}");
                    }
                }
                assert!(search.begins.is_empty(), "{deep}");
                assert_eq!(search.along_lines(), is_shared, "{deep}");
            }
        }
    }

    /// Two solids that share one place and have no surface anywhere, as no real ones do
    struct Fog;

    impl Both for Fog {
        fn around(&self) -> Bounds {
            Bounds::NOTHING
                .with(Point::new(-1.0, -1.0, -1.0))
                .with(Point::new(9.0, 9.0, 9.0))
        }

        fn has(&self, p: Point) -> bool {
            p == Point::ORIGIN
        }

        fn is_clear(&self, _: Point, _: f64) -> bool {
            true
        }

        fn near(&self, _: Point, _: f64, _: impl FnMut(Triangle)) {}

        fn leaving(&self, _: Point, _: Point, _: impl FnMut(Triangle)) {}
    }

    #[test]
    fn a_place_around_which_nothing_stops_the_ball_and_it_does_not_fit_is_not_known() {
        let mut search = Search::new(Fog, 0.005, usize::MAX);
        assert!(!search.follow(Point::ORIGIN));
        assert_eq!(search.end(), Shared::Untold);
    }

    /// Feeds a slightly tighter plane on every step so the loop hits `MOST_STEPS`
    struct Endless(Cell<usize>);

    impl Both for Endless {
        fn around(&self) -> Bounds {
            Bounds::NOTHING
                .with(Point::new(-1.0, -1.0, -1.0))
                .with(Point::new(10.0, 10.0, 10.0))
        }

        fn has(&self, p: Point) -> bool {
            p == Point::ORIGIN
        }

        fn is_clear(&self, _: Point, _: f64) -> bool {
            false
        }

        fn near(&self, _: Point, _: f64, _: impl FnMut(Triangle)) {}

        fn leaving(&self, _: Point, _: Point, mut tell: impl FnMut(Triangle)) {
            let k = self.0.get();
            self.0.set(k + 1);
            // each plane shaves 1e-4 mm off the +x side, never closing the room within MOST_STEPS
            let x = 9.99 - k as f64 * 1e-4;
            tell(Triangle::new(
                [
                    Point::new(x, 0.0, 0.0),
                    Point::new(x, 1.0, 0.0),
                    Point::new(x, 0.0, 1.0),
                ],
                [0, 1, 2],
            ));
        }
    }

    #[test]
    fn a_room_that_takes_too_many_steps_stops_and_is_not_known() {
        let mut search = Search::new(Endless(Cell::new(0)), 0.005, usize::MAX);
        assert!(!search.follow(Point::ORIGIN));
        assert_eq!(search.end(), Shared::Untold);
        assert_eq!(search.tried, MOST_STEPS as u64);
    }

    #[test]
    fn widest_near_stays_accurate_and_terminates_at_large_coordinates() {
        let far = Point::new(2.0e7, -2.0e7, 2.0e7);
        let shift = |tree: &Tree| -> Tree {
            let faces: Vec<[Point; 3]> = tree
                .triangles
                .iter()
                .map(|t| t.at.map(|p| p + far))
                .collect();
            Tree::new(&mesh(&faces))
        };
        let (left, right, under) = (-3.0, 1.0, -10.0);
        let arch = shift(&bar(&[
            [right, 0.0],
            [20.0, 0.0],
            [20.0, 0.9],
            [left, 0.9],
            [left, under],
            [right, under],
        ]));
        let end_pt = |degrees: f64| {
            let (up, over) = (tan(degrees.to_radians()), 13.0);
            [-0.5 + over, -4.0 + over * up]
        };
        let wedge = shift(&bar(&[[-0.5, -4.0], end_pt(39.0), end_pt(51.0)]));
        let mut search = Search::new(Placed::new(&arch, Place::AS_IT_IS, &wedge), 0.5, 1);
        assert!(!search.follow(Point::new(-0.5, 5.0, -4.0) + far));
        assert!(search.tried >= 2, "{}", search.tried);
        assert_eq!(search.end(), Shared::Nothing);

        // two bricks at 2e7: touching, sub-threshold, and clearly overlapping
        let low = Tree::new(&mesh(&brick([2.0e7, 2.0e7, 2.0e7], [2.0e7 + 10.0; 3])));
        for (deep, want) in [(0.0, false), (0.005, false), (0.03, true)] {
            let high = Tree::new(&mesh(&brick(
                [2.0e7, 2.0e7, 2.0e7 + 10.0 - deep],
                [2.0e7 + 10.0, 2.0e7 + 10.0, 2.0e7 + 20.0],
            )));
            let found = end(&low, &high, true);
            assert_eq!(matches!(found, Shared::Ball(_)), want, "{deep}: {found:?}");
            assert_ne!(found, Shared::Untold, "{deep}");
        }
    }

    /// An outline in x and z with its corners against the clock, 10 mm long in y. All of it can be seen from its first corner
    fn bar(outline: &[[f64; 2]]) -> Tree {
        let at = |k: usize, y: f64| {
            let [x, z] = outline[k % outline.len()];
            Point::new(x, y, z)
        };
        let ends = (2..outline.len()).flat_map(|k| {
            [
                [at(0, 0.0), at(k - 1, 0.0), at(k, 0.0)],
                [at(0, 10.0), at(k, 10.0), at(k - 1, 10.0)],
            ]
        });
        let sides = (0..outline.len()).flat_map(|k| {
            let (near, far) = ([at(k, 0.0), at(k + 1, 0.0)], [at(k, 10.0), at(k + 1, 10.0)]);
            [[near[0], far[0], near[1]], [far[0], far[1], near[1]]]
        });
        Tree::new(&mesh(&ends.chain(sides).collect::<Vec<_>>()))
    }

    #[test]
    fn a_face_that_has_the_place_on_its_other_side_stops_the_ball_too() {
        // a pillar below a roof of 0.9 mm that goes out over the side
        let (left, right, under) = (-3.0, 1.0, -10.0);
        let arch = bar(&[
            [right, 0.0],
            [20.0, 0.0],
            [20.0, 0.9],
            [left, 0.9],
            [left, under],
            [right, under],
        ]);
        // a wedge from the middle of the pillar goes out through its side and up into the roof, where it is wider than the
        // ball of 1 mm. The ball would come out below the roof, and no other face stops it
        let end = |degrees: f64| {
            let (up, over) = (tan(degrees.to_radians()), 13.0);
            [-0.5 + over, -4.0 + over * up]
        };
        let wedge = bar(&[[-0.5, -4.0], end(39.0), end(51.0)]);
        let mut search = Search::new(Placed::new(&arch, Place::AS_IT_IS, &wedge), 0.5, 1);
        assert!(!search.follow(Point::new(-0.5, 5.0, -4.0)));
        assert!(search.tried >= 2, "{}", search.tried);
        assert_eq!(search.pockets.len(), 1);
        assert_eq!(search.end(), Shared::Nothing);
    }

    #[test]
    fn a_room_that_is_too_small_is_not_looked_at_twice_and_hides_no_other_one() {
        let asked = [
            Deep::Touch,
            Deep::Ball(0.012),
            Deep::Nearly(0.012),
            Deep::Beside(0.012),
        ];
        let wrong = wrong(&asked, |pair, by| {
            let [a, b] = pair.faces(by).map(|s| Tree::new(&mesh(&s)));
            let [with, without] = [true, false].map(|skips| {
                let end = end(&a, &b, skips);
                assert_ne!(end, Shared::Untold, "{by:?}");
                matches!(end, Shared::Ball(_))
            });
            assert_eq!(with, without, "{by:?}");
            with
        });
        assert!(wrong.is_empty(), "{}: {wrong:?}", wrong.len());
    }
}
