//! Drawings that fall onto parts with several surfaces over each other
//!
//! A part is made of sheets whose heights are known by formula. So the judge says by itself where a
//! drawing lands, and never asks the kernel

use std::f64::consts::TAU;

use feruscad_kernel::trig::{hypot, sin_cos};
use feruscad_kernel::{
    Affine, Affine2, DetailError, DetailErrorKind, Drawing, Loop, MOST_STRETCH, Plane, PlaneName,
    Profile, RectanglePosition, ShapeError, Solid, Tolerance, V2, V3, extrude, v2, v3,
};

use super::{SkinVerdict, check_file};
use crate::dice::Dice;

/// Closer to a decision than this, in mm, a case tells nothing
const MARGIN: f64 = 0.05;

/// The farthest between two places of an area that are looked at, in mm
const STEP: f64 = 0.25;

/// The farthest that a height of a flat piece may be off, in mm
const LEVEL_SLACK: f64 = 1e-4;

/// A flat piece of a part, or one that leans, on its place in a turned frame
#[derive(Clone, Debug)]
struct Sheet {
    /// How many quarter turns take it to its place
    quarters: u32,
    low: V2,
    high: V2,
    /// Half of the sides of a square hole around a point
    hole: Option<(V2, f64)>,
    /// The height over the middle of the frame
    level: f64,
    /// How much it rises along both axes
    slope: V2,
    thickness: f64,
    /// Sheets of the same run go over into each other without a step
    run: usize,
}

/// A place in the frame that these quarter turns take to a place
fn turned_back(p: V2, quarters: u32) -> V2 {
    (0..quarters % 4).fold(p, |p, _| v2(p.y, -p.x))
}

/// The inverse turn into world coordinates
fn turned(p: V2, quarters: u32) -> V2 {
    (0..quarters % 4).fold(p, |p, _| v2(-p.y, p.x))
}

impl Sheet {
    /// The world-space corners and closest edge points of this sheet and its hole to a point
    fn critical_points(&self, near: V2) -> Vec<V2> {
        let mut boxes = vec![(self.low, self.high)];
        if let Some((at, half)) = self.hole {
            boxes.push((at - v2(half, half), at + v2(half, half)));
        }
        let mut out = Vec::with_capacity(boxes.len() * 8);
        for (low, high) in boxes {
            let corners =
                [low, v2(high.x, low.y), high, v2(low.x, high.y)].map(|p| turned(p, self.quarters));
            let x0 = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let x1 = corners
                .iter()
                .map(|p| p.x)
                .fold(f64::NEG_INFINITY, f64::max);
            let y0 = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
            let y1 = corners
                .iter()
                .map(|p| p.y)
                .fold(f64::NEG_INFINITY, f64::max);
            let cx = near.x.clamp(x0, x1);
            let cy = near.y.clamp(y0, y1);
            out.extend(corners);
            out.extend([v2(cx, y0), v2(cx, y1), v2(x0, cy), v2(x1, cy)]);
        }
        out
    }
    fn covers(&self, p: V2) -> bool {
        let p = turned_back(p, self.quarters);
        let is_within = p.x >= self.low.x && p.x <= self.high.x;
        let is_within = is_within && p.y >= self.low.y && p.y <= self.high.y;
        let is_in_hole = self.hole.is_some_and(|(middle, half)| {
            (p.x - middle.x).abs() < half && (p.y - middle.y).abs() < half
        });
        is_within && !is_in_hole
    }

    fn top(&self, p: V2) -> f64 {
        self.level + turned_back(p, self.quarters).dot(self.slope)
    }

