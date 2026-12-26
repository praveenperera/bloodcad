//! Walls, ribs, strokes and marks that are too narrow for the line of a printer

mod beside;
mod tip;

use std::collections::HashMap;

use feruscad_kernel::{
    Direction, ORIGIN, Plane, ShapeError, ShapeErrorKind::Nothing, Solid, Tolerance, V2, V3,
    WidthAt, v2, v3,
};

use super::file::Filed;
use super::{Outcome, TOUCH, mm, unclear};
use crate::part::Body;
use crate::printer::{Printer, USUAL_NOZZLE};
use crate::report::{Answer, Basis, Detail, Limits, Subject, Verdict};
use crate::text::{place_text, settled};
use beside::beside_text;

/// The least width of a wall or a stroke, in mm. A slicer lays lines of 0.45 mm with a nozzle of
/// 0.4 mm, and leaves out what is narrower than ten ninths of one
const LEAST_STROKE: f64 = 0.5;

/// The same for the first layer, whose lines are wider
const LEAST_STROKE_ON_BED: f64 = 0.55;

/// Faces that lean by up to 45 degrees show their outline from above. Steeper ones are the sides of
/// it
const LEAST_RISE: f64 = 0.707;

/// Of all area that lies like that, a direction needs this share. The many small faces of a round
/// surface have less
const BROAD: f64 = 0.1;

/// Faces are parallel up to this, as a difference of the cosine
const PARALLEL: f64 = 1e-8;

/// Faces closer than this are on one level, in mm
const ONE_LEVEL: f64 = 1e-3;

/// How far a body has to reach beyond its last level for a cut there, in mm. It is the height of a
/// usual layer
const SKIN: f64 = 0.2;

/// A face whose normal leans less than this, as a cosine, is upright
const UPRIGHT: f64 = 1e-6;

/// Slicers cut each layer through its middle, so the first one has the outline this far above the
/// bed, in mm
const HALF_LAYER: f64 = 0.1;

/// A ridge between two slopes has become wide enough this far below its end, in mm
const RIDGE: f64 = 0.3;

/// How far a second cut lies from one that fails, in mm
const ASIDE: f64 = 0.03;

/// How much a stroke may lack, in mm. The report shows four decimals
const ROUNDED: f64 = 5e-5;

/// The largest levels of one direction are looked at, up to this many
const MOST_LEVELS: usize = 256;

/// What strokes and walls need, in mm
#[derive(Clone, Copy)]
pub(super) struct Least {
    pub(super) above: f64,
    pub(super) on_bed: f64,
}

impl Least {
    /// What the nozzle of a printer needs, whose lines are as much wider as it is
    pub(super) fn of(printer: &Printer) -> Self {
        let wider = printer.nozzle().in_mm() / USUAL_NOZZLE;
        Self {
            above: LEAST_STROKE * wider,
            on_bed: LEAST_STROKE_ON_BED * wider,
        }
    }
}

/// The width of a stroke, and where it is
#[derive(Clone, Copy, Debug)]
pub(super) struct Stroke {
    pub(super) size: f64,
    pub(super) at: V3,
}

/// A stroke below its limit
#[derive(Clone, Copy, Debug)]
pub(super) struct Narrow {
    pub(super) stroke: Stroke,
    limit: f64,
}

/// A direction with broad flat faces across it, and the area of those
#[derive(Clone, Copy)]
struct Broad {
    way: V3,
    area: f64,
}

/// A face that does not stand upright
#[derive(Clone, Copy)]
struct LyingFace {
    /// Twice the area along the normal
    normal: V3,
    corner: V3,
}

/// Flat faces at one height along a direction
#[derive(Clone, Copy)]
struct Level {
    at: f64,
    area: f64,
    /// The area that looks that way, less what looks back
    up: f64,
}

/// A cut through a body
#[derive(Clone, Copy)]
struct Cut {
    plane: Plane,
    /// The least width of a stroke there
    least: f64,
    /// Where walls lean, only a stroke counts that is still there on both sides of the cut, since a
    /// ridge between two slopes has no width of its own
    ends: Option<CutEnds>,
}

