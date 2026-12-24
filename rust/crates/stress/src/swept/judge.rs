//! Judges random sweeps without the code that made them

use bloodcad_kernel::{
    Profile, ShapeError, Solid, SweepError, SweepOptions, SweepTwist, SweepWall, v3,
};

use super::cases::{
    ChangingCase, Duct, LoftCase, Neck, TightBend, changing_case, ends_of, guided_case, sweep_case,
};
use super::coils::{PipeCase, SpringCase};
use super::necks::NeckGrid;
use super::spread::{TubeSide, TubeWall, triangles_of};
use super::{SweepCase, Swept};
use crate::edges::verdict::files_well;
use crate::shells::tree::TriangleTree;

/// How steep a duct may flare against its path so that it must not be refused
const GENTLE_FLARE: f64 = 0.6;

/// What came of one random sweep
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SweptVerdict {
    /// Closed, with the size and the wall that it should have
    Right,
    /// Refused with an error that names the place, where that is allowed
    Refused(String),
    /// Refused without need, or built wrong
    Wrong(String),
}

/// Why a sweep is not right, and whether that is allowed
type Judged = Result<(), SweptVerdict>;

fn wrong(why: impl ToString) -> SweptVerdict {
    SweptVerdict::Wrong(why.to_string())
}

impl From<ShapeError> for SweptVerdict {
    fn from(e: ShapeError) -> Self {
        Self::Wrong(format!("could not be drawn: {e}"))
    }
}

/// Builds the sweep of a seed and judges it
pub fn swept_judge(family: Swept, seed: u64) -> SweptVerdict {
    let judged = match family {
        Swept::Sweeps => sweep_case(seed)
            .map_err(SweptVerdict::from)
            .and_then(|c| judge_sweep(&c)),
        Swept::Ducts => judge_duct(seed),
        Swept::Necks => judge_neck(seed),
        Swept::TightBends => judge_tight(seed),
        Swept::Springs => judge_spring(seed),
        Swept::Pipes => judge_pipe(seed, false),
        Swept::RoundedPipes => judge_pipe(seed, true),
        Swept::Changing => judge_changing(seed),
        Swept::Guided => judge_guided(seed),
        Swept::Lofts => judge_loft(seed),
    };
    judged.err().unwrap_or(SweptVerdict::Right)
}

/// Whether an error tells where on the path and what, as every refusal of a random sweep should. A
/// wall can also be too thick for a whole outline
fn names_place(e: SweepError) -> bool {
    matches!(
        e,
        SweepError::TurnsBack { .. }
            | SweepError::TightBend { .. }
            | SweepError::ShortPiece { .. }
            | SweepError::MeetsItself { .. }
            | SweepError::NoRoom { .. }
            | SweepError::UnevenWall { .. }
    )
}

fn refused(e: SweepError, may_fail: bool, label: &str) -> SweptVerdict {
    let why = format!("{e}, {label}");
    if may_fail {
        SweptVerdict::Refused(why)
    } else {
        SweptVerdict::Wrong(why)
    }
}

/// What a sweep looks like to somebody who counts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    /// Corners less edges plus faces
    euler: i64,
    shells: usize,
}

impl Shape {
    /// One body with so many holes through it
    fn pierced(holes: i64) -> Self {
        Self {
            euler: 2 - 2 * holes,
            shells: 1,
        }
    }

    /// Whether a file of the solid is clean, and the solid has this shape
    fn check(self, s: &Solid, label: &str) -> Judged {
        files_well(s).map_err(|why| wrong(format!("{why}, {label}")))?;
        let is = Self {
            euler: s.euler(),
            shells: s.shell_count(),
        };
        if is == self {
            Ok(())
        } else {
            Err(wrong(format!("{is:?} and not {self:?}, {label}")))
        }
    }
}

fn is_near(is: f64, should: f64, slack: f64) -> bool {
    (is - should).abs() <= slack
}

/// The wall of a sweep and its thickness, or none for a bar
fn tube_of(wall: SweepWall) -> Option<(TubeSide, f64)> {
    match wall {
        SweepWall::Solid => None,
        SweepWall::Inside(wall) => Some((TubeSide::Inside, wall)),
        SweepWall::Outside(wall) => Some((TubeSide::Around, wall)),
    }
}

