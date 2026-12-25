//! Walls, ribs, strokes and marks that are too narrow for the line of a printer

mod beside;
mod pinched;
mod tip;

use std::cell::OnceCell;
use std::collections::HashMap;

use bloodcad_kernel::{
    Bounds, Direction, ORIGIN, Plane, Probe, ShapeError, Sheet, Solid, Tolerance, V2, V3, WidthAt,
    v2, v3,
};

use super::file::Filed;
use super::{Outcome, TOUCH, mm, unclear};
use crate::part::Body;
use crate::report::{Answer, Limits, Subject};
use crate::text::{place_text, settled};
use beside::{beside_text, rib_text};
use tip::ThinEnd;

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

/// How far a place beside another one lies from it, in mm
const ASIDE: f64 = 0.03;

/// Where a cut fails, these places along its normal are tried in turn, in mm
const BESIDE_TOUCH: [f64; 4] = [1e-3, -1e-3, ASIDE, -ASIDE];

/// How much a stroke may lack, in mm. The report shows four decimals
const ROUNDED: f64 = 5e-5;

/// The largest levels of one direction that leans are looked at, up to this many
const MOST_LEVELS: usize = 256;

/// What strokes and walls need, in mm
#[derive(Clone, Copy)]
pub(super) struct Least {
    pub(super) above: f64,
    pub(super) on_bed: f64,
}

impl Least {
    /// What a nozzle of 0.4 mm needs
    pub(super) const STANDARD: Self = Self {
        above: LEAST_STROKE,
        on_bed: LEAST_STROKE_ON_BED,
    };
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
    /// How far it reaches out of a wall, if it is the thin end of a rib that is too long to pass
    rib: Option<f64>,
}

/// What a search for thin strokes found
#[derive(Clone, Copy, Default)]
pub(super) struct Looked {
    /// The thinnest stroke of those below their limit
    pub(super) narrow: Option<Narrow>,
    /// Why a thinner one can be left, or one at all
    pub(super) left_out: Option<LeftOut>,
}

/// Places that a search did not look at
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeftOut {
    /// More flat faces across a direction that leans than are looked at
    Levels,
    /// More thin places than are looked at
    Places,
}

impl LeftOut {
    fn text(self) -> &'static str {
        match self {
            Self::Levels => {
                "it has more than 256 flat faces that lean the same way, one above the other"
            }
            Self::Places => "it has too many places where two sides come close to each other",
        }
    }
}

/// A piece of a body, ready for questions about small places in it
struct Piece<'a> {
    solid: &'a Solid,
    probe: OnceCell<Probe>,
}

impl<'a> Piece<'a> {
    fn of(solid: &'a Solid) -> Self {
        Self {
            solid,
            probe: OnceCell::new(),
        }
    }

    fn probe(&self) -> &Probe {
        self.probe.get_or_init(|| self.solid.probe())
    }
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
    /// How far a wall that leans has to go on below and above the cut. None where walls are upright
    leans: Option<(f64, f64)>,
}

