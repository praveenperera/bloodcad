//! Wedges, of which only the tip is too thin

use bloodcad_kernel::{ORIGIN, Plane, Probe, V2, V3, WidthAt, v2};

use super::{HALF_LAYER, ONE_LEVEL, SKIN};

/// How finely a stroke is followed away from its cut, in mm
const TIP_STEP: f64 = 0.01;

/// A wedge loses at least this much width per mm on its way to its end, which are 8 degrees between
/// its sides. A wall that loses less is too thin over several mm
const TIP_CLOSES: f64 = 0.14;

/// A stroke that leans moves aside by at most this much from one step to the next, in mm. Those that
/// lean more are floors
const TIP_LEAN: f64 = 2.0 * TIP_STEP;

/// So far a stroke is followed at first, in mm. For most that is enough to see that they are no wedge
const FIRST_REACH: f64 = 0.5;

/// More than this from one step to the next is something else beside the stroke, in mm
const TIP_JUMP: f64 = 0.1;

/// The most that a rib may reach out of a wall when its thin end stands on something, in mm. Letters
/// and marks are 0.4 to 1 mm deep as a rule, and what is left between two of them hangs on the wall
/// behind along all of its height, so it carries nothing. The longer a rib is, the less the wall
/// holds it
pub(super) const RIB: f64 = 1.0;

/// Up to this many mm the length of a rib is measured, to tell how much too long it is
const LONGEST_RIB: f64 = 3.0;

/// Two ways to work out one height differ by less than this, in mm
const ROUNDING: f64 = 1e-9;

/// So many groups of faces are made at most
const MOST_GROUPS: usize = 256;

/// Along a stroke, the air beyond its thin end is looked for in steps of this many mm
const ALONG_STEP: f64 = 0.05;

/// The upright pictures of a stroke are this far beside its middle, as shares of its width
const ASIDE_SHARES: [f64; 3] = [0.0, 0.25, -0.25];

/// Where a face passes through an upright picture of a stroke. There, x is across the stroke and y
/// away from the cut
#[derive(Clone, Copy)]
struct Side {
    a: V2,
    b: V2,
    /// Whether the material ends there towards +x
    leaves: bool,
}

/// Things in groups by the heights that they reach over, so that a question about one height goes
/// through few of them
struct ByHeight<T> {
    low: f64,
    /// How many groups there are for each mm
    scale: f64,
    groups: Vec<Vec<T>>,
}

impl<T: Copy> ByHeight<T> {
    /// The heights of a thing are those of its corners
    fn new<const N: usize>(all: &[T], heights: impl Fn(&T) -> [f64; N]) -> Self {
        let span = |t: &T| {
            let none = (f64::INFINITY, f64::NEG_INFINITY);
            let (low, high) = heights(t)
                .into_iter()
                .fold(none, |(low, high), z| (low.min(z), high.max(z)));
            (low - ROUNDING, high + ROUNDING)
        };
        let none = (f64::INFINITY, f64::NEG_INFINITY);
        let (low, high) = all
            .iter()
            .map(span)
            .fold(none, |a, b| (a.0.min(b.0), a.1.max(b.1)));
        // so many that each thing is in two of them on average
        let shares: f64 = all
            .iter()
            .map(span)
            .map(|(from, to)| (to - from) / (high - low))
            .sum();
        let count = ((all.len() as f64 / shares) as usize).clamp(1, MOST_GROUPS);
        let mut out = Self {
            low,
            scale: count as f64 / (high - low),
            groups: vec![Vec::new(); count],
        };
        for t in all {
            let (from, to) = span(t);
            let (from, to) = (out.group_of(from), out.group_of(to));
            for group in &mut out.groups[from..=to] {
                group.push(*t);
            }
        }
        out
    }

    fn group_of(&self, height: f64) -> usize {
        // a height below all of them becomes 0
        (((height - self.low) * self.scale) as usize).min(self.groups.len() - 1)
    }

    /// All that reach over a height, and some others
    fn at(&self, height: f64) -> &[T] {
        &self.groups[self.group_of(height)]
    }
}

