//! One start of ways through walls, and all that they can end at

use super::further::{AT_ONCE, NOTHING, SHARP, SLOW};
use super::line::{BESIDE, End, Line, Shortest, Stretch};
use super::plate::{Flat, Piece, Plate, Rim, Slope, long, mixed};
use super::surface::Side;
use super::{Best, FACING, Follow, NEAR, Search, Start, Thin, Walls, Way, Work, holds};
use crate::point::{Bounds, Point};

/// How far a way is moved off the border of what it is about, as a share of its size
const ASIDE: f64 = 0.01;

/// One start of ways, with all that decides how far it is worth to look
pub(super) struct Look<'a, 'b> {
    search: &'a Search<'b>,
    start: Start,
    work: &'a Work<'a>,
    limit: f64,
    /// How far beside its border a place may lie by rounding
    room: f64,
    pub best: Best,
    /// The box around the start
    from: Bounds,
    /// Each has all places that a way can end at on the side that it points to, from a depth on
    planes: Vec<(Point, f64)>,
    /// A face that a way comes out at looks along one of these a little. Without any it may look anywhere
    ways: Vec<Point>,
    /// A face has a way straight in and its piece within the box
    plate: Option<(Plate, Option<Piece>)>,
}

impl<'a, 'b> Look<'a, 'b> {
    pub(super) fn new(
        search: &'a Search<'b>,
        start: Start,
        limit: f64,
        work: &'a Work<'a>,
    ) -> Option<Self> {
        let s = &search.surface;
        let within = search.asked.within;
        let mut planes = Vec::new();
        let mut ways = Vec::new();
        let mut plate = None;
        let from = match start {
            Start::Face(i) => {
                let own = Plate::new(s.face(i))?;
                let t = s.face(i);
                for k in 0..3 {
                    let into = own.out.cross(t.at[(k + 1) % 3] - t.at[k]);
                    planes.push((into, into.dot(t.at[k])));
                }
                planes.push((-own.out, -own.out.dot(t.at[0])));
                ways.push(-own.out);
                let piece = match within {
                    None => Some(own.whole()),
                    Some(b) => own
                        .box_halves(&b)
                        .into_iter()
                        .try_fold(own.whole(), |piece, half| piece.within(half, Rim::Box)),
                };
                plate = Some((own, piece));
                t.bounds
            }
            Start::Edge(e) => {
                let [a, b] = s.ends(e);
                let along = b - a;
                planes.push((along, along.dot(a)));
                planes.push((-along, -along.dot(b)));
                let is_dent = s.has_dent(e);
                for side in [e, s.across(e)] {
                    let (into, out) = s.way_to_face(side)?;
                    ways.push(-out);
                    if is_dent {
                        planes.push((-into, -into.dot(a)));
                    }
                }
                Bounds::around(&[a, b])
            }
            Start::Pit(c) => {
                let at = s.ends(c)[0];
                planes.extend(s.around(c).take(12).map(|e| {
                    let beside = s.ends(e)[1] - at;
                    (-beside, -beside.dot(at))
                }));
                Bounds::around(&[at])
            }
        };
        Some(Self {
            search,
            start,
            work,
            limit,
            room: BESIDE.max(4.0 * s.rounding),
            best: None,
            from,
            planes,
            ways,
            plate,
        })
    }

    /// Whether a way of this start can end in a box
    fn may_reach(&self, b: &Bounds) -> bool {
        // what lies beside a plane by rounding is not left out
        let is_ahead = |&(way, least): &(Point, f64)| {
            let most = |k: usize| (way.part(k) * b.low.part(k)).max(way.part(k) * b.high.part(k));
            most(0) + most(1) + most(2) >= least - self.room * way.len()
        };
        b.apart2(self.from) < self.limit * self.limit
            && self.planes.iter().all(is_ahead)
            && self.plate.as_ref().is_none_or(|(p, _)| {
                // deeper than the limit all over
                let least = |k: usize| {
                    let w = p.out.part(k);
                    (w * b.low.part(k)).max(w * b.high.part(k))
                };
                least(0) + least(1) + least(2) > p.out.dot(p.place([0.0; 2])) - self.limit
            })
    }

