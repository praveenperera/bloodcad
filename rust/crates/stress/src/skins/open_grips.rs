//! Grips that run out over the end of rods, tubes and cups, judged by the sizes of these
//!
//! The parts have what an open end may go out through, such as a bevel, a shoulder or a slanted
//! end, and what it may not: a wall thinner than the grooves, a hole, a seat around the part, or a
//! step that is lower than the grooves are deep

use std::f64::consts::TAU;

use bloodcad_kernel::{
    Affine, BoxPosition, DetailError, DetailErrorKind, Direction, Grip, GripEnd, GripOptions,
    GripPattern, Path, Profile, RoundOptions, ShapeError, Solid, Tolerance, V2, V3, block,
    cylinder, revolve, v2, v3,
};

use super::grips::{GripCase, pattern};
use super::{Host, SkinVerdict, above, check_file};
use crate::dice::Dice;

/// Closer to a decision than this, in mm, a case tells nothing. The facets of the part are off by
/// 0.01, and so are those of the grooves
const MARGIN: f64 = 0.06;

/// The upper end of a part
#[derive(Clone, Copy, Debug, PartialEq)]
enum Top {
    Flat,
    /// A cone of this height that gets narrower by the same
    Bevel(f64),
    /// A shoulder of this height to a neck that is thinner by a size. Without a height it is a step
    Neck {
        height: f64,
        inward: f64,
    },
    /// Cut off at an angle in degrees
    Slanted(f64),
}

/// What an open grip runs over
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flaw {
    /// A hole of a radius across the part at a height
    Bore { radius: f64, z: f64 },
    /// A seat of a depth around the part, with half of its height
    Seat { depth: f64, half: f64, z: f64 },
}

impl Flaw {
    /// From the lowest place to the highest one
    fn span(self) -> [f64; 2] {
        match self {
            Self::Bore { radius: r, z } | Self::Seat { half: r, z, .. } => [z - r, z + r],
        }
    }
}

/// How near the sides of a triangle come to the axis
fn nearest_to_axis(corners: [V3; 3]) -> f64 {
    let flat = corners.map(|p| v2(p.x, p.y));
    let sides = [(0, 1), (1, 2), (2, 0)].map(|(i, k)| {
        let (p, way) = (flat[i], flat[k] - flat[i]);
        let long = way.dot(way);
        let share = if long > 0.0 {
            (-p.dot(way) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p + way * share).len()
    });
    sides.into_iter().fold(f64::INFINITY, f64::min)
}

struct OpenGrip {
    radius: f64,
    /// Where the band can end on the round face, from the foot of the part on
    height: f64,
    top: Top,
    /// The wall of a hollow part, and the height at which its inside begins. It ends above the part
    wall: Option<(f64, f64)>,
    flaw: Option<Flaw>,
    options: GripOptions,
    /// The middle of the band
    middle: f64,
}

/// What has to come out
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Made,
    Refused,
    /// Too close to tell
    Unsure,
}

impl OpenGrip {
    fn new(seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let radius = d.between(5.0, 15.0);
        let height = d.between(1.0, 3.0) * radius;
        let depth = d.between(0.03, 0.1) * radius;
        let wall = d.one_in(2).then(|| {
            let bottom = if d.one_in(2) {
                -1.0
            } else {
                d.between(0.1, 0.2) * height
            };
            (d.between(0.4, 4.0) * depth, bottom)
        });
        let top = match d.pick(5) {
            0 | 1 => Top::Flat,
            2 => Top::Bevel(d.between(0.3, 0.9) * wall.map_or(2.0 * depth, |(wall, _)| wall)),
            3 if wall.is_none() => Top::Neck {
                height: if d.one_in(2) {
                    0.0
                } else {
                    d.between(0.5, 3.0)
                },
                inward: d.between(0.2, 4.0) * depth,
            },
            _ => Top::Slanted(d.between(3.0, 20.0)),
        };
        let is_open = [d.one_in(2), true];
        let low = if is_open[0] {
            -1.0
        } else {
            d.between(0.1, 0.4) * height
        };
        // past all that the part ends with, but for a neck
        let end = match top {
            Top::Flat | Top::Slanted(_) => 0.0,
            Top::Bevel(size) => size,
            Top::Neck { height, .. } => height,
        };
        let high = height + end + d.between(0.5, 2.0);
        let length = high - low;
        let run = GripEnd::RunOut(d.between(0.05, 0.25) * height);
        let flaw = match d.pick(4) {
            0 => Some(Flaw::Bore {
                radius: d.between(0.05, 0.2) * radius,
                z: d.between(0.2, 0.8) * height,
            }),
            1 if wall.is_none() => Some(Flaw::Seat {
                depth: d.between(0.3, 3.0) * depth,
                half: d.between(0.3, 1.5),
                z: d.between(0.2, 0.8) * height,
            }),
            _ => None,
        };
        let pattern = pattern(&mut d);
        let leans = !matches!(pattern, GripPattern::Diagonal(a) if a.abs() < 5.0);
        let case = Self {
            radius,
            height,
            top,
            wall,
            flaw,
            middle: f64::midpoint(low, high),
            options: GripOptions {
                pattern,
                pitch: d.between(1.5, 4.0) * depth,
                depth,
                length,
                low: if is_open[0] { GripEnd::Open } else { run },
                high: GripEnd::Open,
            },
        };
        // the middle of the band has to lie on the round face
        let is_seated = matches!(case.flaw, Some(Flaw::Seat { half, z, .. })
            if (z - case.middle).abs() < half + MARGIN);
        (leans && !is_seated && case.middle < case.lowest_end() - MARGIN).then_some(case)
    }