/// What is around a place in the picture
#[derive(Clone, Copy)]
enum Around {
    Room(Room),
    /// Material that has no side close by
    Solid,
    Air,
}

/// The material between two sides at one height
#[derive(Clone, Copy)]
struct Room {
    from: f64,
    to: f64,
}

impl Room {
    fn width(self) -> f64 {
        self.to - self.from
    }

    fn middle(self) -> f64 {
        (self.from + self.to) / 2.0
    }
}

/// What the thin end of a wedge is
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ThinEnd {
    /// Only air is beyond it
    InAir,
    /// The wedge is a rib. At every height where it is too thin it has air at one end, and this far
    /// from that at most a wall that is wide enough. That is the same wall all the way up, and the
    /// thin end can stand on something
    OnWall { reach: f64 },
}

/// How a stroke goes on from its cut
struct Followed {
    /// From the cut on, in steps of `TIP_STEP`
    rooms: Vec<Room>,
    end: End,
}

impl Followed {
    fn far(&self) -> f64 {
        TIP_STEP * (self.rooms.len() - 1) as f64
    }

    /// Its width where it ends
    fn width(&self) -> f64 {
        self.rooms[self.rooms.len() - 1].width()
    }
}

/// Why a stroke is not followed any farther
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// It gets as wide as it has to be, step by step
    WideEnough,
    /// Nothing is left of it, and only air is around the place where it was
    Air,
    /// It comes at once to something that is as wide as it has to be
    Wall,
    /// Nothing is left of it in the picture, but something is beside the place where it was
    Beside,
    /// It comes to something that is wider and still too thin
    Wider,
    /// It is still too thin as far away as it is followed
    GoesOn,
}

/// Where a rib ends, along its length at one height
#[derive(Clone, Copy)]
struct Rib {
    /// How far the wall is, positive or negative for the way to it
    wall: f64,
    /// From the air to the wall
    reach: f64,
}

/// Whether a stroke is only the thin end of something that is wide enough, in air or on a wall
pub(super) fn is_end(solid: &Probe, plane: Plane, stroke: WidthAt, least: f64) -> bool {
    match thin_end(solid, plane, stroke, least) {
        Some(ThinEnd::InAir) => true,
        Some(ThinEnd::OnWall { reach }) => reach <= RIB + ONE_LEVEL,
        None => false,
    }
}

/// The thin end of the wedge that a stroke in a cut is part of, such as the one that is left between
/// two strokes of a letter in a wall. None when it is part of none
///
/// Such a wedge is as wide as a stroke has to be a little farther on, and closes quickly the other
/// way, so only its tip is too thin. The steps of `goes_on` cannot tell, as they find the wall
/// behind the letter
///
/// A foot on the bed is no tip, since the part stands on it. For the same reason a wedge whose thin
/// end stands on other material is none, as the wall beside a dovetail slot. The one exception is a
/// rib on a wall, which holds it all the way up. What is not sure is none either
pub(super) fn thin_end(
    solid: &Probe,
    plane: Plane,
    stroke: WidthAt,
    least: f64,
) -> Option<ThinEnd> {
    let at = plane.to_world(stroke.at);
    let up = plane.normal().vector();
    let reach = least / TIP_CLOSES;
    if FIRST_REACH < reach {
        match may_be_wedge(solid, at, up, stroke, least) {
            MayBeWedge::No => return None,
            MayBeWedge::InAir => return Some(ThinEnd::InAir),
            MayBeWedge::Maybe => {}
        }
    }
    let faces = solid.faces_near(at, reach + least);
    let near = ByHeight::new(&faces, |f| f.map(|p| p.dot(up)));
    // the circle in the stroke can touch the front of the wall too, and the place can lie on the
    // border to what is behind. Across a stroke there is as much material as it is wide
    let band = 0.25 * stroke.width + 1e-6;
    ways_across(near.at(at.dot(up)), at, up, stroke.width)
        .into_iter()
        .find_map(|across| {
            let along = up.cross(across);
            let slab = faces_in_slab(&faces, at, along, band);
            ASIDE_SHARES.into_iter().find_map(|aside| {
                let place = at + along * (aside * stroke.width);
                let sides = sides_in(&slab, place, across, up, along);
                let room = room_at(&sides, 0.0, 0.0)?;
                if (room.width() - stroke.width).abs() > 0.1 * stroke.width {
                    return None;
                }
                let wedge = Wedge {
                    solid,
                    near: &near,
                    place,
                    across,
                    up,
                    third: Some(along),
                    sides: &sides,
                    room,
                    least,
                    reach,
                };
                [1.0, -1.0]
                    .into_iter()
                    .find_map(|way| wedge.thin_end(way, at.z, up.z))
            })
        })
}