/// Steps from a cut to places before and after it
#[derive(Clone, Copy)]
struct CutEnds {
    below: V3,
    above: V3,
}

/// A height to cut at
#[derive(Clone, Copy)]
struct CutHeight {
    at: f64,
    /// Whether the width there is that of the first layer, if the lowest level lies on the bed
    is_first: bool,
    /// How far a wall that leans has to go on below and above the cut. None where walls are upright
    leans: Option<(f64, f64)>,
}

impl Filed<'_> {
    /// Looks at each body, as one beside others may be too narrow where the part as a whole is
    /// thick enough
    ///
    /// It looks at them as they were made. Rounded points turn flat faces a little, and then they
    /// are in one plane no more
    pub(super) fn check_widths(&self, printer: &Printer, answers: &mut Vec<Answer>) {
        let asked = self.piece.options.least_width.map(|x| x.in_mm());
        // an asked limit is about the walls as modeled, not the narrower first layer; without one,
        // the slicer's line width judges what actually prints
        let bodies = match (asked, &self.piece.before) {
            (Some(_), Some(before)) => &before.bodies,
            _ => &self.piece.bodies,
        };
        let is_only = bodies.len() == 1;
        answers.extend(bodies.iter().map(|b| Answer {
            detail: (!is_only).then(|| Detail::Body(b.name().clone())),
            ..self.check_width(b, asked, is_only, printer)
        }));
    }

    fn check_width(
        &self,
        lying: &Body,
        asked: Option<f64>,
        is_only: bool,
        printer: &Printer,
    ) -> Answer {
        let least = asked.map_or(Least::of(printer), |x| Least {
            above: x,
            on_bed: x,
        });
        let parts = [&self.piece.name];
        let limits = |x: f64| Some(Limits::AtLeast(mm(x)));
        if least.above <= 0.0 {
            let text = "any wall or stroke is wanted, so none was measured".into();
            return Answer {
                limits: limits(0.0),
                parts: vec![self.piece.name.clone()],
                ..Answer::new(Subject::BodyWidth, Verdict::Skipped, text)
            };
        }
        let of = if is_only {
            String::new()
        } else {
            format!(" of body \"{}\"", lying.name())
        };
        let solid = lying.solid().kernel();
        let answer = match narrowest(solid, least) {
            Err(e) => {
                let text = format!(
                    "the walls and strokes{of} could not be measured. Look at thin walls and letters in the slicer. The cause: {e}"
                );
                unclear(Subject::BodyWidth, &parts, text)
            }
            Ok(None) => {
                let text = format!("no wall or stroke{of} is narrower, seen from above");
                Outcome::Passed.answer(Basis::Sampled, Subject::BodyWidth, &parts, text)
            }
            Ok(Some(Narrow { stroke, limit })) => {
                let (outcome, hint) = match asked {
                    Some(_) => (Outcome::Failed, ""),
                    None => (
                        Outcome::Warned,
                        ". `least_width` allows a thin wall that you want",
                    ),
                };
                let text = format!(
                    "wide at the narrowest place{of}, around {} with the part turned the way it prints. The slicer may leave it out there and print nothing in its place{}{hint}",
                    place_text(stroke.at),
                    beside_text(solid, stroke, limit)
                );
                return Answer {
                    measured: Some(mm(settled(stroke.size))),
                    limits: limits(limit),
                    place: Some(stroke.at.into()),
                    ..outcome.answer(Basis::Sampled, Subject::BodyWidth, &parts, text)
                };
            }
        };
        Answer {
            limits: limits(least.above),
            ..answer
        }
    }
}