    fn solid(&self) -> Result<Solid, ShapeError> {
        let size = self.high - self.low;
        let middle = (self.low + self.high) * 0.5;
        let outline = Loop::rectangle(size.x, size.y, RectanglePosition::default())?
            .moved(Affine2::shift(middle.x, middle.y))?;
        let mut holes = Vec::new();
        if let Some((at, half)) = self.hole {
            let hole = Loop::rectangle(2.0 * half, 2.0 * half, RectanglePosition::default())?;
            holes.push(hole.moved(Affine2::shift(at.x, at.y))?);
        }
        let flat = extrude(
            &Profile::with_holes(outline, holes)?,
            self.thickness,
            Tolerance::STANDARD,
        )?;
        let lean = Affine::from_columns(
            v3(1.0, 0.0, self.slope.x),
            v3(0.0, 1.0, self.slope.y),
            v3(0.0, 0.0, 1.0),
            v3(0.0, 0.0, self.level - self.thickness),
        )?;
        flat.moved(lean.then(Affine::turn_z(90.0 * f64::from(self.quarters))))
    }
}

/// Shelves over a floor that hang on a post, often with holes
fn shelves(d: &mut Dice) -> Vec<Sheet> {
    let mut sheets = Vec::new();
    let mut level = 0.0;
    let count = 2 + d.row(3);
    for run in 0..count {
        let is_floor = run == 0;
        let low = if is_floor {
            v2(-12.0, -12.0)
        } else {
            v2(d.between(-11.0, 5.0), d.between(-11.0, 2.0))
        };
        let high = if is_floor {
            v2(13.0, 12.0)
        } else {
            v2(13.0, d.between(low.y + 5.0, 11.0))
        };
        let half = d.between(1.0, 3.0);
        let room = half + 0.8;
        let is_wide = high.x - low.x > 2.0 * room + 1.0 && high.y - low.y > 2.0 * room;
        let hole = (is_wide && d.one_in(3)).then(|| {
            let x = d.between(low.x + room, high.x - 1.0 - room);
            (v2(x, d.between(low.y + room, high.y - room)), half)
        });
        let slope = if d.one_in(3) {
            v2(0.0, 0.0)
        } else {
            v2(d.between(-0.15, 0.15), d.between(-0.15, 0.15))
        };
        sheets.push(Sheet {
            quarters: 0,
            low,
            high,
            hole,
            level,
            slope,
            thickness: d.between(1.0, 2.5),
            run,
        });
        level += d.between(4.5, 8.0);
    }
    // from below the floor to above the highest shelf
    sheets.push(Sheet {
        quarters: 0,
        low: v2(12.0, -12.5),
        high: v2(14.0, 12.5),
        hole: None,
        level: level + 2.0,
        slope: v2(0.0, 0.0),
        thickness: level + 8.0,
        run: count,
    });
    sheets
}

/// A square stair of ramps around a hole, that may wind over its own start
fn stairs(d: &mut Dice) -> Vec<Sheet> {
    let (half, way) = (d.between(2.0, 4.0), d.between(4.0, 7.0));
    let rise = d.between(1.0, 2.0);
    let thickness = d.between(1.0, 2.0 * rise);
    let far = half + way;
    let count = 3 + d.row(6);
    let piece = |quarters: usize| {
        let foot = rise * quarters as f64;
        let ramp = Sheet {
            quarters: quarters as u32,
            low: v2(-half, -far),
            high: v2(half, -half),
            hole: None,
            level: foot + 0.5 * rise,
            slope: v2(0.5 * rise / half, 0.0),
            thickness,
            run: 0,
        };
        let corner = Sheet {
            low: v2(half, -far),
            high: v2(far, -half),
            level: foot + rise,
            slope: v2(0.0, 0.0),
            ..ramp.clone()
        };
        [ramp, corner]
    };
    (0..count).flat_map(piece).collect()
}

/// What a line straight down finds under the plane
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    /// The plane lies in the material here
    Inside,
    /// There is nothing below the plane
    Nothing,
    /// The number of the sheet on top
    Lands(usize),
    /// Too close to tell
    Unsure,
}

/// One area of a drawing: a rectangle or an ellipse, with a hole of the same shape or without one
#[derive(Clone, Copy, Debug)]
struct Patch {
    middle: V2,
    half: V2,
    degrees: f64,
    is_round: bool,
    /// The size of the hole as a share
    hole: Option<f64>,
}