    /// Looks at all of a surface that ways can end at
    pub(super) fn through(&mut self) {
        let s = &self.search.surface;
        let tree = &s.solid.tree;
        let mut at = 0;
        while let Some(c) = tree.cells.get(at) {
            if !self.work.take(1) {
                return;
            }
            if !s.may_look(at, &self.ways) || !self.may_reach(&c.bounds) {
                at = c.after as usize;
                continue;
            }
            if tree.is_leaf(at) {
                for &j in &tree.order[c.range()] {
                    let j = j as usize;
                    if self.work.take(1) && self.may_reach(&s.face(j).bounds) {
                        self.meet(j);
                    }
                }
            }
            at += 1;
        }
    }

    fn meet(&mut self, j: usize) {
        let s = &self.search.surface;
        match self.start {
            Start::Face(i) => {
                if i != j {
                    self.face_to_face(i, j);
                }
                for k in 0..3 {
                    let side = Side::new(j, k);
                    if s.has_dent(side) || s.has_ridge(side) {
                        self.face_to_edge(i, side);
                    }
                    if s.has_pit(side) || s.has_top(side) {
                        self.face_to_corner(side);
                    }
                }
            }
            Start::Edge(e) => {
                let is_dent = self.search.surface.has_dent(e);
                for k in 0..3 {
                    let side = Side::new(j, k);
                    if !is_dent {
                        if s.has_ridge(side) {
                            self.ridge_to_ridge(e, side);
                        }
                        continue;
                    }
                    if s.has_dent(side) {
                        self.edge_to_edge(e, side);
                    }
                    if s.has_pit(side) {
                        self.edge_to_pit(e, side);
                    }
                }
            }
            Start::Pit(c) => {
                for k in 0..3 {
                    let side = Side::new(j, k);
                    if s.has_pit(side) {
                        self.pit_to_pit(c, side);
                    }
                }
            }
        }
    }

    fn keep(&mut self, thin: Thin) {
        self.limit = thin.thick;
        self.best = Some(thin);
    }

    /// Whether a box has one of two places, or there is no box
    fn is_asked(&self, ends: [Point; 2]) -> bool {
        self.search
            .asked
            .within
            .is_none_or(|b| ends.iter().any(|&p| b.holds(p)))
    }

    /// A way between two dents that lead away from each other on all sides, so that none beside it is shorter
    fn keep_if_clear(&mut self, from: Point, to: Point) {
        let thick = (to - from).len();
        if thick >= self.limit || thick <= NOTHING || !self.is_asked([from, to]) {
            return;
        }
        let way = Way { from, to, thick };
        if self.search.blocker(way, self.work).is_none() && self.search.stands(way) {
            self.keep(way.thin());
        }
    }