/// The thinnest stroke of those below their limit
///
/// It cuts each piece of the body between its flat faces and along them, so a slope counts neither
/// as a side of a stroke nor as an edge. Where walls lean, it also cuts next to those faces. A
/// piece that is round all over is cut level through its middle
pub(super) fn narrowest(solid: &Solid, least: Least) -> Result<Option<Narrow>, ShapeError> {
    let mut best = None;
    for piece in &solid.bodies()? {
        let mut is_hit = false;
        for cut in cuts_along_faces(piece, least)? {
            is_hit |= cut.narrower_in(piece, &mut best)?;
        }
        if is_hit {
            continue;
        }
        let around = piece.bounds();
        let middle = Cut {
            plane: Plane::facing(around.center(), Direction::Z)?,
            least: if around.low.z < TOUCH {
                least.on_bed
            } else {
                least.above
            },
            ends: None,
        };
        middle.narrower_in(piece, &mut best)?;
    }
    Ok(best)
}

impl Cut {
    /// Keeps the thinner stroke. Gives whether the cut meets the solid
    fn narrower_in(self, solid: &Solid, best: &mut Option<Narrow>) -> Result<bool, ShapeError> {
        let sheet = match solid.section(self.plane) {
            Ok(Some(sheet)) => sheet,
            // between two pieces, one above the other
            Ok(None) => return Ok(false),
            Err(e) if e.is_over_budget() => return Err(e),
            // the middle of a symmetric part can be the one height at which two of its hollows
            // touch
            Err(_) => {
                let normal = self.plane.normal();
                let aside = self.plane.origin() + normal.vector() * ASIDE;
                let sheet = solid.section(Plane::facing(aside, normal)?)?;
                sheet.ok_or_else(|| ShapeError::from(Nothing))?
            }
        };
        // a turn and the file round a width at its limit, which is no fault. A ridge must not hide
        // a wall that is a little wider
        let limit = self.least - ROUNDED;
        let below = best.map_or(limit, |b| b.stroke.size.min(limit));
        let counts = |stroke| self.shows(solid, stroke);
        let found = sheet
            .drawing()
            .stroke_where(below, counts, Tolerance::default())?;
        if let Some(stroke) = found {
            *best = Some(Narrow {
                stroke: Stroke {
                    size: stroke.width,
                    at: self.plane.to_world(stroke.at),
                },
                limit: self.least,
            });
        }
        Ok(true)
    }

    /// Whether a stroke in a cut is a wall, and not the tip of a ridge
    fn shows(&self, solid: &Solid, stroke: WidthAt) -> bool {
        let goes_on = |step| goes_on(solid, self.plane, stroke, step);
        if let Some(ends) = self.ends
            && !(goes_on(ends.below) && goes_on(ends.above))
        {
            return false;
        }
        // levels can be so close that no wall leans between two of them, as beside the round
        // strokes of a letter in a wall
        !tip::runs_out(solid, self.plane, stroke, self.least)
    }
}

/// Whether there is material a step away from a stroke, or beside that, as a wall can lean by up to
/// 45 degrees. Steeper ones are floors
fn goes_on(solid: &Solid, plane: Plane, stroke: WidthAt, step: V3) -> bool {
    // the tip of a ridge has no material around its middle. A wall has some, however thin it is
    let around = ASIDE.min(0.25 * stroke.width);
    if has_material(solid, plane, stroke.at, around, step) {
        return true;
    }
    const WAYS: [(f64, f64); 8] = [
        (1.0, 0.0),
        (0.7, 0.7),
        (0.0, 1.0),
        (-0.7, 0.7),
        (-1.0, 0.0),
        (-0.7, -0.7),
        (0.0, -1.0),
        (0.7, -0.7),
    ];
    let far = (step.len() / HALF_LAYER).ceil() as usize;
    (1..=far).any(|i| {
        WAYS.iter().any(|&(x, y)| {
            let beside = stroke.at + v2(x, y) * (HALF_LAYER * i as f64);
            has_material(solid, plane, beside, around, step)
        })
    })
}

fn has_material(solid: &Solid, plane: Plane, at: V2, around: f64, step: V3) -> bool {
    let sides = [
        v2(around, 0.0),
        v2(-around, 0.0),
        v2(0.0, around),
        v2(0.0, -around),
    ];
    sides
        .iter()
        .all(|&d| solid.contains(plane.to_world(at + d) + step))
}