enum MayBeWedge {
    No,
    /// Already proved to be a wedge ending in air within `FIRST_REACH`
    InAir,
    Maybe,
}

/// Whether a stroke can be part of a wedge, seen from what is close to it. False only when all of the ways that
/// [`thin_end`] looks at end close by, and not as a wedge does
fn may_be_wedge(solid: &Probe, at: V3, up: V3, stroke: WidthAt, least: f64) -> MayBeWedge {
    // a stroke moves aside by at most `TIP_LEAN` in each step
    let aside = FIRST_REACH * TIP_LEAN / TIP_STEP;
    let faces = solid.faces_near(at, aside + least + TIP_JUMP);
    let near = ByHeight::new(&faces, |f| f.map(|p| p.dot(up)));
    let band = 0.25 * stroke.width + 1e-6;
    let mut maybe = false;
    for across in ways_across(near.at(at.dot(up)), at, up, stroke.width) {
        let along = up.cross(across);
        let slab = faces_in_slab(&faces, at, along, band);
        for share in ASIDE_SHARES {
            let place = at + along * (share * stroke.width);
            let sides = sides_in(&slab, place, across, up, along);
            let Some(room) = room_at(&sides, 0.0, 0.0) else {
                continue;
            };
            let wedge = Wedge {
                solid,
                near: &near,
                place,
                across,
                up,
                third: Some(along),
                sides: &sides,
                room,
                least,
                reach: FIRST_REACH,
            };
            let matches_width = (room.width() - stroke.width).abs() <= 0.1 * stroke.width;
            for way in [1.0, -1.0] {
                let ends = wedge.follow(way);
                if matches!(ends.end, End::WideEnough | End::Wider) {
                    continue;
                }
                let opens = wedge.follow_open(-way, ends.far());
                if matches!(opens.end, End::WideEnough | End::GoesOn) {
                    if matches_width
                        && ends.end == End::Air
                        && opens.end == End::WideEnough
                        && ends.width() <= 1.01 * room.width()
                        && at.z + way * ends.far() * up.z >= HALF_LAYER
                        && least - ends.width() >= TIP_CLOSES * (opens.far() + ends.far())
                    {
                        return MayBeWedge::InAir;
                    }
                    maybe = true;
                }
            }
        }
    }
    if maybe {
        MayBeWedge::Maybe
    } else {
        MayBeWedge::No
    }
}

/// Faces that come within `band` of the plane through `at` with normal `along`
fn faces_in_slab(faces: &[[V3; 3]], at: V3, along: V3, band: f64) -> Vec<[V3; 3]> {
    faces
        .iter()
        .copied()
        .filter(|f| {
            let d = f.map(|p| (p - at).dot(along));
            d[0].min(d[1]).min(d[2]) <= band && d[0].max(d[1]).max(d[2]) >= -band
        })
        .collect()
}

/// What may be a wedge, cut where it is too thin
struct Wedge<'a> {
    solid: &'a Probe,
    /// The faces close to it
    near: &'a ByHeight<[V3; 3]>,
    /// Where the picture has its middle
    place: V3,
    /// The way of x in the picture
    across: V3,
    /// The way of y in the picture, away from the cut
    up: V3,
    /// The third way, if what lies that way of an end counts. In a level picture that is up and down,
    /// where a rib may stand on something
    third: Option<V3>,
    sides: &'a ByHeight<Side>,
    /// The stroke in the cut
    room: Room,
    /// How wide a stroke has to be
    least: f64,
    /// How far to follow it
    reach: f64,
}

