//! Walls, ribs, strokes and marks that are too narrow for the line of a printer

mod beside;
mod disc;
mod profile;

use std::cell::OnceCell;
use std::collections::HashMap;

use feruscad_kernel::{
    Bounds, Direction, ORIGIN, Plane, Probe, ShapeError, Sheet, Solid, Table, Tolerance, Triangle,
    V3, WidthAt, v3,
};

use super::file::Filed;
use super::{Outcome, TOUCH, mm, unclear};
use crate::part::Body;
use crate::printer::{Printer, USUAL_NOZZLE};
use crate::report::{Answer, Basis, Detail, Limits, Subject, Verdict as ReportVerdict};
use crate::text::{place_text, settled};
use beside::{beside_text, rib_text};
use disc::Follow;
pub(super) use disc::TrackLimits;
use profile::Verdict;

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

impl Looked {
    fn consider(&mut self, stroke: Stroke, limit: f64, rib: Option<f64>) -> bool {
        if stroke.size >= limit - ROUNDED
            || self.narrow.is_some_and(|b| b.stroke.size <= stroke.size)
        {
            return false;
        }
        self.narrow = Some(Narrow { stroke, limit, rib });
        true
    }
}

/// Places that a search did not look at
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeftOut {
    /// More flat faces across a direction that leans than are looked at
    Levels,
    /// The kernel could not finish the candidate search
    Places,
    /// A disc could not be followed to both ends
    Tracking,
}

impl LeftOut {
    fn text(self) -> &'static str {
        match self {
            Self::Levels => {
                "it has more than 256 flat faces that lean the same way, one above the other"
            }
            Self::Tracking => "a stroke could not be followed to both ends",
            Self::Places => "it has too many places where two sides come close to each other",
        }
    }
}

/// A piece of a body, ready for questions about small places in it
struct Piece<'a> {
    solid: &'a Solid,
    probe: OnceCell<Probe>,
    sheets: OnceCell<Table<Triangle, u32>>,
}