    /// The least height at which the round face ends
    fn lowest_end(&self) -> f64 {
        match self.top {
            Top::Slanted(_) => self.height - 0.8 * self.radius,
            _ => self.height,
        }
    }

    fn part(&self) -> Result<Solid, ShapeError> {
        let (r, h) = (self.radius, self.height);
        let mut corners: Vec<V2> = vec![v2(r, 0.0)];
        if let Some(Flaw::Seat { depth, half, z }) = self.flaw {
            let (outer, inner) = (r, r - depth);
            corners.extend([
                v2(outer, z - half),
                v2(inner, z - half),
                v2(inner, z + half),
                v2(outer, z + half),
            ]);
        }
        corners.push(v2(r, h));
        match self.top {
            Top::Flat | Top::Slanted(_) => {}
            Top::Bevel(size) => corners.push(v2(r - size, h + size)),
            Top::Neck { height, inward } => {
                corners.push(v2(r - inward, h + height));
                corners.push(v2(r - inward, h + height + 3.0));
            }
        }
        let end = corners[corners.len() - 1].y;
        let mut side = Path::start(v2(0.0, 0.0))?;
        for c in corners {
            side.line_to(c)?;
        }
        side.line_to(v2(0.0, end))?;
        let usual = Tolerance::STANDARD;
        let mut part = revolve(&Profile::new(side.close()?)?, 360.0, usual)?;
        if let Some((wall, bottom)) = self.wall {
            part = part.cut(&cylinder(r - wall, 4.0 * h, above(bottom))?)?;
        }
        if let Some(Flaw::Bore { radius, z }) = self.flaw {
            let across = RoundOptions {
                at: v3(-2.0 * r, 0.0, z),
                axis: Direction::X,
                ..RoundOptions::default()
            };
            part = part.cut(&cylinder(radius, 4.0 * r, across)?)?;
        }
        if let Top::Slanted(degrees) = self.top {
            let size = 6.0 * r;
            let lid = block(
                v3(size, size, size),
                BoxPosition::Center(v3(0.0, 0.0, size / 2.0)),
            )?;
            let lean = Affine::turn_x(degrees).then(Affine::shift(v3(0.0, 0.0, h - 0.4 * r)));
            part = part.cut(&lid.moved(lean)?)?;
        }
        Ok(part)
    }

    /// What the sizes say about the grip
    fn fate(&self) -> Fate {
        let depth = self.options.depth;
        // whether something is less than the grooves are deep
        let is_less = |size: f64| match size - depth {
            off if off > MARGIN => Fate::Made,
            off if off < -MARGIN => Fate::Refused,
            _ => Fate::Unsure,
        };
        let mut all = vec![Fate::Made];
        let foot = self.middle - 0.5 * self.options.length;
        // the grooves have their full depth above here
        let full = match self.options.low {
            GripEnd::RunOut(run) => foot + run,
            GripEnd::Open => foot,
        };
        if let Some((wall, _)) = self.wall {
            // the bottom of a cup lies far below the end of the band
            all.push(is_less(wall));
        }
        if let Some(flaw) = self.flaw {
            let [low, high] = flaw.span();
            all.push(if high < foot - MARGIN {
                Fate::Made
            } else if low > full + MARGIN && high < self.lowest_end() - MARGIN {
                // its upper side hangs over the grooves, however shallow it is
                Fate::Refused
            } else {
                Fate::Unsure
            });
        }
        if let Top::Neck { inward, .. } = self.top {
            // the grooves would go on in the neck
            all.push(is_less(inward));
        }
        if all.contains(&Fate::Refused) {
            Fate::Refused
        } else if all.contains(&Fate::Unsure) {
            Fate::Unsure
        } else {
            Fate::Made
        }
    }

    fn cut(&self, part: &Solid) -> Result<Grip, DetailError> {
        // a bore comes out to the left and to the right
        let on = part.skin_at(v3(0.0, -self.radius, self.middle), Direction::Z)?;
        part.gripped(&on, self.options, Tolerance::STANDARD)
    }