impl Patch {
    fn new(d: &mut Dice) -> Self {
        let most = [1.5, 1.5, 3.0, 11.0][d.row(4)];
        let half = v2(d.between(0.5, most), d.between(0.5, most));
        let is_round = d.one_in(3);
        Self {
            middle: v2(d.between(-10.0, 11.0), d.between(-10.0, 10.0)),
            // an equal size in both directions keeps the outline a circle
            half: if is_round { v2(half.x, half.x) } else { half },
            degrees: if d.one_in(2) {
                0.0
            } else {
                d.between(0.0, 180.0)
            },
            is_round,
            hole: (half.x.min(half.y) > 1.5 && d.one_in(3)).then(|| d.between(0.3, 0.7)),
        }
    }

    /// A ring around the hole of a stair, given by its first ramp. The hole of the ring may be
    /// smaller than that of the stair
    fn around(ramp: &Sheet, d: &mut Dice) -> Self {
        let (inner, outer) = (ramp.high.x, -ramp.low.y);
        let half = d.between(inner + 1.0, outer - 0.3);
        Self {
            middle: v2(0.0, 0.0),
            half: v2(half, half),
            degrees: 0.0,
            is_round: d.one_in(3),
            hole: Some(d.between(0.5 * inner, half - 0.6) / half),
        }
    }

    fn placed(&self) -> Affine2 {
        Affine2::turn(self.degrees).then(Affine2::shift(self.middle.x, self.middle.y))
    }

    fn profile(&self) -> Result<Profile, ShapeError> {
        let outline = |share: f64| {
            let half = self.half * share;
            let flat = if self.is_round {
                Loop::circle(half.x)?
            } else {
                Loop::rectangle(2.0 * half.x, 2.0 * half.y, RectanglePosition::default())?
            };
            flat.moved(self.placed())
        };
        let holes = self.hole.map(outline).transpose()?;
        Profile::with_holes(outline(1.0)?, holes.into_iter().collect())
    }

    /// How far the area goes from its middle
    fn reach(&self) -> f64 {
        if self.is_round {
            self.half.x
        } else {
            hypot(self.half.x, self.half.y)
        }
    }

    /// Rows of places in the area, which is wider by a size at all of its sides. Neighbors in a row
    /// and in a column lie next to each other. `None` stands for a place in the hole
    fn places(&self, wider: f64) -> Vec<Vec<Option<V2>>> {
        let m = self.placed();
        let half = self.half + v2(wider, wider);
        let hole = self.hole.map(|share| self.half * share - v2(wider, wider));
        if self.is_round {
            let first = hole.map_or(0.0, |h| h.x);
            let rings = ((half.x - first) / STEP).ceil();
            let around = (TAU * half.x / STEP).ceil().max(16.0);
            let ring = |i: usize| {
                let r = first + (half.x - first) * i as f64 / rings;
                let at = |k: usize| {
                    let (sin, cos) = sin_cos(TAU * k as f64 / around);
                    Some(m.point(v2(cos, sin) * r))
                };
                (0..=around as usize).map(at).collect()
            };
            return (0..=rings as usize).map(ring).collect();
        }
        let steps = |half: f64, hole: Option<f64>| {
            let count = (2.0 * half / STEP).ceil();
            let even = |i: usize| -half + 2.0 * half * i as f64 / count;
            let mut all: Vec<f64> = (0..=count as usize).map(even).collect();
            all.extend(hole.into_iter().flat_map(|h| [-h, h]));
            all.sort_by(f64::total_cmp);
            all
        };
        let rows = steps(half.y, hole.map(|h| h.y));
        let columns = steps(half.x, hole.map(|h| h.x));
        let is_in_hole = |p: V2| hole.is_some_and(|h| p.x.abs() < h.x && p.y.abs() < h.y);
        rows.iter()
            .map(|&y| {
                let at = |&x: &f64| (!is_in_hole(v2(x, y))).then(|| m.point(v2(x, y)));
                columns.iter().map(at).collect()
            })
            .collect()
    }