fn judge_sweep(c: &SweepCase) -> Judged {
    let label = c.label.as_str();
    let s = c.solid().map_err(|e| refused(e, names_place(e), label))?;
    let round = c.ends.is_empty();
    let tube = tube_of(c.options.wall);
    let shape = match (round, tube) {
        (false, None) => Shape::pierced(0),
        (false, Some(_)) | (true, None) => Shape::pierced(1),
        // a ring with a sealed passage
        (true, Some(_)) => Shape {
            euler: 0,
            shells: 2,
        },
    };
    shape.check(&s, label)?;
    let Some((side, wall)) = tube else {
        // facets lie inside of curves. An outline that turns on around a sharp corner of the path
        // gains less on one side of the cut there than it loses on the other
        let most = match c.options.twist {
            SweepTwist::None => 0.03,
            _ => 0.05,
        };
        if is_near(s.volume(), c.volume, most * c.volume) {
            return Ok(());
        }
        let found = s.volume();
        return Err(wrong(format!(
            "volume {found} and not {}, {label}",
            c.volume
        )));
    };
    let full = SweepCase {
        options: SweepOptions {
            wall: SweepWall::Solid,
            ..c.options.clone()
        },
        ..c.clone()
    };
    let full = full
        .solid()
        .map_err(|e| wrong(format!("only the wall can be built: {e}, {label}")))?;
    match TubeWall::new(&full, &c.ends, side, wall).fault(&s, 0.05) {
        Some(why) => Err(wrong(format!("{why}, {label}"))),
        None => Ok(()),
    }
}

fn judge_duct(seed: u64) -> Judged {
    let duct = Duct::new(seed)?;
    let label = duct.label.as_str();
    let s = duct.case.solid().map_err(|e| {
        let may_fail = matches!(e, SweepError::UnevenWall { .. }) && duct.flare > GENTLE_FLARE;
        refused(e, may_fail, &format!("flare {}, {label}", duct.flare))
    })?;
    // one body with one passage, which is open all the way
    Shape::pierced(1).check(&s, label)?;
    let tree = TriangleTree::new(triangles_of(&s));
    let path = &duct.case.path;
    for i in 0..=20 {
        if tree.holds(path.at(f64::from(i) / 20.0)?) {
            return Err(wrong(format!("the passage is closed, {label}")));
        }
    }
    let ends = ends_of(path)?;
    let full = full_of(&duct.case)
        .map_err(|e| wrong(format!("only the wall can be built: {e}, {label}")))?;
    match TubeWall::new(&full, &ends, TubeSide::Inside, duct.wall).fault(&s, 0.1) {
        Some(why) => Err(wrong(format!("{why}, {label}"))),
        None => Ok(()),
    }
}

/// The same without a passage
fn full_of(c: &ChangingCase) -> Result<Solid, SweepError> {
    let options = SweepOptions {
        wall: SweepWall::Solid,
        ..c.options.clone()
    };
    ChangingCase {
        options,
        ..c.clone()
    }
    .solid()
}

/// A tube with a neck has the passage that a grid shows, or is refused because the wall would part
/// it
fn judge_neck(seed: u64) -> Judged {
    let neck = Neck::new(seed);
    let wall = neck.thickness;
    let within = matches!(neck.wall, SweepWall::Inside(_));
    let label = format!("{neck:?}");
    let grid = NeckGrid::around(&neck.outline, wall);
    let s = neck.solid()?.map_err(|e| {
        // a wall that grows parts the outline somewhere on the way. It keeps its corners sharp, so
        // it reaches further there than the grid says
        let shares = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0];
        let single = shares
            .iter()
            .all(|share| grid.parts(within, share * wall) == 1);
        let may_fail = matches!(e, SweepError::NoRoom { .. } | SweepError::UnevenWall { .. });
        refused(e, may_fail && !single, &label)
    })?;
    Shape::pierced(1).check(&s, &label)?;
    let tree = TriangleTree::new(triangles_of(&s));
    for p in grid.places.iter().step_by(7) {
        if is_near(p.far, wall, 0.02) || p.far < 0.02 {
            continue;
        }
        // the wall goes sharp around a corner, and so further than the grid says
        if p.at_corner && p.far > wall {
            continue;
        }
        let is_wall = p.is_inside == within && p.far < wall;
        if tree.holds(v3(p.at.x, p.at.y, 5.0)) != is_wall {
            return Err(wrong(format!(
                "a wall that is missing or in the way at {:?}, {label}",
                p.at
            )));
        }
    }
    Ok(())
}

/// A bend that is too tight has to say which radius works, and then that one has to work
fn judge_tight(seed: u64) -> Judged {
    let bend = TightBend::new(seed)?;
    match bend.tries()?.last() {
        Some(Ok(s)) if s.volume() > 0.0 => {
            files_well(s).map_err(|why| wrong(format!("{why}, {}", bend.label)))
        }
        Some(Err(e)) => Err(refused(*e, false, &bend.label)),
        _ => Err(wrong(format!("no volume, {}", bend.label))),
    }
}