    fn face_to_face(&mut self, i: usize, j: usize) {
        let s = &self.search.surface;
        let (Some((plate, Some(own))), Some(out)) = (&self.plate, s.normal(j)) else {
            return;
        };
        if -out.dot(plate.out) < FACING {
            return;
        }
        let Some(shadow) = plate.shadow(s.face(j)) else {
            return;
        };
        let slope = Slope::new(plate, s.face(j).at[0], out);
        let halves = shadow.into_iter().chain([slope.above()]);
        let Some(piece) = halves
            .into_iter()
            .try_fold(own.clone(), |piece, half| piece.within(half, Rim::Side))
        else {
            return;
        };
        let narrow = self.room;
        let plate = *plate;
        let mut waiting = vec![piece];
        while let Some(piece) = waiting.pop() {
            // what neighbors have across from each other by rounding alone
            if piece.width() <= narrow {
                continue;
            }
            let mut places = thin_places(&piece, &slope, narrow);
            let mut has_step = false;
            while let Some(place) = places.pop() {
                let Place {
                    thick,
                    exact,
                    at,
                    rim,
                } = place;
                if thick >= self.limit || !self.work.take(1) {
                    break;
                }
                let from = plate.place(at);
                let depth = slope.at(at);
                let to = from.along(plate.out, -depth);
                let way = Way {
                    from,
                    to,
                    thick: depth,
                };
                if thick <= NOTHING {
                    // two faces that meet slowly are a wall down to where they do, and others are a tip.
                    // keep probing strictly inside the piece, capped so thickness stays well below NEAR on thick wedges
                    if long(slope.down) < SLOW {
                        let probe = if depth > 0.1 * NEAR {
                            let middle = piece.middle();
                            let delta = slope.at(middle) - thick;
                            let step = ((0.1 * NEAR - thick) / delta).min(ASIDE);
                            plate.place(mixed(exact, middle, step))
                        } else {
                            from
                        };
                        if self.search.is_nothing_between(probe, plate.out) {
                            self.keep(Thin {
                                thick,
                                at: plate.place(exact),
                            });
                        }
                    }
                    continue;
                }
                if let Some(b) = self.search.blocker(way, self.work) {
                    let t = self.search.surface.face(b);
                    let shadow = plate.shadow(t);
                    // a face that a way goes through has a shadow. The rest of the piece has other thin places
                    if let Some(shadow) = shadow {
                        // wider by rounding, so that the way itself is in it for sure and does not come again
                        waiting.extend(piece.without(shadow.map(|h| h.wider(narrow))));
                    }
                    break;
                }
                let [x, y] = slope.down;
                let on = plate.way([-x, -y]);
                let walls = Walls {
                    way,
                    least: thick,
                    on: if on.len() > 0.0 {
                        on.unit()
                    } else {
                        plate.way([1.0, 0.0])
                    },
                    fall: long(slope.down),
                    first: Follow::Face {
                        number: i,
                        at: from,
                    },
                    second: Follow::Face { number: j, at: to },
                    is_cut: rim == Rim::Box,
                    is_flat: true,
                };
                if !self.search.counts(&walls, self.work) {
                    continue;
                }
                if self.search.stands(way) {
                    self.keep(Thin {
                        thick,
                        at: way.thin().at,
                    });
                    break;
                }
                // the rest of the piece can stand out more
                if !has_step {
                    has_step = true;
                    let middle = piece.middle();
                    let others = piece.corners().map(|c| {
                        let at = mixed(c, middle, 0.1);
                        Place {
                            thick: slope.at(at),
                            exact: at,
                            at,
                            rim: Rim::Side,
                        }
                    });
                    places.extend(others);
                    in_order(&mut places);
                }
            }
        }
    }

    /// The edge of a dent or of a curve, straight below the face. Its depth changes evenly along it
    fn face_to_edge(&mut self, i: usize, side: Side) {
        let search = self.search;
        let s = &search.surface;
        let Some((plate, _)) = self.plate else { return };
        let ends = s.ends(side);
        let [a, b] = ends.map(|p| plate.below(p));
        let is_straight = if s.has_dent(side) {
            s.is_nearest_edge(side, -plate.out)
        } else {
            // the way comes out straight only where a curve has the same direction as the face
            (a.1 - b.1).abs() <= 8.0 * s.rounding && s.is_nearest_edge(side, plate.out)
        };
        if !is_straight {
            return;
        }
        let along = [b.0[0] - a.0[0], b.0[1] - a.0[1]];
        let far = long(along);
        // one that leans more has its deepest corner nearest to the face
        if far < FACING * (ends[1] - ends[0]).len() {
            return;
        }
        let mut all = Stretch::WHOLE.above_zero(a.1, b.1, End::Side);
        let beside = self.room;
        for half in plate.borders() {
            let (x, y) = (half.of(a.0), half.of(b.0));
            // an edge along the border may be off by rounding. For one that goes over it that would be a way beside the face,
            // and the face beyond the border has the rest of it
            let room = if (x - y).abs() > 4.0 * beside {
                0.0
            } else {
                beside
            };
            all = all.above_zero(x + room, y + room, End::Side);
        }
        let line = Line::new([plate.place(a.0), plate.place(b.0)], ends, far);
        self.along_line(&line, all, plate.out, |way, is_last| Walls {
            way,
            least: way.thick,
            on: plate.way(along).unit() * if is_last { 1.0 } else { -1.0 },
            fall: 0.0,
            first: Follow::Face {
                number: i,
                at: way.from,
            },
            second: Follow::Edge(if is_last { side } else { s.across(side) }),
            is_cut: false,
            is_flat: false,
        });
    }