/// Cuts between the levels of the flat faces, for every direction that broad ones have, and for
/// level ones of any size
fn cuts_along_faces(solid: &Solid, least: Least) -> Result<Vec<Cut>, ShapeError> {
    let faces = lying_faces(solid);
    let mut out = Vec::new();
    let lies = solid.bounds().low.z < TOUCH;
    for way in broad_ways(&faces) {
        let normal = Direction::new(way)?;
        let along = solid.points().iter().map(|p| p.dot(way));
        let (low, high) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        // only level cuts can go through the first layer
        let is_level = lies && way.z > 1.0 - PARALLEL;
        let levels = levels_along(&faces, way);
        for h in cut_heights(&levels, &leaning_spans(solid, way), low, high, is_level) {
            out.push(Cut {
                plane: Plane::facing(way * h.at, normal)?,
                least: if is_level && h.is_first {
                    least.on_bed
                } else {
                    least.above
                },
                ends: h.leans.map(|(below, above)| CutEnds {
                    below: way * -below,
                    above: way * above,
                }),
            });
        }
    }
    Ok(out)
}

fn lying_faces(solid: &Solid) -> Vec<LyingFace> {
    let faces = solid.places().map(|[a, b, c]| LyingFace {
        normal: (b - a).cross(c - a),
        corner: a,
    });
    let is_lying = |f: &LyingFace| {
        let size = f.normal.len();
        f.normal.z.abs() >= LEAST_RISE * size && size != 0.0
    };
    faces.filter(is_lying).collect()
}

fn broad_ways(faces: &[LyingFace]) -> Vec<V3> {
    // in the order of their first faces, which decides between directions with the same area
    let mut sums: Vec<V3> = Vec::new();
    let mut entry: HashMap<[i64; 3], usize> = HashMap::new();
    let mut total = 0.0;
    for f in faces {
        let size = f.normal.len();
        total += size;
        let up = if f.normal.z < 0.0 {
            -f.normal
        } else {
            f.normal
        };
        let key = [up.x, up.y, up.z].map(|x| (x / size * 1e4).round() as i64);
        let i = *entry.entry(key).or_insert_with(|| {
            sums.push(ORIGIN);
            sums.len() - 1
        });
        sums[i] = sums[i] + up;
    }
    // rounding can put faces of one direction into two entries, so each looks at all that are not
    // tiny
    let mut some: Vec<Broad> = sums
        .into_iter()
        .filter(|s| s.len() >= BROAD * BROAD * total)
        .map(|s| Broad {
            way: s * (1.0 / s.len()),
            area: s.len(),
        })
        .collect();
    some.sort_by(|a, b| b.area.total_cmp(&a.area).then(a.way.x.total_cmp(&b.way.x)));
    let mut ways: Vec<V3> = Vec::new();
    for s in &some {
        let is_same = |w: V3| w.dot(s.way) > 1.0 - PARALLEL;
        if ways.iter().any(|&w| is_same(w)) {
            continue;
        }
        let same = some.iter().filter(|other| is_same(other.way));
        if same.fold(0.0, |sum, b| sum + b.area) >= BROAD * total {
            ways.push(s.way);
        }
    }
    // layers are level, so a small level face counts too, such as the top of a fin on a ball
    let has_flat = faces
        .iter()
        .any(|f| f.normal.z.abs() > (1.0 - PARALLEL) * f.normal.len());
    if has_flat && !ways.iter().any(|w| w.z > 1.0 - PARALLEL) {
        ways.push(v3(0.0, 0.0, 1.0));
    }
    ways
}

/// The levels from low to high
fn levels_along(faces: &[LyingFace], way: V3) -> Vec<Level> {
    let mut all: Vec<Level> = Vec::new();
    for f in faces {
        let (size, up) = (f.normal.len(), f.normal.dot(way));
        if up.abs() > (1.0 - PARALLEL) * size {
            all.push(Level {
                at: f.corner.dot(way),
                area: size,
                up,
            });
        }
    }
    let by_height = |a: &Level, b: &Level| a.at.total_cmp(&b.at);
    all.sort_by(by_height);
    let mut out: Vec<Level> = Vec::new();
    for l in all {
        match out.last_mut() {
            Some(last) if l.at - last.at < ONE_LEVEL => {
                last.area += l.area;
                last.up += l.up;
            }
            _ => out.push(l),
        }
    }
    if out.len() > MOST_LEVELS {
        out.sort_by(|a, b| b.area.total_cmp(&a.area));
        out.truncate(MOST_LEVELS);
        out.sort_by(by_height);
    }
    out
}