impl<'a> Piece<'a> {
    fn of(solid: &'a Solid) -> Self {
        Self {
            solid,
            probe: OnceCell::new(),
            sheets: OnceCell::new(),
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
    /// Whether this cut measures the first layer on the print bed
    is_first_layer: bool,
}

/// A height to cut at
#[derive(Clone, Copy)]
struct CutHeight {
    at: f64,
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
                ..Answer::new(Subject::BodyWidth, ReportVerdict::Skipped, text)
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
                Outcome::Passed.answer(Basis::Sampled, Subject::BodyWidth, &parts, text)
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
/// For each piece of the body it cuts the first layer, cuts between broad flat faces along leaning
/// directions, and follows held inscribed discs up and down from every candidate place that
/// [`Solid::thin_starts`] finds
pub(super) fn narrowest(solid: &Solid, least: Least) -> Result<Looked, ShapeError> {
    narrowest_within(solid, least, TrackLimits::for_least(least.above))
}

/// Same as [`narrowest`], with explicit tracking caps for tests
pub(super) fn narrowest_within(
    solid: &Solid,
    least: Least,
    limits: TrackLimits,
) -> Result<Looked, ShapeError> {
    let mut out = Looked::default();
    for piece in &solid.bodies()? {
        let piece = Piece::of(piece);
        let faces = lying_faces(piece.solid);
        if let Some(cut) = first_layer(piece.solid, &faces, least)? {
            let mut cut_limits = limits;
            cut_limits.max_reach = limits
                .max_reach
                .min(TrackLimits::for_least(cut.least).max_reach);
            cut.narrower_in(&piece, cut_limits, &mut out)?;
        }
        let FaceCuts { cuts, is_all } = cuts_along_faces(piece.solid, &faces, least)?;
        for cut in &cuts {
            cut.narrower_in(&piece, limits, &mut out)?;
        }
        if !is_all {
            out.left_out.get_or_insert(LeftOut::Levels);
        }
        follow_starts(&piece, least, limits, &mut out)?;
    }
    Ok(out)
}

/// Follows a held disc from every kernel candidate start above the first-layer floor
fn follow_starts(
    piece: &Piece<'_>,
    least: Least,
    limits: TrackLimits,
    out: &mut Looked,
) -> Result<(), ShapeError> {
    let on_bed = piece.solid.bounds().low.z < TOUCH;
    let (from, floor) = if !on_bed {
        (f64::NEG_INFINITY, f64::NEG_INFINITY)
    } else if least.on_bed < least.above {
        // first layer has a narrower limit of its own; keep tracking strictly above it
        (SKIN, SKIN)
    } else {
        (HALF_LAYER, f64::NEG_INFINITY)
    };
    let found = piece.solid.thin_starts(least.above, from)?;
    if !found.is_whole {
        out.left_out.get_or_insert(LeftOut::Places);
    }
    if found.starts.is_empty() {
        return Ok(());
    }
    let plane = Plane::facing(ORIGIN, Direction::Z)?;
    let mut follow = Follow::new(piece, plane, least.above, limits);
    follow.floor = floor;
    for start in &found.starts {
        if let Some(best) = out.narrow
            && start.width >= best.stroke.size - 1e-5
        {
            break;
        }
        match follow.verdict_start(start)? {
            Verdict::Wall { rib, s, w, c } => {
                out.consider(
                    Stroke {
                        size: w,
                        at: follow.place(c, s),
                    },
                    least.above,
                    rib,
                );
            }
            Verdict::Unknown => {
                out.left_out.get_or_insert(LeftOut::Tracking);
            }
            Verdict::Wide | Verdict::Tip | Verdict::Rib(_) => {}
        }
    }
    Ok(())
}

/// The cut through the middle of the first layer, or lower where a level face is closer to the bed
fn first_layer(
    solid: &Solid,
    faces: &[LyingFace],
    least: Least,
) -> Result<Option<Cut>, ShapeError> {
    if solid.bounds().low.z >= TOUCH || least.on_bed <= 0.0 {
        return Ok(None);
    }
    let next = level_heights(faces).find(|&h| h > TOUCH + ONE_LEVEL);
    let next = next.unwrap_or(f64::INFINITY);
    let Bounds { low, high } = solid.bounds();
    let height = HALF_LAYER.min(0.5 * next).min(0.5 * (low.z + high.z));
    let up = v3(0.0, 0.0, 1.0);
    Ok(Some(Cut {
        plane: Plane::facing(up * height, Direction::Z)?,
        least: least.on_bed,
        is_first_layer: true,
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
    /// Keeps each confirmed wall with its own cut and tracking result
    fn narrower_in(
        &self,
        piece: &Piece<'_>,
        limits: TrackLimits,
        out: &mut Looked,
    ) -> Result<(), ShapeError> {
        let Some(sheet) = self.sheet(piece.solid)? else {
            return Ok(());
        };
        // a retry beside a vertex plane changes the height of every stroke in the cut
        let plane = sheet.plane();
        let mut follow = Follow::new(piece, plane, self.least, limits);
        let below = out.narrow.map_or(self.least - ROUNDED, |b| {
            b.stroke.size.min(self.least - ROUNDED)
        });
        let mut error = None;
        let shows = |stroke: WidthAt| {
            if error.is_some() {
                return false;
            }
            let at = plane.to_world(stroke.at);
            match follow.verdict_cut(at) {
                Ok(Verdict::Wall { rib, s, w, c }) => {
                    // a grain shorter than two layers is measured at its equator
                    let stroke = if self.is_first_layer && w > stroke.width + 1e-3 {
                        Stroke {
                            size: w,
                            at: follow.place(c, s),
                        }
                    } else {
                        Stroke {
                            size: stroke.width,
                            at,
                        }
                    };
                    out.consider(stroke, self.least, rib)
                }
                Ok(Verdict::Unknown) => {
                    out.left_out.get_or_insert(LeftOut::Tracking);
                    false
                }
                Ok(Verdict::Wide | Verdict::Tip | Verdict::Rib(_)) => false,
                Err(e) => {
                    error = Some(e);
                    false
                }
            }
        };
        sheet
            .drawing()
            .stroke_where(below, shows, Tolerance::default())?;
        error.map_or(Ok(()), Err)
    }

    fn sheet(&self, solid: &Solid) -> Result<Option<Sheet>, ShapeError> {
        let cause = match solid.section(self.plane) {
            Err(e) if !e.is_over_budget() => e,
            made => return made,
        };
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
}

/// Cuts between levels, and whether all levels are among them that no other search looks at
struct FaceCuts {
    cuts: Vec<Cut>,
    is_all: bool,
}

/// Cuts between the levels of the flat faces, for every direction that broad ones have, but for
/// level ones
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
                is_first_layer: false,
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
fn cut_heights(levels: &[Level], leaning: &[(f64, f64)], low: f64, high: f64) -> Vec<CutHeight> {
    let [lowest, .., highest] = levels else {
        return levels.first().map_or(Vec::new(), |&only| {
            let ends = [
                (only.at - low > SKIN).then_some(low),
                Some(only.at),
                (high - only.at > SKIN).then_some(high),
            ];
            let all: Vec<f64> = ends.into_iter().flatten().collect();
            if let [at] = all[..] {
                let step = if only.up > 0.0 { -SKIN } else { SKIN };
                return vec![CutHeight { at: at + step }];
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
        out.push(CutHeight {
            at: (from + to) / 2.0,
        });
        let mut beside_end = |step: f64, is_upper: bool| {
            if step >= (to - from) / 2.0 {
                return;
            }
            out.push(CutHeight {
                at: if is_upper { to - step } else { from + step },
            });
        };
        if leans && from >= flat.0 {
            beside_end(SKIN, false);
        }
        if leans && to <= flat.1 {
            beside_end(SKIN, true);
        }
    }
    out
}