    fn face_to_corner(&mut self, corner: Side) {
        let s = &self.search.surface;
        let Some((plate, _)) = &self.plate else {
            return;
        };
        let to = s.ends(corner)[0];
        let (at, depth) = plate.below(to);
        let beside = self.room;
        if depth > 0.0
            && depth < self.limit
            && plate.borders().iter().all(|h| h.of(at) >= -beside)
            && (s.has_pit(corner) && s.is_nearest_corner(corner, -plate.out)
                || s.has_top(corner) && s.is_nearest_corner(corner, plate.out))
        {
            let from = plate.place(at);
            self.keep_if_clear(from, to);
        }
    }

    /// Two edges of curves that cross each other. Those of one direction have a face on the other side
    fn ridge_to_ridge(&mut self, e: Side, f: Side) {
        let s = &self.search.surface;
        if let Some((from, to)) = square_to_both(s.ends(e), s.ends(f), self.room) {
            let way = (to - from).unit();
            if s.is_nearest_edge(e, way) && s.is_nearest_edge(f, -way) {
                self.keep_if_clear(from, to);
            }
        }
    }

    fn edge_to_edge(&mut self, e: Side, f: Side) {
        let search = self.search;
        let s = &search.surface;
        let ([a, b], [mut c, mut d]) = (s.ends(e), s.ends(f));
        let mut f = f;
        if a == c || a == d || b == c || b == d {
            return;
        }
        if (d - c).dot(b - a) < 0.0 {
            (c, d) = (d, c);
            f = s.across(f);
        }
        let (long, far) = ((b - a).len(), (d - c).len());
        let (u, v) = ((b - a) * (1.0 / long), (d - c) * (1.0 / far));
        let lean = u.dot(v);
        let (from, to) = ((c - a).dot(u), (d - a).dot(u));
        if lean < FACING {
            if let Some((from, to)) = square_to_both([a, b], [c, d], self.room) {
                let way = (to - from).unit();
                if s.is_nearest_edge(e, -way) && s.is_nearest_edge(f, way) {
                    self.keep_if_clear(from, to);
                }
            }
            return;
        }
        // the ways from the first one, each square to it, as long as they meet the second one
        let on_second = |x: f64| c.along(d - c, (x - from) / (to - from));
        let line = Line::new([a, b], [on_second(0.0), on_second(long)], long);
        let mut all = Stretch::WHOLE
            .above_zero(-from, long - from, End::Side)
            .above_zero(to, to - long, End::Side);
        let ends = line.ways();
        let beside = self.room;
        for (side, sign) in [(e, -1.0), (f, 1.0)] {
            for side in [side, s.across(side)] {
                let Some((into, _)) = s.way_to_face(side) else {
                    return;
                };
                let [x, y] = ends.map(|w| w.dot(into) * sign + beside);
                all = all.above_zero(x, y, End::Dent);
            }
            let Some(out) = s.way_out(side) else { return };
            let [x, y] = ends.map(|w| w.dot(out) * sign);
            all = all.above_zero(x, y, End::Dent);
        }
        let across = (self.ways[0] + self.ways[1]).unit();
        self.along_line(&line, all, across, |way, is_last| {
            let turned = |side: Side| if is_last { side } else { s.across(side) };
            Walls {
                way,
                least: way.thick,
                on: u * if is_last { 1.0 } else { -1.0 },
                fall: 0.0,
                first: Follow::Edge(turned(e)),
                second: Follow::Edge(turned(f)),
                is_cut: false,
                is_flat: false,
            }
        });
    }

    fn edge_to_pit(&mut self, e: Side, corner: Side) {
        let s = &self.search.surface;
        let [a, b] = s.ends(e);
        let to = s.ends(corner)[0];
        if to == a || to == b {
            return;
        }
        let along = b - a;
        let share = (to - a).dot(along) / along.dot(along);
        let room = self.room / along.len();
        if share < -room || share > 1.0 + room {
            return;
        }
        let from = a.along(along, share);
        let way = (to - from).unit();
        if s.is_nearest_edge(e, -way) && s.is_nearest_corner(corner, way) {
            self.keep_if_clear(from, to);
        }
    }