/// The heights that each face covers which leans, so that walls change their width along it
fn leaning_spans(solid: &Solid, way: V3) -> Vec<(f64, f64)> {
    let faces = solid.places().filter(|[a, b, c]| {
        let n = (*b - *a).cross(*c - *a);
        n.dot(way).abs() > UPRIGHT * n.len()
    });
    faces
        .map(|face| {
            let [x, y, z] = face.map(|p| p.dot(way));
            (x.min(y).min(z), x.max(y).max(z))
        })
        .collect()
}

/// Heights between all levels, and between the last ones and the `low` and `high` ends of the body
/// where it is round
///
/// Where walls lean, the width halfway says little about the ends, so those get their own cuts. On
/// the bed the first layer has to hold. Elsewhere one layer less at a sharp rim is no loss, and the
/// cut lies in the one after it
fn cut_heights(
    levels: &[Level],
    leaning: &[(f64, f64)],
    low: f64,
    high: f64,
    on_bed: bool,
) -> Vec<CutHeight> {
    let [lowest, .., highest] = levels else {
        // a direction only counts with a face across it
        return levels.first().map_or(Vec::new(), |&only| {
            let ends = [
                (only.at - low > SKIN).then_some(low),
                Some(only.at),
                (high - only.at > SKIN).then_some(high),
            ];
            let all: Vec<f64> = ends.into_iter().flatten().collect();
            if let [at] = all[..] {
                let step = if only.up > 0.0 { -SKIN } else { SKIN };
                return vec![CutHeight {
                    at: at + step,
                    is_first: true,
                    leans: None,
                }];
            }
            heights_between(&all, leaning, (only.at, only.at), on_bed)
        });
    };
    let mut all = Vec::with_capacity(levels.len() + 2);
    all.extend((lowest.at - low > SKIN).then_some(low));
    all.extend(levels.iter().map(|l| l.at));
    all.extend((high - highest.at > SKIN).then_some(high));
    heights_between(&all, leaning, (lowest.at, highest.at), on_bed)
}

/// The cuts between heights that follow each other. `flat` has the lowest and the highest one with
/// a flat face
fn heights_between(
    all: &[f64],
    leaning: &[(f64, f64)],
    flat: (f64, f64),
    on_bed: bool,
) -> Vec<CutHeight> {
    let mut out = Vec::new();
    for (i, pair) in all.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let leans = to - from > SKIN
            && leaning
                .iter()
                .any(|s| s.1.min(to) - s.0.max(from) > ONE_LEVEL);
        let half = RIDGE.min((to - from) / 2.0 - ONE_LEVEL);
        out.push(CutHeight {
            at: (from + to) / 2.0,
            is_first: i == 0 && !leans,
            leans: leans.then_some((half, half)),
        });
        let mut beside_end = |step: f64, is_upper: bool| {
            if step >= (to - from) / 2.0 {
                return;
            }
            let (near, far) = (step - ONE_LEVEL, RIDGE.min(to - from - step - ONE_LEVEL));
            out.push(if is_upper {
                CutHeight {
                    at: to - step,
                    is_first: false,
                    leans: Some((far, near)),
                }
            } else {
                CutHeight {
                    at: from + step,
                    is_first: i == 0,
                    leans: Some((near, far)),
                }
            });
        };
        // the round end of a body has no width of its own
        if leans && from >= flat.0 {
            beside_end(if on_bed && i == 0 { HALF_LAYER } else { SKIN }, false);
        }
        if leans && to <= flat.1 {
            beside_end(SKIN, true);
        }
    }
    out
}