impl Wedge<'_> {
    /// The end of the stroke where it is wide enough soon on one side of its cut, and closes quickly
    /// on the other, which `way` points to
    fn thin_end(&self, way: f64, height: f64, rise: f64) -> Option<ThinEnd> {
        let ends = self.follow(way);
        if !matches!(ends.end, End::Air | End::Beside | End::Wall) {
            return None;
        }
        let opens = self.follow_open(-way, ends.far());
        let is_wedge = opens.end == End::WideEnough
            && ends.width() <= 1.01 * self.room.width()
            && height + way * ends.far() * rise >= HALF_LAYER
            && self.least - ends.width() >= TIP_CLOSES * (opens.far() + ends.far());
        if !is_wedge {
            return None;
        }
        let is_free = match ends.end {
            End::Air => true,
            End::Beside => self.is_free_along(&ends, way),
            _ => false,
        };
        if is_free {
            return Some(ThinEnd::InAir);
        }
        self.reach_on_wall(&ends, &opens, way)
            .map(|reach| ThinEnd::OnWall { reach })
    }

    /// Whether there is only air beyond the thin end along all of the stroke, but for the walls that
    /// it goes between. Up to `LONGEST_RIB` both ways
    fn is_free_along(&self, ends: &Followed, way: f64) -> bool {
        let last = ends.rooms[ends.rooms.len() - 1];
        let clear = 0.5 * last.width() + TIP_LEAN;
        let Some(level) = self.level(way * (ends.far() - 0.5 * TIP_STEP), last) else {
            return false;
        };
        let far = |followed: Followed| match followed.end {
            End::Air | End::GoesOn => Some(followed.far()),
            End::Wall | End::WideEnough => Some(followed.far() - clear),
            End::Beside | End::Wider => None,
        };
        let [Some(one), Some(two)] = level.map(far) else {
            return false;
        };
        let end =
            self.place + self.across * last.middle() + self.up * (way * (ends.far() + TIP_STEP));
        let along = self.up.cross(self.across);
        let clear_air = |place: V3| {
            [0.0, TIP_LEAN, -TIP_LEAN, clear, -clear]
                .into_iter()
                .all(|x| !self.solid.contains(place + self.across * x))
        };
        if one + two < 0.0 {
            // two thick walls beside a short arch crown sit closer than `2 * clear`; check air at
            // the midpoint between them so a solid floor under a dovetail slot still fails
            return clear_air(end + along * (0.5 * (one - two)));
        }
        let steps = ((one + two) / ALONG_STEP).floor();
        (0..=steps as usize).all(|i| clear_air(end + along * (ALONG_STEP * i as f64 - two)))
    }

    /// The most that the stroke reaches out of one wall, over all heights at which it is too thin.
    /// None where it does not, or out of another one
    fn reach_on_wall(&self, ends: &Followed, opens: &Followed, way: f64) -> Option<f64> {
        // between two steps, as none of them is at the height of a corner then
        let between = |rooms: &[Room], way: f64| -> Vec<(f64, Room)> {
            let pairs = rooms.windows(2).enumerate();
            pairs
                .map(|(i, pair)| {
                    let middle = Room {
                        from: 0.5 * (pair[0].from + pair[1].from),
                        to: 0.5 * (pair[0].to + pair[1].to),
                    };
                    (way * TIP_STEP * (i as f64 + 0.5), middle)
                })
                .collect()
        };
        let thinnest_first = between(&ends.rooms, way).into_iter().rev();
        let mut before: Option<Rib> = None;
        let mut reach: f64 = 0.0;
        for (y, room) in thinnest_first.chain(between(&opens.rooms, -way)) {
            if room.width() >= self.least {
                break;
            }
            let rib = self.rib(y, room)?;
            // a wall that leans moves a little with each step, and another one is somewhere else
            if before.is_some_and(|b| (b.wall - rib.wall).abs() > TIP_LEAN + ONE_LEVEL) {
                return None;
            }
            reach = reach.max(rib.reach);
            before = Some(rib);
        }
        before.map(|_| reach)
    }

    /// The stroke at the height `y` as a rib
    fn rib(&self, y: f64, room: Room) -> Option<Rib> {
        let [one, two] = self.level(y, room)?;
        let reach = one.far() + two.far();
        let is_wall = |end| matches!(end, End::Wall | End::WideEnough);
        let wall = match (one.end, two.end) {
            (wall, End::Air) if is_wall(wall) => one.far(),
            (End::Air, wall) if is_wall(wall) => -two.far(),
            _ => return None,
        };
        (reach <= LONGEST_RIB).then_some(Rib { wall, reach })
    }

    /// How the stroke goes on along its length at the height `y`, one way and the other
    fn level(&self, y: f64, room: Room) -> Option<[Followed; 2]> {
        let along = self.up.cross(self.across);
        let place = self.place + self.up * y + self.across * room.middle();
        let faces = self.near.at(place.dot(self.up));
        let sides = sides_in(faces, place, self.across, along, self.up);
        let level = Wedge {
            place,
            up: along,
            third: None,
            sides: &sides,
            room: room_at(&sides, 0.0, 0.0)?,
            reach: LONGEST_RIB,
            ..*self
        };
        Some([1.0, -1.0].map(|way| level.follow(way)))
    }

    /// Follows the stroke up for a `way` of 1 and down for -1
    fn follow(&self, way: f64) -> Followed {
        self.follow_with(way, None)
    }

    /// Follows toward the wide end of a wedge; a curved arch or horizontal cylinder widens faster
    /// than `TIP_JUMP` per step at its tangent bottom, which is allowed only while the whole thin
    /// span stays below one layer (`SKIN`)
    fn follow_open(&self, way: f64, ends_far: f64) -> Followed {
        self.follow_with(way, Some(ends_far))
    }

    fn follow_with(&self, way: f64, open_from: Option<f64>) -> Followed {
        let mut rooms = vec![self.room];
        let mut room = self.room;
        let mut before = room.middle();
        let end = loop {
            let far = TIP_STEP * rooms.len() as f64;
            if far > self.reach {
                break End::GoesOn;
            }
            let fast_arch = open_from.is_some_and(|e| e + far < SKIN);
            // a wedge may lean to one side
            let onward = 2.0 * room.middle() - before;
            let found = match self.goes_on_in(room, onward, way * far) {
                Around::Room(found) => found,
                Around::Solid if fast_arch => break End::WideEnough,
                Around::Solid => break End::Wall,
                Around::Air if self.is_alone(room, onward, way * far) => break End::Air,
                Around::Air => break End::Beside,
            };
            if found.width() > room.width() + TIP_JUMP && !fast_arch {
                break if found.width() >= self.least {
                    End::Wall
                } else {
                    End::Wider
                };
            }
            before = room.middle();
            room = found;
            rooms.push(room);
            if room.width() >= self.least {
                break End::WideEnough;
            }
        };
        Followed { rooms, end }
    }

    /// What follows a room at the height `y`. That is around `x`, or beside it where the middle has
    /// stepped out of a stroke that leans
    fn goes_on_in(&self, room: Room, x: f64, y: f64) -> Around {
        let around = self.around(x, y);
        if !matches!(around, Around::Air) {
            return around;
        }
        let span = room.from - TIP_LEAN..=room.to + TIP_LEAN;
        self.sides
            .at(y)
            .iter()
            .filter_map(|s| Some((s.crossing(y)?, s.leaves)))
            .filter(|(at, _)| span.contains(at))
            .map(|(at, leaves)| self.around(if leaves { at.next_down() } else { at.next_up() }, y))
            .find(|a| !matches!(a, Around::Air))
            .unwrap_or(Around::Air)
    }

    /// Whether only air is around the place where the picture shows nothing more of a room. A
    /// stroke that is not much longer than wide can lean out of the picture
    fn is_alone(&self, room: Room, x: f64, y: f64) -> bool {
        let around = |far: f64| {
            let slant = far * std::f64::consts::FRAC_1_SQRT_2;
            let third = self.third.into_iter().flat_map(move |third| {
                [
                    third * far,
                    third * -far,
                    self.across * slant + third * slant,
                    self.across * slant - third * slant,
                    self.across * -slant + third * slant,
                    self.across * -slant - third * slant,
                ]
            });
            [self.across * far, self.across * -far]
                .into_iter()
                .chain(third)
        };
        let end = self.place + self.across * x + self.up * y;
        [TIP_LEAN, 0.5 * room.width() + TIP_LEAN]
            .into_iter()
            .flat_map(around)
            .chain([ORIGIN])
            .all(|d| !self.solid.contains(end + d))
    }

    /// What is around a place in the picture
    fn around(&self, x: f64, y: f64) -> Around {
        match sides_beside(self.sides, x, y) {
            (Some((from, false)), Some((to, true))) => Around::Room(Room { from, to }),
            (Some((_, false)), None) | (None, Some((_, true))) => Around::Solid,
            (None, None)
                if self
                    .solid
                    .contains(self.place + self.across * x + self.up * y) =>
            {
                Around::Solid
            }
            _ => Around::Air,
        }
    }
}