/// A spring is closed, one body, as high as it says, and as heavy as its wire is long
fn judge_spring(seed: u64) -> Judged {
    let c = SpringCase::new(seed)?;
    let label = c.label.as_str();
    let spring = c.wound().map_err(|e| refused(e, c.may_fail, label))?;
    let s = spring.solid().map_err(|e| {
        let may_fail = matches!(e, SweepError::MeetsItself { .. }) && c.is_tight;
        refused(e, may_fail, &format!("wound but not built, {label}"))
    })?;
    // where the coils of a closed end run apart, the facets can leave slits between them
    let has_slits = c.euler < 0 && (-12..c.euler).contains(&s.euler());
    let euler = if has_slits { s.euler() } else { c.euler };
    Shape { euler, shells: 1 }.check(&s, label)?;
    let (low, high) = (s.bounds().low.z, s.bounds().high.z);
    let height = spring.free_length() + c.hooks;
    if !is_near(low, 0.0, c.slack) || !is_near(high, height, c.slack) {
        return Err(wrong(format!(
            "reaches from {low} to {high} in place of {height}, {label}"
        )));
    }
    let share = s.volume() / (c.area * spring.path().length());
    if (c.least..=1.005).contains(&share) {
        Ok(())
    } else {
        Err(wrong(format!(
            "has {share} of the volume of its wire, {label}"
        )))
    }
}

/// A pipe has an opening for every arm, and its whole wall around each
fn judge_pipe(seed: u64, is_rounded: bool) -> Judged {
    let c = PipeCase::new(seed, is_rounded)?;
    let label = c.label.as_str();
    let s = c.solid().map_err(|e| {
        let has_no_room = matches!(e, SweepError::TooLarge);
        refused(e, is_rounded && has_no_room, label)
    })?;
    // a passage with an opening for both ends of the main pipe and for each arm
    Shape::pierced(c.arms.len() as i64).check(&s, label)?;
    let tree = TriangleTree::new(triangles_of(&s));
    for (k, (arm, &side)) in c.arms.iter().zip(&c.sides).enumerate() {
        for i in 0..=20 {
            if tree.holds(arm.path.at(f64::from(i) / 20.0)?) {
                return Err(wrong(format!("passage {k} is closed, {label}")));
            }
        }
        // the open end of an arm has the whole wall around it
        let at = arm.path.at(0.97)?;
        for (deep, is_wall) in [(0.05, true), (0.95, true), (-0.05, false), (1.05, false)] {
            let p = at + side * (arm.bore / 2.0 + c.options.wall * deep);
            if tree.holds(p) != is_wall {
                return Err(wrong(format!(
                    "the wall of arm {k} is not where it should be, {label}"
                )));
            }
        }
    }
    Ok(())
}

/// Judges an outline that changes on the way, by its file, its holes and its wall
fn judge_way(
    c: &SweepCase,
    made: Result<Solid, SweepError>,
    full: impl FnOnce() -> Result<Solid, SweepError>,
) -> Judged {
    let label = c.label.as_str();
    let holes = c.profile.loops().len() - 1;
    let tube = tube_of(c.options.wall);
    let s = made.map_err(|e| {
        let may_fail = match e {
            SweepError::Bulges { .. } => true,
            // no wall goes along an outline with holes
            SweepError::Mismatch => tube.is_some() && holes > 0,
            // where a path bends, the guide beside it can end before the last outline
            SweepError::BadPath => {
                let ends = c.path.last_place() - c.path.first_place();
                c.path.length() > 1.001 * ends.len()
            }
            e => names_place(e),
        };
        refused(e, may_fail, label)
    })?;
    let shape = match tube {
        None => Shape::pierced(holes as i64),
        Some(_) => Shape::pierced(1),
    };
    shape.check(&s, label)?;
    let Some((side, wall)) = tube else {
        return Ok(());
    };
    let full = full().map_err(|e| wrong(format!("only the wall can be built: {e}, {label}")))?;
    match TubeWall::new(&full, &c.ends, side, wall).fault(&s, 0.1) {
        Some(why) => Err(wrong(format!("{why}, {label}"))),
        None => Ok(()),
    }
}

fn judge_changing(seed: u64) -> Judged {
    let c = changing_case(seed)?;
    let profile: Profile = c.stops[0].profile.clone();
    let view = SweepCase {
        profile,
        path: c.path.clone(),
        options: c.options.clone(),
        volume: f64::NAN,
        ends: ends_of(&c.path)?,
        label: format!("{:?}, {:?}", c.change, c.options),
    };
    judge_way(&view, c.solid(), || full_of(&c))
}

fn judge_guided(seed: u64) -> Judged {
    let c = guided_case(seed)?;
    let full = SweepCase {
        options: SweepOptions {
            wall: SweepWall::Solid,
            ..c.options.clone()
        },
        ..c.clone()
    };
    judge_way(&c, c.solid(), || full.solid())
}

/// A loft goes through all of its sections, and closes
fn judge_loft(seed: u64) -> Judged {
    let c = LoftCase::new(seed)?;
    let label = format!("loft of {} sections, {:?}", c.sections.len(), c.options);
    let s = c.solid().map_err(|e| {
        // tilted sections can cross, and holes can leave their outline
        let may_fail = matches!(e, SweepError::Bulges { .. } | SweepError::Mismatch)
            || matches!(e, SweepError::Shape(_));
        refused(e, may_fail, &label)
    })?;
    let holes = c.sections[0].profile.loops().len() - 1;
    Shape::pierced(holes as i64).check(&s, &label)
}
