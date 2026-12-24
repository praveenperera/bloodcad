//! Where a part changes when one of its round holes or bosses does

use bloodcad_kernel::trig::{hypot, tan};
use bloodcad_kernel::{Bounds, Feature, FeatureKind, HoleEnd, RoundRow, RowEnd, Solid, V3, v3};

use super::{FACETS, Wanted, round_box};

/// Farther than this from a wall, a point is clear of its facets
pub(super) const CLEAR: f64 = 2.0 * FACETS;

/// The way that a round hole or boss takes through a part
#[derive(Clone, Copy, Debug)]
pub(super) struct Tube {
    at: V3,
    axis: V3,
    length: f64,
    /// The largest radius, which can be that of its head
    widest: f64,
    is_one_wide: bool,
    head: Option<Head>,
}

/// The head of a hole that its row does not hold, as the cone meets the hole a little beside its
/// rim. Only the feature tells it
#[derive(Clone, Copy, Debug)]
struct Head {
    /// How far the row begins behind the mouth
    length: f64,
    radius: f64,
    /// How much narrower it gets for each mm
    slope: f64,
}

impl Head {
    fn of(feature: &Feature, row: &RoundRow) -> Option<Self> {
        let length = (row.at - feature.at()).dot(row.axis.vector());
        let FeatureKind::Hole {
            mouth: HoleEnd::Countersink { radius, degrees },
            ..
        } = feature.kind()
        else {
            return None;
        };
        (length > 1e-3).then(|| Self {
            length,
            radius,
            slope: tan(degrees.to_radians() / 2.0),
        })
    }
}

impl Tube {
    pub(super) fn of(feature: &Feature, row: &RoundRow) -> Self {
        let head = Head::of(feature, row);
        let (above, radius) = head.map_or((0.0, 0.0), |h| (h.length, h.radius));
        let steps = row.steps.iter();
        let widest = steps.fold(radius, |w: f64, s| w.max(s.from).max(s.to));
        let mut steps = row.steps.iter();
        let axis = row.axis.vector();
        Self {
            at: row.at - axis * above,
            axis,
            length: above + row.length(),
            widest,
            is_one_wide: steps.all(|s| s.from == widest && s.to == widest),
            head,
        }
    }

    /// How far a point lies along the axis and from it
    fn on_axis(&self, p: V3) -> (f64, f64) {
        let along = (p - self.at).dot(self.axis);
        (along, (p - self.at - self.axis * along).len())
    }

    pub(super) fn bounds(&self) -> Bounds {
        let ends = [self.at, self.at + self.axis * self.length];
        round_box(ends, self.axis, self.widest)
    }

    /// Whether a point lies in line with it, or close to its wall
    fn is_in_line(&self, p: V3) -> bool {
        self.on_axis(p).1 < self.widest + CLEAR
    }
}

/// What else the part had before, so that an edit does not get the blame for it
#[derive(Clone, Debug, Default)]
pub(super) struct Others {
    holes: Vec<Tube>,
    /// Around grooves, pockets, slots and the like
    hollows: Vec<Bounds>,
    /// Pins, and the cores of ring grooves
    pins: Vec<Tube>,
}

impl Others {
    /// All but the feature that an edit means
    pub(super) fn of(part: &Solid, own: Option<&Feature>) -> Self {
        let mut out = Self::default();
        let Ok(t) = part.topology() else {
            return out;
        };
        let own = own.map(Feature::number);
        for f in t.features().iter() {
            let is_own = |n: usize| own == Some(n);
            if is_own(f.number())
                || f.row()
                    .is_some_and(|r| r.features.iter().any(|&n| is_own(n)))
            {
                continue;
            }
            match f.row().filter(|r| r.long.is_none()) {
                Some(r) if r.hollow => out.holes.push(Tube::of(f, r)),
                Some(r) => out.pins.push(Tube::of(f, r)),
                None if f.kind().is_hollow() => {
                    let corners = f.triangles().iter().flat_map(|&t| part.triangle(t));
                    out.hollows.push(box_around(corners));
                }
                None => {}
            }
        }
        out
    }

    /// Whether another hollow can be the reason that there is nothing at a point
    pub(super) fn may_open(&self, p: V3) -> bool {
        self.holes.iter().any(|t| t.is_in_line(p))
            || self.hollows.iter().any(|&b| holds(grown(b, CLEAR), p))
    }

    /// How deep a point lies in something that stands in a hole of this radius, and stays when the
    /// hole moves. Below zero outside
    fn depth_in_pins(&self, radius: f64, p: V3) -> f64 {
        let deep = |t: &Tube| {
            let (along, radial) = t.on_axis(p);
            (t.widest - radial).min(along).min(t.length - along)
        };
        let pins = self.pins.iter().filter(|t| t.widest < radius);
        pins.map(deep).fold(f64::NEG_INFINITY, f64::max)
    }
}

/// The room that a round hole or boss takes up
pub(super) struct Room<'a> {
    row: &'a RoundRow,
    tube: Tube,
    /// Whether half a ball of the same radius goes on where the wall ends
    has_ball: bool,
    /// Between these places along the axis the wall is there on all sides. A slanted end leaves
    /// some of them open farther in
    all_around: [f64; 2],
}