impl Side {
    /// Where it comes through a height of the picture
    fn crossing(&self, y: f64) -> Option<f64> {
        let (a, b) = (self.a, self.b);
        ((a.y > y) != (b.y > y)).then(|| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y))
    }
}

/// The material around a place in the picture. None when that is in the air or has no side close by
fn room_at(sides: &ByHeight<Side>, x: f64, y: f64) -> Option<Room> {
    match sides_beside(sides, x, y) {
        (Some((from, false)), Some((to, true))) => Some(Room { from, to }),
        _ => None,
    }
}

/// The nearest side each way from a place in the picture, with whether the material ends there
/// towards +x
fn sides_beside(
    sides: &ByHeight<Side>,
    x: f64,
    y: f64,
) -> (Option<(f64, bool)>, Option<(f64, bool)>) {
    let mut left: Option<(f64, bool)> = None;
    let mut right: Option<(f64, bool)> = None;
    for s in sides.at(y) {
        let Some(here) = s.crossing(y) else {
            continue;
        };
        if here > x {
            if right.is_none_or(|r| here < r.0) {
                right = Some((here, s.leaves));
            }
        } else if left.is_none_or(|l| here > l.0) {
            left = Some((here, s.leaves));
        }
    }
    (left, right)
}

/// The ways within a cut from the middle of a stroke to the sides that its circle touches
fn ways_across(faces: &[[V3; 3]], at: V3, up: V3, width: f64) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::new();
    for &f in faces {
        let Some([a, b]) = crossing(f, at, up) else {
            continue;
        };
        let line = b - a;
        let t = if line.dot(line) > 0.0 {
            (-a.dot(line) / line.dot(line)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let way = a + line * t;
        let far = way.len();
        if far == 0.0 || far > 0.51 * width {
            continue;
        }
        let unit = way * (1.0 / far);
        // both sides of a stroke give the same way, but for its sign
        if !out.iter().any(|w| w.dot(unit).abs() > 0.999) {
            out.push(unit);
        }
    }
    out
}

/// Where a face passes through the plane at a place, seen from that place
fn crossing(face: [V3; 3], at: V3, normal: V3) -> Option<[V3; 2]> {
    let [a, b, c] = face;
    let mut ends = [(a, b), (b, c), (c, a)].into_iter().filter_map(|(a, b)| {
        let (h, i) = ((a - at).dot(normal), (b - at).dot(normal));
        ((h > 0.0) != (i > 0.0)).then(|| a + (b - a) * (h / (h - i)) - at)
    });
    Some([ends.next()?, ends.next()?])
}

fn sides_in(faces: &[[V3; 3]], at: V3, across: V3, up: V3, along: V3) -> ByHeight<Side> {
    let sides = faces.iter().filter_map(|&f| {
        let [a, b] = crossing(f, at, along)?.map(|p| v2(p.dot(across), p.dot(up)));
        let leaves = (f[1] - f[0]).cross(f[2] - f[0]).dot(across) > 0.0;
        Some(Side { a, b, leaves })
    });
    ByHeight::new(&sides.collect::<Vec<_>>(), |s| [s.a.y, s.b.y])
}