    fn pit_to_pit(&mut self, first: Side, corner: Side) {
        let s = &self.search.surface;
        let (from, to) = (s.ends(first)[0], s.ends(corner)[0]);
        if from == to {
            return;
        }
        let way = (to - from).unit();
        if s.is_nearest_corner(first, -way)
            && s.is_nearest_corner(corner, way)
            // two peaks across a gap look the same from each other
            && s.solid.tree.has_inside((from + to) * 0.5)
        {
            self.keep_if_clear(from, to);
        }
    }

    /// The thinnest wall among ways along a line. `walls` has both sides of one, by whether they go on toward the last way,
    /// and `across` is about where they lead
    fn along_line(
        &mut self,
        line: &Line,
        all: Stretch,
        across: Point,
        walls: impl Fn(Way, bool) -> Walls,
    ) {
        let search = self.search;
        let mut waiting = match search.asked.within {
            None => vec![all],
            Some(b) => line.within(all, &b).to_vec(),
        };
        while let Some(part) = waiting.pop() {
            if line.is_short(&part) || !self.work.take(1) {
                continue;
            }
            let least = line.shortest(&part, ASIDE);
            let Shortest {
                thick, way, end, ..
            } = least;
            if thick >= self.limit || matches!(end, Some((_, End::Dent))) {
                continue;
            }
            if thick <= NOTHING {
                if least.fall < SLOW {
                    let probe = if way.thick > 0.1 * NEAR {
                        let middle = (part.low + part.high) * 0.5;
                        let delta = line.at(middle).thick - thick;
                        let step = ((0.1 * NEAR - thick) / delta).min(ASIDE);
                        line.at(least.exact_share + (middle - least.exact_share) * step)
                            .from
                    } else {
                        way.from
                    };
                    if search.is_nothing_between(probe, across) {
                        self.keep(Thin {
                            thick,
                            at: least.exact.thin().at,
                        });
                    }
                }
                continue;
            }
            if let Some(b) = search.blocker(way, self.work) {
                let t = search.surface.face(b).at;
                let stands_in = |w: &Way| holds(t, w.from, w.to - w.from);
                waiting.extend(line.without(&part, least.share, stands_in));
                continue;
            }
            let is_thin = end.is_none_or(|(which, end)| {
                let walls = Walls {
                    least: thick,
                    fall: least.fall,
                    is_cut: end == End::Box,
                    ..walls(way, which == 1)
                };
                search.counts(&walls, self.work)
            });
            if !is_thin {
                continue;
            }
            // where the stretch is a step at its thinnest place, the rest of it can stand out more
            let others = [0.5, ASIDE, 1.0 - ASIDE]
                .map(|share| line.at(part.low + (part.high - part.low) * share));
            // pass `way` with its true segment length into `stands`, then report the exact endpoint thickness
            if search.stands(way) {
                self.keep(Thin {
                    thick,
                    at: way.thin().at,
                });
                continue;
            }
            let stands_out = |way: &Way| {
                way.thick < self.limit
                    && search.blocker(*way, self.work).is_none()
                    && search.stands(*way)
            };
            if let Some(way) = others.into_iter().find(stands_out) {
                self.keep(way.thin());
            }
        }
    }
}

/// Both ends of the way that is square to two edges, when it meets both of them
fn square_to_both([a, b]: [Point; 2], [c, d]: [Point; 2], beside: f64) -> Option<(Point, Point)> {
    let (long, far) = ((b - a).len(), (d - c).len());
    let (u, v) = ((b - a) * (1.0 / long), (d - c) * (1.0 / far));
    let lean = u.dot(v);
    let spread = 1.0 - lean * lean;
    let apart = c - a;
    let (x, y) = (apart.dot(u), apart.dot(v));
    let (p, q) = ((x - lean * y) / spread, (lean * x - y) / spread);
    let is_on = |p: f64, long: f64| p >= -beside && p <= long + beside;
    (spread > 1e-6 && is_on(p, long) && is_on(q, far)).then(|| (a.along(u, p), c.along(v, q)))
}

/// A thin place on a piece, keeping both its exact minimum corner and the shifted probe inside the piece
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub thick: f64,
    pub exact: Flat,
    pub at: Flat,
    pub rim: Rim,
}