    fn covers(&self, p: V2, wider: f64) -> bool {
        let arm = p - self.middle;
        let (sin, cos) = sin_cos(self.degrees.to_radians());
        let p = v2(arm.x * cos + arm.y * sin, arm.y * cos - arm.x * sin);
        let is_within = |half: V2| {
            if self.is_round {
                p.len() <= half.x
            } else {
                p.x.abs() <= half.x && p.y.abs() <= half.y
            }
        };
        let more = v2(wider, wider);
        is_within(self.half + more)
            && !self
                .hole
                .is_some_and(|share| is_within(self.half * share - more))
    }
}

/// What a detail does to a part
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Raise,
    Engrave,
    Inlay,
}

/// Where one area lands
#[derive(Clone, Debug, PartialEq)]
enum Fate {
    /// On one piece of the surface
    Lands,
    /// Nowhere, or on several pieces. A refusal has to be one of these
    Fails(Vec<DetailErrorKind>),
    /// Too close to tell
    Unsure,
}

/// A part, a plane over it or inside of it, and a drawing on the plane
struct Landing {
    sheets: Vec<Sheet>,
    /// The height of the plane
    from: f64,
    areas: Vec<Patch>,
    work: Work,
    /// How far the detail goes out or in
    height: f64,
}

/// The most that a surface rises per mm
const STEEPEST: f64 = 0.55;