impl Filed<'_> {
    /// Looks at each body, as one beside others may be too narrow where the part as a whole is
    /// thick enough
    ///
    /// It looks at them as they were made. Rounded points turn flat faces a little, and then they
    /// are in one plane no more
    pub(super) fn check_widths(&self, answers: &mut Vec<Answer>) {
        let bodies = &self.piece.bodies;
        answers.extend(
            bodies
                .iter()
                .map(|b| self.check_width(b, bodies.len() == 1)),
        );
    }

    fn check_width(&self, lying: &Body, is_only: bool) -> Answer {
        let asked = self.piece.options.least_width.map(|x| x.in_mm());
        let least = asked.map_or(Least::STANDARD, |x| Least {
            above: x,
            on_bed: x,
        });
        let parts = [&self.piece.name];
        let limits = |x: f64| Some(Limits::AtLeast(mm(x)));
        if least.above <= 0.0 {
            let text = "any wall or stroke is wanted, so none was measured".into();
            return Answer {
                limits: limits(0.0),
                ..Outcome::Passed.answer(Subject::BodyWidth, &parts, text)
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
            Ok(Looked {
                narrow: None,
                left_out: Some(left_out),
            }) => {
                let text = format!(
                    "the walls and strokes{of} were not all measured, as {}. Look at thin walls and letters in the slicer",
                    left_out.text()
                );
                unclear(Subject::BodyWidth, &parts, text)
            }
            Ok(Looked {
                narrow: None,
                left_out: None,
            }) => {
                let text = format!("no wall or stroke{of} is narrower, seen from above");
                Outcome::Passed.answer(Subject::BodyWidth, &parts, text)
            }
            Ok(Looked {
                narrow: Some(Narrow { stroke, limit, rib }),
                ..
            }) => {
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
                    rib.map_or_else(|| beside_text(&solid.probe(), stroke, limit), rib_text)
                );
                return Answer {
                    measured: Some(mm(settled(stroke.size))),
                    limits: limits(limit),
                    place: Some(stroke.at.into()),
                    ..outcome.answer(Subject::BodyWidth, &parts, text)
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
/// It cuts each piece of the body level at the heights where the solid itself shows a thin wall, and
/// [`pinched::look`] tells what that promises. The first layer gets a cut of its own.
///
/// Along other directions with broad flat faces across them, as in a part that leans, it cuts between
/// those faces and next to them, so a slope counts neither as a side of a stroke nor as an edge. It
/// promises nothing between these cuts
pub(super) fn narrowest(solid: &Solid, least: Least) -> Result<Looked, ShapeError> {
    let mut out = Looked::default();
    for piece in &solid.bodies()? {
        let piece = Piece::of(piece);
        let best = &mut out.narrow;
        let faces = lying_faces(piece.solid);
        let t0 = std::time::Instant::now();
        if let Some(cut) = first_layer(piece.solid, &faces, least)? {
            cut.narrower_in(&piece, best)?;
        }
        let t1 = std::time::Instant::now();
        let FaceCuts { cuts, is_all } = cuts_along_faces(piece.solid, &faces, least)?;
        for cut in &cuts {
            cut.narrower_in(&piece, best)?;
        }
        if !is_all {
            out.left_out.get_or_insert(LeftOut::Levels);
        }
        let t2 = std::time::Instant::now();
        let t3 = std::time::Instant::now();
        if !pinched::look(&piece, &faces, least, best)? {
            out.left_out.get_or_insert(LeftOut::Places);
        }
        if std::env::var("RIMDEBUG").is_ok() {
            println!(
                "TIME first {:.1} leaning {:.1} ({} cuts) look {:.1}",
                (t1 - t0).as_secs_f64() * 1e3,
                (t2 - t1).as_secs_f64() * 1e3,
                cuts.len(),
                t3.elapsed().as_secs_f64() * 1e3
            );
        }
    }
    Ok(out)
}

/// The cut through the middle of the first layer, or lower where a level face is closer to the bed
fn first_layer(
    solid: &Solid,
    faces: &[LyingFace],
    least: Least,
) -> Result<Option<Cut>, ShapeError> {
    if solid.bounds().low.z >= TOUCH {
        return Ok(None);
    }
    let next = level_heights(faces).find(|&h| h > TOUCH + ONE_LEVEL);
    let next = next.unwrap_or(f64::INFINITY);
    let Bounds { low, high } = solid.bounds();
    // what is lower than a layer is cut through its middle, and all of it is in that layer
    let is_flat = high.z - low.z <= SKIN;
    let height = HALF_LAYER.min(0.5 * next).min(0.5 * (low.z + high.z));
    let up = v3(0.0, 0.0, 1.0);
    Ok(Some(Cut {
        plane: Plane::facing(up * height, Direction::Z)?,
        least: least.on_bed,
        // a sharp edge on the bed has no width of its own
        ends: (!is_flat).then(|| CutEnds {
            below: up * (ONE_LEVEL - height),
            above: up * RIDGE.min(next - height - ONE_LEVEL),
        }),
    }))
}

/// The heights of all level faces, from low to high
fn level_heights(faces: &[LyingFace]) -> impl Iterator<Item = f64> + use<> {
    let is_level = |f: &&LyingFace| f.normal.z.abs() > (1.0 - PARALLEL) * f.normal.len();
    let mut out: Vec<f64> = faces.iter().filter(is_level).map(|f| f.corner.z).collect();
    out.sort_by(f64::total_cmp);
    out.into_iter()
}

impl Cut {
    /// Keeps the thinner stroke. Gives whether the cut meets the solid
    fn narrower_in(
        &self,
        piece: &Piece<'_>,
        best: &mut Option<Narrow>,
    ) -> Result<bool, ShapeError> {
        let Some(sheet) = self.sheet(piece.solid)? else {
            // between two pieces, one above the other
            return Ok(false);
        };
        let counts = |stroke: WidthAt| self.shows(piece.probe(), stroke);
        let drawing = sheet.drawing();
        let found = drawing.stroke_where(self.below(*best), counts, Tolerance::default())?;
        if let Some(stroke) = found {
            *best = Some(self.narrow(piece, stroke));
        }
        Ok(true)
    }

    /// A stroke has to be thinner than this to be worth a word
    fn below(&self, best: Option<Narrow>) -> f64 {
        // a turn and the file round a width at its limit, which is no fault. A ridge must not hide
        // a wall that is a little wider
        let limit = self.least - ROUNDED;
        best.map_or(limit, |b| b.stroke.size.min(limit))
    }

    fn narrow(&self, piece: &Piece<'_>, stroke: WidthAt) -> Narrow {
        Narrow {
            stroke: Stroke {
                size: stroke.width,
                at: self.plane.to_world(stroke.at),
            },
            limit: self.least,
            rib: match tip::thin_end(piece.probe(), self.plane, stroke, self.least) {
                Some(ThinEnd::OnWall { reach }) => Some(reach),
                _ => None,
            },
        }
    }

    fn sheet(&self, solid: &Solid) -> Result<Option<Sheet>, ShapeError> {
        let cause = match solid.section(self.plane) {
            Err(e) if !e.is_over_budget() => e,
            made => return made,
        };
        // the middle of a symmetric part can be the one height at which two of its hollows touch, and
        // above the last corner nothing is left
        let normal = self.plane.normal();
        for aside in BESIDE_TOUCH {
            let origin = self.plane.origin() + normal.vector() * aside;
            match solid.section(Plane::facing(origin, normal)?) {
                Ok(None) => {}
                Err(e) if !e.is_over_budget() => {}
                made => return made,
            }
        }
        Err(cause)
    }

    /// Whether a stroke in a cut is a wall, and not the tip of a ridge
    fn shows(&self, solid: &Probe, stroke: WidthAt) -> bool {
        self.continues(solid, stroke) && !tip::is_end(solid, self.plane, stroke, self.least)
    }

    /// Whether a stroke goes on past the cut as a wall rather than ending at a ridge
    fn continues(&self, solid: &Probe, stroke: WidthAt) -> bool {
        let goes_on = |step| goes_on(solid, self.plane, stroke, step);
        self.ends
            .is_none_or(|ends| goes_on(ends.below) && goes_on(ends.above))
    }
}

/// Whether there is material a step away from a stroke, or beside that, as a wall can lean by up to
/// 45 degrees. Steeper ones are floors
fn goes_on(solid: &Probe, plane: Plane, stroke: WidthAt, step: V3) -> bool {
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

fn has_material(solid: &Probe, plane: Plane, at: V2, around: f64, step: V3) -> bool {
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

/// Cuts between levels, and whether all levels are among them that no other search looks at
struct FaceCuts {
    cuts: Vec<Cut>,
    is_all: bool,
}

/// Cuts between the levels of the flat faces, for every direction that broad ones have, but for level
/// ones
fn cuts_along_faces(
    solid: &Solid,
    faces: &[LyingFace],
    least: Least,
) -> Result<FaceCuts, ShapeError> {
    let mut out = Vec::new();
    let mut is_all = true;
    for way in broad_ways(faces) {
        let normal = Direction::new(way)?;
        let along = solid.points().iter().map(|p| p.dot(way));
        let (low, high) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        let mut levels = levels_along(faces, way);
        is_all &= !keep_largest(&mut levels);
        for h in cut_heights(&levels, &leaning_spans(solid, way), low, high) {
            out.push(Cut {
                plane: Plane::facing(way * h.at, normal)?,
                least: least.above,
                ends: h.leans.map(|(below, above)| CutEnds {
                    below: way * -below,
                    above: way * above,
                }),
            });
        }
    }
    Ok(FaceCuts { cuts: out, is_all })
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
    ways.retain(|w| w.z <= 1.0 - PARALLEL);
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
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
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
    out
}

/// Leaves out the smallest levels when there are too many, and says whether it did
fn keep_largest(levels: &mut Vec<Level>) -> bool {
    if levels.len() <= MOST_LEVELS {
        return false;
    }
    levels.sort_by(|a, b| b.area.total_cmp(&a.area));
    levels.truncate(MOST_LEVELS);
    levels.sort_by(|a, b| a.at.total_cmp(&b.at));
    true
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
/// Where walls lean, the width halfway says little about the ends, so those get their own cuts.
/// One layer less at a sharp rim is no loss, and the cut lies in the one after it
fn cut_heights(levels: &[Level], leaning: &[(f64, f64)], low: f64, high: f64) -> Vec<CutHeight> {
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
                    leans: None,
                }];
            }
            heights_between(&all, leaning, (only.at, only.at))
        });
    };
    let mut all = Vec::with_capacity(levels.len() + 2);
    all.extend((lowest.at - low > SKIN).then_some(low));
    all.extend(levels.iter().map(|l| l.at));
    all.extend((high - highest.at > SKIN).then_some(high));
    heights_between(&all, leaning, (lowest.at, highest.at))
}

/// The cuts between heights that follow each other. `flat` has the lowest and the highest one with
/// a flat face
fn heights_between(all: &[f64], leaning: &[(f64, f64)], flat: (f64, f64)) -> Vec<CutHeight> {
    let mut out = Vec::new();
    for pair in all.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let leans = to - from > SKIN
            && leaning
                .iter()
                .any(|s| s.1.min(to) - s.0.max(from) > ONE_LEVEL);
        let half = RIDGE.min((to - from) / 2.0 - ONE_LEVEL);
        out.push(CutHeight {
            at: (from + to) / 2.0,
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
                    leans: Some((far, near)),
                }
            } else {
                CutHeight {
                    at: from + step,
                    leans: Some((near, far)),
                }
            });
        };
        // the round end of a body has no width of its own
        if leans && from >= flat.0 {
            beside_end(SKIN, false);
        }
        if leans && to <= flat.1 {
            beside_end(SKIN, true);
        }
    }
    out
}