/// The places of a piece where a wall below it can be thinnest, each with the thickness there, a place right beside it and
/// what it ends at. The thinnest one comes last
///
/// `least` is how far inside of the piece that place has to be for rounding to change nothing
pub(super) fn thin_places(piece: &Piece, slope: &Slope, least: f64) -> Vec<Place> {
    let [x, y] = slope.down;
    let steep = long(slope.down);
    let middle = piece.middle();
    if steep < SLOW {
        let ends = piece
            .sides()
            .zip(piece.sides().skip(1).chain(piece.sides().take(1)));
        // the corner between two sides
        let corners = ends.map(|((_, at, one), (_, _, other))| {
            let is_cut = one == Rim::Box || other == Rim::Box;
            (slope.at(at), at, if is_cut { Rim::Box } else { Rim::Side })
        });
        let Some((least, at, rim)) = corners.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return Vec::new();
        };
        return vec![if slope.at(middle) - least < BESIDE {
            Place {
                thick: least,
                exact: at,
                at: middle,
                rim: Rim::Side,
            }
        } else {
            Place {
                thick: least,
                exact: at,
                at: mixed(at, middle, ASIDE),
                rim,
            }
        }];
    }
    let on = [-x / steep, -y / steep];
    let wide = piece.width();
    // how straight a way on goes out through a side. The one that it goes through most counts also where a piece is so sharp
    // that it runs along all of them
    let through = |a: Flat, b: Flat| {
        let side = [b[0] - a[0], b[1] - a[1]];
        (side[1] * on[0] - side[0] * on[1]) / long(side).max(f64::MIN_POSITIVE)
    };
    let most = piece
        .sides()
        .map(|(a, b, _)| through(a, b))
        .fold(0.0, f64::max);
    let least_through = ASIDE.min(0.5 * most);
    let mut out: Vec<Place> = piece
        .sides()
        .filter_map(|(a, b, rim)| {
            let side = [b[0] - a[0], b[1] - a[1]];
            let size = long(side);
            if size <= 0.0 {
                return None;
            }
            // out of the piece, whose corners go around to the left
            let out = [side[1] / size, -side[0] / size];
            let through = through(a, b);
            if through <= least_through {
                return None;
            }
            let (low, high) = if slope.at(a) <= slope.at(b) {
                (a, b)
            } else {
                (b, a)
            };
            // where the side is an end that gets sharp, it is one from the first place on that is not
            let (thin, thick) = (slope.at(low), slope.at(high));
            if thick <= SHARP {
                return None;
            }
            let low = if thin < SHARP {
                mixed(low, high, (SHARP - thin) / (thick - thin))
            } else {
                low
            };
            // a way on from here leaves through this side and no other one. It is hardly thicker than the one right at the
            // corner, which it stands for
            let share = ASIDE * slope.at(low) / (thick - slope.at(low)).max(f64::MIN_POSITIVE);
            let near = mixed(low, high, share.min(2.0 * ASIDE));
            // so near to the side that the walk along `on` (distance `inside / through`) still ends at once
            let inside = (ASIDE / 2.0 * size * through)
                .min(ASIDE * wide)
                .min((AT_ONCE / 2.0 * slope.at(low) * through).max(least));
            // at a sharp corner that can lead out of the piece again
            let inside = inside.min(0.5 * room_behind(piece, near, out));
            let near = [near[0] - inside * out[0], near[1] - inside * out[1]];
            Some(Place {
                thick: slope.at(low),
                exact: low,
                at: near,
                rim,
            })
        })
        .collect();
    in_order(&mut out);
    out
}

/// The thinnest place last, to be taken first
fn in_order(places: &mut [Place]) {
    places.sort_by(|a, b| b.thick.total_cmp(&a.thick));
}

/// How far a piece goes on from a place of it, against a way out
fn room_behind(piece: &Piece, at: Flat, out: Flat) -> f64 {
    piece
        .sides()
        .filter_map(|(a, b, _)| {
            let side = [b[0] - a[0], b[1] - a[1]];
            // both as many times the length of the side
            let beside = side[0] * (at[1] - a[1]) - side[1] * (at[0] - a[0]);
            let toward = side[0] * out[1] - side[1] * out[0];
            (toward > 0.0).then(|| (beside / toward).max(0.0))
        })
        .fold(f64::INFINITY, f64::min)
}