impl Landing {
    fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let is_stair = d.one_in(3);
        let sheets = if is_stair {
            stairs(&mut d)
        } else {
            shelves(&mut d)
        };
        let top = sheets.iter().map(|s| s.level).fold(0.0, f64::max);
        let from = if d.one_in(3) {
            top + 5.0
        } else {
            d.between(-1.0, top + 1.0)
        };
        let mut areas: Vec<Patch> = Vec::new();
        // what winds over itself meets twice only in an area that goes all the way around
        if is_stair && d.one_in(4) {
            areas.push(Patch::around(&sheets[0], &mut d));
        }
        for _ in 0..1 + d.row(3) {
            let next = Patch::new(&mut d);
            let is_apart = |a: &Patch| {
                (a.middle - next.middle).len() > a.reach() + next.reach() + 4.0 * MARGIN
            };
            if areas.iter().all(is_apart) {
                areas.push(next);
            }
        }
        let work = [Work::Raise, Work::Engrave, Work::Inlay][d.row(3)];
        Self {
            sheets,
            from,
            areas,
            work,
            height: d.between(0.2, 0.7),
        }
    }

    fn part(&self) -> Result<Solid, ShapeError> {
        let [first, rest @ ..] = self.sheets.as_slice() else {
            unreachable!("a part has sheets");
        };
        rest.iter()
            .try_fold(first.solid()?, |part, s| part.union(&s.solid()?))
    }

    /// The material over a place, from the bottom up, as the heights where it begins and ends
    fn column(&self, p: V2) -> Vec<[f64; 2]> {
        let covering = self.sheets.iter().filter(|s| s.covers(p));
        let mut pieces: Vec<[f64; 2]> = covering
            .map(|s| [s.top(p) - s.thickness, s.top(p)])
            .collect();
        pieces.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut merged: Vec<[f64; 2]> = Vec::new();
        for [low, high] in pieces {
            match merged.last_mut() {
                Some(last) if low <= last[1] => last[1] = last[1].max(high),
                _ => merged.push([low, high]),
            }
        }
        merged
    }

    fn look(&self, p: V2) -> Look {
        let column = self.column(p);
        if column
            .iter()
            .flatten()
            .any(|z| (z - self.from).abs() < MARGIN)
        {
            return Look::Unsure;
        }
        if column
            .iter()
            .any(|&[low, high]| low < self.from && self.from < high)
        {
            return Look::Inside;
        }
        let Some(k) = column.iter().rposition(|piece| piece[1] < self.from) else {
            return Look::Nothing;
        };
        let [low, high] = column[k];
        // room for the detail over the surface or under it
        let gap = column
            .get(k + 1)
            .map_or(f64::INFINITY, |next| next[0] - high);
        let free = if self.work == Work::Raise {
            gap
        } else {
            high - low
        };
        if free < 1.2 * self.height + MARGIN {
            return Look::Unsure;
        }
        let on_top = |(_, s): &(usize, &Sheet)| s.covers(p) && s.top(p) >= high;
        self.sheets
            .iter()
            .enumerate()
            .find(on_top)
            .map_or(Look::Unsure, |(i, _)| Look::Lands(i))
    }

    /// Whether the surface goes on from one place to the next one. `None` is too close to tell
    fn goes_on(&self, [p, q]: [V2; 2], [a, b]: [usize; 2]) -> Option<bool> {
        if a == b {
            return Some(true);
        }
        let (one, other) = (&self.sheets[a], &self.sheets[b]);
        let step = (one.top(p) - other.top(q)).abs();
        let is_small = step <= STEEPEST * (p - q).len() + 1e-9;
        match (is_small, one.run == other.run) {
            (true, true) => Some(true),
            (false, _) => Some(false),
            // sheets that cross go over into each other in some places and not in others
            (true, false) => None,
        }
    }

    /// What becomes of an area that is a little wider at all of its sides
    fn fate(&self, area: &Patch, wider: f64) -> Fate {
        let places = area.places(wider);
        let looks: Vec<Vec<Option<(V2, Look)>>> = places
            .iter()
            .map(|row| row.iter().map(|p| p.map(|p| (p, self.look(p)))).collect())
            .collect();
        let mut reasons = Vec::new();
        let mut is_sure = true;
        let all = || looks.iter().flatten().flatten().map(|&(_, look)| look);
        is_sure &= !all().any(|look| look == Look::Unsure);
        let mut has_inside = all().any(|look| look == Look::Inside);
        let mut has_outside = all().any(|look| look != Look::Inside);
        let across = looks.iter().flat_map(|row| row.windows(2));
        let across = across.map(|w| [w[0], w[1]]);
        let along = looks
            .windows(2)
            .flat_map(|rows| rows[0].iter().zip(&rows[1]).map(|(&a, &b)| [a, b]));
        let mut is_off = all().any(|look| look == Look::Nothing);
        for pair in across.chain(along) {
            if let [Some((p, Look::Lands(a))), Some((q, Look::Lands(b)))] = pair {
                match self.goes_on([p, q], [a, b]) {
                    Some(goes_on) => is_off |= !goes_on,
                    None => is_sure = false,
                }
            }
        }
        // a sheet or hole corner can poke between the grid samples of a circle or rectangle
        const NUDGE: f64 = 1e-4;
        for sheet in &self.sheets {
            for corner in sheet.critical_points(area.middle) {
                let mut local = Vec::new();
                for dx in [-NUDGE, NUDGE] {
                    for dy in [-NUDGE, NUDGE] {
                        let p = corner + v2(dx, dy);
                        if area.covers(p, wider) {
                            local.push((p, self.look(p)));
                        }
                    }
                }
                for (i, &(p, look)) in local.iter().enumerate() {
                    match look {
                        Look::Unsure => is_sure = false,
                        Look::Inside => has_inside = true,
                        Look::Nothing => {
                            has_outside = true;
                            is_off = true;
                        }
                        Look::Lands(a) => {
                            has_outside = true;
                            for &(q, other) in &local[i + 1..] {
                                if let Look::Lands(b) = other {
                                    match self.goes_on([p, q], [a, b]) {
                                        Some(goes_on) => is_off |= !goes_on,
                                        None => is_sure = false,
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if has_inside {
            reasons.push(DetailErrorKind::StartsInside);
        }
        if is_off {
            reasons.push(DetailErrorKind::OffFace);
        }
        // where the plane goes into the material the area may lie half on it
        let is_partly_inside = has_inside && has_outside;
        if is_partly_inside && !is_off {
            reasons.push(DetailErrorKind::OffFace);
        }
        match (is_sure, reasons.is_empty()) {
            (false, _) => Fate::Unsure,
            (true, true) => Fate::Lands,
            (true, false) => Fate::Fails(reasons),
        }
    }

    /// The part and, for an inlay, the piece that goes into it
    fn made(&self, part: &Solid) -> Result<(Solid, Option<Solid>), DetailError> {
        let plane = Plane::named(PlaneName::Xy, self.from)?;
        let areas = self
            .areas
            .iter()
            .map(Patch::profile)
            .collect::<Result<Vec<_>, _>>()?;
        let (height, usual) = (self.height, Tolerance::STANDARD);
        Ok(match self.work {
            Work::Raise => {
                let made = part.raised_along(&areas, plane, height, MOST_STRETCH, usual)?;
                (made.solid, None)
            }
            Work::Engrave => {
                let made = part.engraved_along(&areas, plane, height, MOST_STRETCH, usual)?;
                (made.solid, None)
            }
            Work::Inlay => {
                let one_by_one: Vec<Drawing> = areas.into_iter().map(Drawing::from).collect();
                let drawing = Drawing::join_all(&one_by_one.iter().collect::<Vec<_>>())?;
                let made = part.inlaid_along(&drawing, plane, height, None, MOST_STRETCH, usual)?;
                (made.body, Some(made.inlay))
            }
        })
    }

    /// How far straight down the detail ends from the surface over a place, and how far off that
    /// may be
    fn way(&self, p: V2, on: usize) -> (f64, f64) {
        match self.work {
            Work::Raise => (self.height, LEVEL_SLACK),
            Work::Engrave => (-self.height, LEVEL_SLACK),
            Work::Inlay => {
                // an inlay is equally deep square to the surface
                let slope = self.sheets[on].slope;
                let deep = self.height * hypot(1.0, slope.len());
                // near a bend the floors of both sides meet
                let around = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
                let is_even = around
                    .iter()
                    .all(|&(x, y)| self.look(p + v2(x, y) * 0.8) == Look::Lands(on));
                (-deep, if is_even { LEVEL_SLACK } else { 0.3 * deep })
            }
        }
    }

    /// Compares the heights at which lines straight down pass the surfaces
    fn levels_off(&self, body: &Solid, inlay: Option<&Solid>) -> Option<String> {
        let mut places: Vec<V2> = Vec::new();
        for i in 0..28 {
            for k in 0..28 {
                // never along the sides of the part
                places.push(v2(
                    -13.237 + 1.0173 * f64::from(i),
                    -13.319 + 1.0091 * f64::from(k),
                ));
            }
        }
        for a in &self.areas {
            let all: Vec<V2> = a.places(-MARGIN).into_iter().flatten().flatten().collect();
            let every = all.len().div_ceil(80).max(1);
            places.extend(all.into_iter().step_by(every));
        }
        for p in places {
            let is_in = self.areas.iter().any(|a| a.covers(p, -0.9 * MARGIN));
            let is_near = self.areas.iter().any(|a| a.covers(p, MARGIN));
            if is_near && !is_in {
                continue;
            }
            let mut wanted: Vec<f64> = self.column(p).into_iter().flatten().collect();
            let (mut slack, mut piece) = (LEVEL_SLACK, Vec::new());
            if is_in {
                let Look::Lands(on) = self.look(p) else {
                    continue;
                };
                let top = self.sheets[on].top(p);
                let (way, off) = self.way(p, on);
                slack = off;
                for z in wanted.iter_mut().filter(|z| (**z - top).abs() < 1e-9) {
                    *z += way;
                }
                piece = vec![top + way, top];
            }
            let found = [Some(body), inlay].map(|s| s.map(|s| levels(s, p)));
            for (found, wanted) in found.into_iter().zip([wanted, piece]) {
                let Some(found) = found else {
                    continue;
                };
                let is_same = found.len() == wanted.len()
                    && found
                        .iter()
                        .zip(&wanted)
                        .all(|(f, w)| (f - w).abs() <= slack);
                if !is_same {
                    return Some(format!(
                        "has surfaces at {found:?} and not {wanted:?} over {p:?}"
                    ));
                }
            }
        }
        None
    }

    /// All that is wrong with what came out
    fn faults(&self, part: &Solid, body: &Solid, inlay: Option<&Solid>) -> Vec<String> {
        let mut faults: Vec<String> = self.levels_off(body, inlay).into_iter().collect();
        let areas: Vec<Profile> = self.areas.iter().filter_map(|a| a.profile().ok()).collect();
        let area: f64 = areas.iter().map(Profile::area).sum();
        let loops = areas.iter().flat_map(Profile::loops);
        let edges: f64 = loops.map(Loop::length).sum();
        // an inlay under a bend takes up a little less or more
        let bent = if self.work == Work::Inlay { 0.2 } else { 1e-6 };
        let slack = self.height * (0.012 * edges + bent * area);
        let moved = (body.volume() - part.volume()).abs();
        if (moved - area * self.height).abs() > slack {
            faults.push(format!("moves {moved} mm3 and not {}", area * self.height));
        }
        if body.shell_count() != part.shell_count() {
            faults.push(format!("has {} shells", body.shell_count()));
        }
        faults.extend(check_file(body).err());
        if let Some(inlay) = inlay {
            if inlay.shell_count() != self.areas.len() {
                faults.push(format!("has {} inlays", inlay.shell_count()));
            }
            if (inlay.volume() - moved).abs() > 1e-4 {
                faults.push(format!("has an inlay of {} mm3", inlay.volume()));
            }
            faults.extend(check_file(inlay).err());
        }
        faults
    }
}

/// The heights at which a line straight down passes the surface of a solid
fn levels(s: &Solid, at: V2) -> Vec<f64> {
    let passed = s.places().filter_map(|[a, b, c]| {
        let flat = |p: V3| v2(p.x, p.y);
        let share = |p: V3, q: V3| (flat(q) - flat(p)).cross(at - flat(p));
        let (u, v, w) = (share(b, c), share(c, a), share(a, b));
        let all = u + v + w;
        let is_passed = all.abs() > 1e-9 && [u, v, w].iter().all(|s| s / all >= -1e-9);
        is_passed.then_some((a.z * u + b.z * v + c.z * w) / all)
    });
    let mut all: Vec<f64> = passed.collect();
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    all
}

/// Lets a drawing fall from a plane onto a part with surfaces over each other, and judges where it
/// lands
pub(super) fn landing_judge(seed: u64) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let case = Landing::new(seed);
    let what = format!(
        "{:?} by {} from {} with {:?} on {:?}",
        case.work, case.height, case.from, case.areas, case.sheets
    );
    let part = match case.part() {
        Ok(part) => part,
        Err(e) => {
            v.faults.push(format!("{what}: no part, as {e}"));
            return v;
        }
    };
    let fates: Vec<Fate> = case
        .areas
        .iter()
        .flat_map(|a| {
            let (wide, narrow) = (case.fate(a, MARGIN), case.fate(a, -MARGIN));
            let is_sure = wide == narrow;
            [if is_sure { wide } else { Fate::Unsure }]
        })
        .collect();
    let made = case.made(&part);
    // whatever the judge expects, no part is damaged
    if let Ok((body, inlay)) = &made {
        let bad = [Some(body), inlay.as_ref()]
            .into_iter()
            .flatten()
            .find_map(|s| check_file(s).err());
        v.faults.extend(bad.map(|why| format!("{what} {why}")));
    }
    let reasons: Vec<DetailErrorKind> = fates
        .iter()
        .filter_map(|f| match f {
            Fate::Fails(reasons) => Some(reasons.clone()),
            Fate::Lands | Fate::Unsure => None,
        })
        .flatten()
        .collect();
    let is_unsure = fates.contains(&Fate::Unsure);
    match made {
        Ok(_) if !reasons.is_empty() => {
            v.faults.push(format!("{what} is made and not {reasons:?}"));
        }
        Err(e) if !is_unsure && !reasons.contains(&e.kind) => {
            v.refused = Some(e);
            v.faults.push(format!("{what} fails: {e}, not {reasons:?}"));
        }
        Err(e) => v.refused = Some(e),
        Ok(_) if is_unsure => {}
        Ok((body, inlay)) => {
            let faults = case.faults(&part, &body, inlay.as_ref());
            v.is_built = faults.is_empty() && v.faults.is_empty();
            v.faults
                .extend(faults.into_iter().map(|why| format!("{what} {why}")));
        }
    }
    v
}