impl<'a> Room<'a> {
    pub(super) fn of(feature: &Feature, row: &'a RoundRow, part: &Solid) -> Self {
        let has_ball = matches!(
            feature.kind(),
            FeatureKind::Hole {
                floor: HoleEnd::Ball,
                ..
            }
        );
        let mut all_around = [f64::NEG_INFINITY, f64::INFINITY];
        let tube = Tube::of(feature, row);
        let corners = feature.triangles().iter().flat_map(|&t| part.triangle(t));
        for (along, radial) in corners.map(|p| tube.on_axis(p)) {
            if along < 0.5 * tube.length {
                // the rim of a head tells where the wall around it begins
                if row.ends[0] != RowEnd::Level && radial > tube.widest - CLEAR {
                    all_around[0] = along.max(all_around[0]);
                }
            } else if row.ends[1] != RowEnd::Level {
                all_around[1] = along.min(all_around[1]);
            }
        }
        Self {
            row,
            tube,
            has_ball,
            all_around,
        }
    }

    /// Whether a point lies beyond the first or last place where the wall is there on all sides
    fn is_slanted_at(&self, p: V3) -> bool {
        let [first, last] = self.all_around;
        let (along, _) = self.tube.on_axis(p);
        along < first || along > last
    }

    /// How deep a point lies in it with this radius. Below zero outside
    fn depth(&self, radius: f64, p: V3) -> f64 {
        let (along, radial) = self.tube.on_axis(p);
        let beyond = along - self.tube.length;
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

    /// The radius at a place along the axis
    fn radius_at(&self, along: f64) -> f64 {
        match self.tube.head {
            Some(h) if along < h.length => {
                (h.radius - along * h.slope).max(self.row.radius_at(0.0))
            }
            head => self.row.radius_at(along - head.map_or(0.0, |h| h.length)),
        }
    }

    /// The same with the radius that it has there. On a cone the wall is nearer than that tells, and
    /// half of it is on the safe side for all that go up to 120 degrees
    fn depth_here(&self, p: V3) -> f64 {
        let (along, _) = self.tube.on_axis(p);
        let depth = self.depth(self.radius_at(along.clamp(0.0, self.tube.length)), p);
        if self.tube.is_one_wide {
            depth
        } else {
            0.5 * depth
        }
    }

    pub(super) fn resized(&self, radius: f64, p: V3) -> Wanted {
        let was = self.depth(self.row.steps[0].from, p);
        let is = self.depth(radius, p);
        if was.abs() < CLEAR || is.abs() < CLEAR {
            Wanted::Unsaid
        } else if (was > 0.0) == (is > 0.0) {
            Wanted::AsBefore(p)
        } else if self.row.hollow == (is > 0.0) {
            Wanted::Nothing
        } else {
            Wanted::Material
        }
    }

    pub(super) fn moved(&self, by: V3, p: V3, others: &Others) -> Wanted {
        if self.row.hollow {
            return self.moved_hole(by, p, others);
        }
        let Tube {
            widest,
            is_one_wide,
            ..
        } = self.tube;
        let (there, here) = (self.depth(widest, p - by), self.depth(widest, p));
        if there.abs() < CLEAR || here.abs() < CLEAR {
            return Wanted::Unsaid;
        }
        match (there > 0.0, here > 0.0) {
            (false, false) => Wanted::AsBefore(p),
            // holes in a boss stay where they are
            (true, true) if is_one_wide => Wanted::AsBefore(p),
            (true, false) if is_one_wide => Wanted::Material,
            (true, _) => Wanted::AsBefore(p - by),
            (false, true) => Wanted::Nothing,
        }
    }

    fn moved_hole(&self, by: V3, p: V3, others: &Others) -> Wanted {
        let (there, here) = (self.depth_here(p - by), self.depth_here(p));
        if there.abs() < CLEAR || here.abs() < CLEAR {
            return Wanted::Unsaid;
        }
        if there > 0.0 {
            let pin = others.depth_in_pins(self.tube.widest, p);
            return if pin.abs() < CLEAR {
                Wanted::Unsaid
            } else if pin > 0.0 {
                Wanted::AsBefore(p)
            } else {
                Wanted::Nothing
            };
        }
        // a slanted end goes on to the wall that it meets at the new place, and beyond the old one
        // there was no wall to close
        if self.is_past_slanted_end(p - by) || here > 0.0 && self.is_slanted_at(p) {
            Wanted::Unsaid
        } else if here > 0.0 {
            Wanted::Material
        } else {
            Wanted::AsBefore(p)
        }
    }

    fn is_past_slanted_end(&self, p: V3) -> bool {
        let (along, radial) = self.tube.on_axis(p);
        let is_past = |end: usize| match end {
            0 => along < 0.0,
            _ => along > self.tube.length,
        };
        radial < self.tube.widest + CLEAR
            && (0..2).any(|end| self.row.ends[end] != RowEnd::Level && is_past(end))
    }
}

/// The row of a feature of one width with level ends all around
pub(super) fn plain_row(f: &Feature) -> Option<&RoundRow> {
    f.row().filter(|r| {
        r.steps.len() == 1
            && is_all_of(f, r)
            && r.steps[0].from == r.steps[0].to
            && r.ends == [RowEnd::Level; 2]
            && r.core.is_none()
    })
}

/// Whether a row has nothing but this one feature. The steps of a shaft are features of their own
pub(super) fn is_all_of(feature: &Feature, row: &RoundRow) -> bool {
    row.long.is_none() && row.around > 359.0 && row.features.iter().all(|&i| i == feature.number())
}

pub(super) fn box_around(points: impl Iterator<Item = V3>) -> Bounds {
    points.fold(Bounds::NONE, |b, p| b.join(Bounds { low: p, high: p }))
}

pub(super) fn grown(b: Bounds, by: f64) -> Bounds {
    let more = v3(by, by, by);
    Bounds {
        low: b.low - more,
        high: b.high + more,
    }
}

pub(super) fn holds(b: Bounds, p: V3) -> bool {
    b.holds(Bounds { low: p, high: p })
}