    /// All that is wrong with what came out
    fn faults(&self, part: &Solid, grip: &Grip) -> Vec<String> {
        let made = &grip.solid;
        let mut faults = Vec::new();
        let found = (made.euler(), made.shell_count());
        let wanted = (part.euler(), part.shell_count());
        if found != wanted {
            faults.push(format!("has {found:?} and not {wanted:?}"));
        }
        // half of the depth on average over the straight face, less at a slanted end
        let (r, o) = (self.radius, &self.options);
        let deep = o.depth - grip.crest;
        let ring = |depth: f64| TAU * (r * depth - depth * depth / 2.0);
        // between the crests and the bottoms, summed up over one groove
        let per_mm = (0..64)
            .map(|i| ring(grip.crest + deep * (f64::from(i) + 0.5) / 64.0) / 64.0)
            .sum::<f64>();
        let foot = (self.middle - 0.5 * o.length).max(0.0);
        let run = match o.low {
            GripEnd::RunOut(run) => run,
            GripEnd::Open => 0.0,
        };
        let taken = part.volume() - made.volume();
        // a diamond pattern takes up to three quarters
        let facets = 0.03 * TAU * r * self.height;
        let most = per_mm * (self.height - foot + 4.0 * o.depth) * 1.6 + facets;
        let least = per_mm * (self.lowest_end() - foot - run) * 0.9 - facets;
        if !(least..=most).contains(&taken) {
            faults.push(format!("takes {taken} mm3 and not {least} to {most}"));
        }
        // a facet of the floor lies up to a chord of 0.01 mm deeper than its corners
        let least = made
            .triangles()
            .filter(|&t| made.face_numbers()[t].index() >= part.face_count())
            .map(|t| nearest_to_axis(made.triangle(t)))
            .fold(f64::INFINITY, f64::min);
        if least < r - o.depth - 0.011 {
            faults.push(format!("goes in to {least} from the axis"));
        }
        faults.extend(check_file(made).err());
        faults
    }
}

/// Lets a grip run out over the end of a bent wall, which is always thicker than the grooves are deep
fn bent_judge(seed: u64) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let Some(case) = GripCase::anywhere(Host::Bulge, seed) else {
        return v;
    };
    let (wall, o) = (&case.wall, &case.options);
    let ends = [o.low, o.high];
    // an end that runs out has to do so on the wall
    let is_on_wall = 0.5 * o.length < wall.reach - MARGIN;
    if !ends.contains(&GripEnd::Open) || !is_on_wall && ends != [GripEnd::Open; 2] {
        return v;
    }
    let what = format!(
        "{o:?} up {:?} on a radius of {}, tube {}, side {}, lean {}, reach {}",
        case.up, wall.radius, wall.tube, wall.side, wall.lean, wall.reach
    );
    match case.cut() {
        Ok(grip) => {
            let count = |s: &Solid| (s.euler(), s.shell_count());
            let (found, wanted) = (count(&grip.solid), count(&wall.part));
            if found != wanted {
                v.faults
                    .push(format!("{what} has {found:?} and not {wanted:?}"));
            }
            if let Err(why) = check_file(&grip.solid) {
                v.faults.push(format!("{what} {why}"));
            }
            v.is_built = v.faults.is_empty();
        }
        Err(e) => {
            v.refused = Some(e);
            if !is_size(e.kind) {
                v.faults
                    .push(format!("{what} fails: {e} at {:?}", e.spot()));
            }
        }
    }
    v
}

/// Whether a refusal is about the sizes of a grip: too shallow for the facets, too coarse to go
/// around, too steep, or a band too long to close or too short for a row
fn is_size(kind: DetailErrorKind) -> bool {
    matches!(
        kind,
        DetailErrorKind::BadDepth
            | DetailErrorKind::BadPitch
            | DetailErrorKind::BadBand
            | DetailErrorKind::BadLean
    )
}

/// Lets a grip run out over the end of a part, and judges whether it may
pub(super) fn open_judge(seed: u64) -> SkinVerdict {
    if seed.is_multiple_of(4) {
        return bent_judge(seed);
    }
    let mut v = SkinVerdict::default();
    let Some(case) = OpenGrip::new(seed) else {
        return v;
    };
    let what = format!(
        "{:?} around {} by {}, end {:?}, wall {:?}, flaw {:?}",
        case.options, case.radius, case.height, case.top, case.wall, case.flaw
    );
    let part = match case.part() {
        Ok(part) => part,
        Err(e) => {
            v.faults.push(format!("{what}: no part, as {e}"));
            return v;
        }
    };
    let fate = case.fate();
    match case.cut(&part) {
        Ok(_) if fate == Fate::Refused => v.faults.push(format!("{what} is made")),
        Ok(grip) => {
            let faults = case.faults(&part, &grip);
            v.is_built = faults.is_empty();
            v.faults
                .extend(faults.into_iter().map(|why| format!("{what} {why}")));
        }
        Err(e) => {
            v.refused = Some(e);
            let is_right = match e.kind {
                DetailErrorKind::OffFace => fate != Fate::Made,
                DetailErrorKind::Blocked => {
                    matches!(case.top, Top::Neck { .. }) && fate != Fate::Made
                }
                kind => is_size(kind),
            };
            if !is_right {
                v.faults
                    .push(format!("{what} fails: {e} at {:?}", e.spot()));
            }
        }
    }
    v
}
