//! Cuts where the solid itself shows that a wall is thin

use std::collections::HashMap;
use std::iter;

use bloodcad_kernel::{
    Direction, Pinch, PinchKind, PinchSearch, Plane, ShapeError, Sheet, ThinEnds, ThinExtent,
    ThinPlace, Tolerance, V2, WidthAt, v2, v3,
};

use super::{
    ASIDE, Cut, CutEnds, HALF_LAYER, Least, LyingFace, Narrow, ONE_LEVEL, Piece, RIDGE, ROUNDED,
    SKIN, TOUCH, level_heights, tip,
};

/// How far from its thinnest height a wall is looked at again, in mm, where that one is its end. The
/// first is one layer below the top of a wall that ends in a level face, the next is clear of a rim, and
/// the third of a sharp ridge, whose half has to be left [`RIDGE`] above it. Farther ones are twice
/// as far each
const BESIDE_END: [f64; 3] = [SKIN - ONE_LEVEL, RIDGE + 0.01, 0.7];

/// A crest that is too thin over less than two layers is a rim and no wall. Only air is beyond it, so
/// that it carries nothing
const RIM: f64 = 2.0 * SKIN;

/// So many cuts are made at most. Each is for a place that looks too thin
const MOST_CUTS: usize = 400;

/// Looks for strokes thinner than the best so far at the places that [`Solid::pinches`] names, and keeps
/// the thinnest. Gives whether it could look at all of them
///
/// **What this promises for level cuts.** Take any height and any stroke there that is more than 2
/// percent narrower than the limit. From it a way leads up or down between its walls, never getting
/// wider, to a place where they are closest. When the answer is that all was looked at and nothing
/// is narrow, then that place is
///
/// - the edge of a ridge with only air beyond. All the way from there to the stroke the ridge opens by
///   more than 0.14 mm for each mm of height
/// - or a tip: following the walls up or down, it ends in air, and the other way it is as wide as it has
///   to be before it is `least / 0.14` away, and closes by 0.14 mm or more for each mm in between
/// - or the thin end of a rib on a wall: at every height where it is too thin, it has air at one
///   end and the same wall, as wide as it has to be, at most 1 mm from that. It opens as a tip
///   does, but it can stand on something
/// - or the edge of a blade that is too thin over less than 0.3 mm of height, with only air beyond
/// - or a rim: less than 0.3 mm above or below it there is no material within 45 degrees of its
///   walls, and from there on, at 0.31, 0.7, 1.4, 2.8 mm and so on, less than half of the width is
///   left 0.3 mm farther
/// - or below the first 0.1 mm above the bed, or below the lowest level face over that and not
///   under the limit for the first layer
///
/// Level sheets, floors, lids, roofs and inlays leaning by less than 45 degrees from level are not
/// looked at, however thin
pub(super) fn look(
    piece: &Piece<'_>,
    faces: &[LyingFace],
    least: Least,
    best: &mut Option<Narrow>,
) -> Result<bool, ShapeError> {
    let limit = least.above - ROUNDED;
    let below = best.map_or(limit, |b| b.stroke.size.min(limit));
    let levels: Vec<f64> = level_heights(faces).collect();
    // a first layer can be narrower on purpose, and goes up to the next level. A limit of zero lets
    // all of it pass
    let lies = piece.solid.bounds().low.z < TOUCH;
    let first_top = levels.iter().copied().find(|&l| lies && l > HALF_LAYER);
    let least_at = |height: f64| match first_top {
        Some(top) if height < top => least.above.min(least.on_bed),
        _ => least.above,
    };
    // what is lower only shows below the middle of the first layer, where nothing is cut
    let from = if lies { HALF_LAYER } else { f64::NEG_INFINITY };
    let search = PinchSearch {
        below,
        from,
        beside: &beside_end(piece.solid.bounds().size().z),
        rim: RIM,
    };
    let found = piece.solid.pinches(search)?;
    if std::env::var("RIMDEBUG").is_ok() {
        println!(
            "PINCHES {} whole {} waists {} edges {}",
            found.all.len(),
            found.is_whole,
            found
                .all
                .iter()
                .filter(|p| p.kind == PinchKind::Waist)
                .count(),
            found
                .all
                .iter()
                .filter(|p| p.kind == PinchKind::Edge)
                .count()
        );
    }
    let mut left = MOST_CUTS;
    let mut looked_at: Vec<f64> = Vec::new();
    let mut wholes: Vec<ThinPlace> = Vec::new();
    let mut sheets: HashMap<u64, CachedSheet> = HashMap::new();
    let (mut t_end, mut n_end, mut t_thin, mut n_thin) = (0.0, 0, 0.0, 0);
    for pinch in &found.all {
        if pinch.kind == PinchKind::Floor {
            continue;
        }
        // the best so far may come from a place a little beside its thinnest height
        if best.is_some_and(|b| b.stroke.size <= pinch.width + ROUNDED) {
            break;
        }
        let mut checked_place = false;
        // what goes down to the bed is a foot, and no rim
        let widest = match pinch.extent {
            ThinExtent::Crest(rim) | ThinExtent::Foot(rim)
                if pinch.place.at.z >= from + ONE_LEVEL && is_rim(pinch) =>
            {
                if std::env::var("RIMDEBUG").is_ok() {
                    println!(
                        "RIM {:.5?} {:?} {:.4} high {:.4} at {:.3?}",
                        pinch.extent,
                        pinch.kind,
                        pinch.width,
                        rim[1] - rim[0],
                        pinch.place.at
                    );
                }
                if let Some(height) = between_levels(rim, &levels)
                    && !looked_at.contains(&height)
                {
                    looked_at.push(height);
                    let cut = Cut {
                        plane: Plane::facing(v3(0.0, 0.0, height), Direction::Z)?,
                        least: least_at(height),
                        ends: ends_at(pinch, height, &levels),
                    };
                    cut.narrower_in(piece, best)?;
                }
                continue;
            }
            ThinExtent::Whole(widest) => {
                if wholes.contains(&widest) {
                    continue;
                }
                wholes.push(widest);
                Some(widest)
            }
            _ => {
                if pinch.place.at.z >= HALF_LAYER + ONE_LEVEL && pinch.kind == PinchKind::Tip {
                    continue;
                }
                // when `beside` is non-empty, checking once up front skips all `beside` heights
                // for a wedge tip; otherwise `is_thin_at` checks cheap `continues` first
                if !pinch.beside.is_empty() && pinch.kind == PinchKind::Waist {
                    let now = std::time::Instant::now();
                    let e = is_end(piece, pinch, least)?;
                    t_end += now.elapsed().as_secs_f64() * 1e3;
                    n_end += 1;
                    if e {
                        continue;
                    }
                    checked_place = true;
                }
                None
            }
        };
        let places = iter::once(&pinch.place).chain(&pinch.beside).chain(&widest);
        for (idx, place) in places.enumerate() {
            let height = place.at.z;
            let cut = Cut {
                plane: Plane::facing(v3(0.0, 0.0, height), Direction::Z)?,
                least: least_at(height),
                ends: match widest {
                    Some(_) => None,
                    None => ends_at(pinch, height, &levels),
                },
            };
            let now = std::time::Instant::now();
            let skip_tip = idx == 0 && checked_place && cut.least == least.above;
            let thin = cut.is_thin_at(piece, place, *best, skip_tip);
            t_thin += now.elapsed().as_secs_f64() * 1e3;
            n_thin += 1;
            if !thin {
                continue;
            }
            if left == 0 {
                return Ok(false);
            }
            left -= 1;
            let now = std::time::Instant::now();
            let told = cut.narrow_at(piece, place, *best, &mut sheets)?;
            if std::env::var("RIMDEBUG").is_ok() {
                println!(
                    "CUT {:?} {:.4} reach {:.3?} at {:?} found {:.4} {:?}",
                    pinch.kind,
                    place.width,
                    pinch.reach,
                    place,
                    told.map_or(0.0, |b| b.stroke.size),
                    now.elapsed()
                );
            }
            if let Some(narrow) = told {
                *best = Some(narrow);
                break;
            }
        }
    }
    if std::env::var("RIMDEBUG").is_ok() {
        println!("ASK end {t_end:.1} in {n_end} thin {t_thin:.1} in {n_thin}");
    }
    Ok(found.is_whole)
}

/// So far from the thinnest height of a wall it is looked at again, up to `most`
fn beside_end(most: f64) -> Vec<f64> {
    let farther = iter::successors(Some(2.0 * BESIDE_END[2]), |far| Some(2.0 * far));
    let all = BESIDE_END.into_iter().chain(farther);
    all.take_while(|&far| far < most).collect()
}

/// Whether thin material that is less high than [`RIM`] is no wall. The edge of a blade has to be lower,
/// and what lies on something with a thin foot has to be wide enough one layer above it
fn is_rim(pinch: &Pinch) -> bool {
    match (pinch.extent, pinch.kind) {
        (ThinExtent::Crest([low, high]), PinchKind::Edge) => high - low < RIDGE,
        (ThinExtent::Crest(_), _) => true,
        (ThinExtent::Foot([low, high]), _) => high - low < SKIN,
        (ThinExtent::Wall | ThinExtent::Whole(_), _) => false,
    }
}

/// The middle between the two levels around a rim, if they are so close that nothing else looks between
/// them. The strokes of raised letters can be a rim, as their sides lean
fn between_levels([low, high]: [f64; 2], levels: &[f64]) -> Option<f64> {
    let next = levels.partition_point(|&l| l < high - ONE_LEVEL);
    let under = levels.partition_point(|&l| l <= low + ONE_LEVEL);
    let (from, to) = (levels.get(under.checked_sub(1)?)?, levels.get(next)?);
    (to - from > ONE_LEVEL && to - from < 2.0 * SKIN + ONE_LEVEL).then_some(0.5 * (from + to))
}

/// Whether a thin place is only the end of something that is wide enough. One that points down onto the
/// bed is a foot and no end
fn is_end(piece: &Piece<'_>, pinch: &Pinch, least: Least) -> Result<bool, ShapeError> {
    if pinch.place.at.z < HALF_LAYER + ONE_LEVEL {
        return Ok(false);
    }
    Ok(match pinch.kind {
        PinchKind::Tip | PinchKind::Floor => true,
        // the edge of a blade that is too thin over less than `RIDGE` is a rim
        PinchKind::Edge => false,
        PinchKind::Waist => {
            let plane = Plane::facing(v3(0.0, 0.0, pinch.place.at.z), Direction::Z)?;
            tip::is_end(
                piece.probe(),
                plane,
                stroke_of(plane, &pinch.place),
                least.above,
            )
        }
        PinchKind::Upright => false,
    })
}

fn stroke_of(plane: Plane, place: &ThinPlace) -> WidthAt {
    WidthAt {
        width: place.width,
        at: plane.to_local(place.at),
    }
}

/// How far the walls have to go on. Next to a level they do so beyond it, as onto the plate that
/// they stand on
fn ends_at(pinch: &Pinch, height: f64, levels: &[f64]) -> Option<CutEnds> {
    if pinch.kind == PinchKind::Upright {
        return None;
    }
    let next = levels.partition_point(|&l| l < height);
    let below = next
        .checked_sub(1)
        .map_or(f64::INFINITY, |i| height - levels[i]);
    let above = levels.get(next).map_or(f64::INFINITY, |l| l - height);
    let step = |room: f64| {
        if below.min(above) < SKIN - ONE_LEVEL {
            RIDGE
        } else {
            RIDGE.min(room - ONE_LEVEL)
        }
    };
    let up = v3(0.0, 0.0, 1.0);
    Some(CutEnds {
        below: up * -step(below),
        above: up * step(above),
    })
}

/// A cached section at one height, with the height shift if nudged clear of touching outlines
struct CachedSheet {
    plane: Plane,
    sheet: Option<Sheet>,
    shift: f64,
}

const MOST_CACHED_SHEETS: usize = 64;

impl Cut {
    /// Whether a thin place at its height is a wall, and thinner than the best so far
    fn is_thin_at(
        &self,
        piece: &Piece<'_>,
        place: &ThinPlace,
        best: Option<Narrow>,
        skip_tip: bool,
    ) -> bool {
        if place.width >= self.below(best) {
            return false;
        }
        let stroke = stroke_of(self.plane, place);
        if skip_tip {
            self.continues(piece.probe(), stroke)
        } else {
            self.shows(piece.probe(), stroke)
        }
    }

    /// The same place as the cut shows it, if that finds a stroke there
    ///
    /// Outlines can touch at that exact height, which gives no drawing. Then a cut a hair above or
    /// below it looks around the same place instead
    fn narrow_at(
        &self,
        piece: &Piece<'_>,
        place: &ThinPlace,
        best: Option<Narrow>,
        sheets: &mut HashMap<u64, CachedSheet>,
    ) -> Result<Option<Narrow>, ShapeError> {
        let t0 = std::time::Instant::now();
        let key = self.plane.origin().z.to_bits();
        let fresh;
        let cached = if let Some(hit) = sheets.get(&key) {
            hit
        } else {
            let made = self.load_sheet(piece.solid)?;
            if sheets.len() < MOST_CACHED_SHEETS {
                sheets.entry(key).or_insert(made)
            } else {
                fresh = made;
                &fresh
            }
        };
        let Some(sheet) = &cached.sheet else {
            return Ok(None);
        };
        let cut = Self {
            plane: cached.plane,
            ..*self
        };
        let shift = cached.shift;
        let to_cut = |p: V2| cut.plane.to_local(v3(p.x, p.y, cut.plane.origin().z));
        let t1 = std::time::Instant::now();
        let drawing = sheet.drawing();
        let below = cut.below(best);
        let found = match place.ends {
            ThinEnds::Between(sides) if shift == 0.0 => drawing.stroke_between(
                sides.map(|side| side.map(to_cut)),
                below,
                |stroke| cut.shows(piece.probe(), stroke),
                Tolerance::default(),
            ),
            ThinEnds::Between(_) => {
                let middle = to_cut(v2(place.at.x, place.at.y));
                let reach = 0.05 + place.width + shift;
                let holds = |stroke: WidthAt| {
                    middle.distance_to(stroke.at) <= reach && cut.shows(piece.probe(), stroke)
                };
                drawing.stroke_where(below, holds, Tolerance::default())
            }
            ThinEnds::Around(reach) => {
                let middle = to_cut(v2(place.at.x, place.at.y));
                let holds = |stroke: WidthAt| {
                    middle.distance_to(stroke.at) <= reach && cut.shows(piece.probe(), stroke)
                };
                drawing.stroke_where(below, holds, Tolerance::default())
            }
        }?;
        if std::env::var("RIMDEBUG").is_ok() {
            println!(
                "SECTION {:.2} STROKE {:.2}",
                (t1 - t0).as_secs_f64() * 1e3,
                t1.elapsed().as_secs_f64() * 1e3
            );
        }
        Ok(found.map(|stroke| cut.narrow(piece, stroke)))
    }

    fn load_sheet(&self, solid: &bloodcad_kernel::Solid) -> Result<CachedSheet, ShapeError> {
        let cause = match solid.section(self.plane) {
            Ok(sheet) => {
                return Ok(CachedSheet {
                    plane: self.plane,
                    sheet,
                    shift: 0.0,
                });
            }
            Err(e) if e.is_over_budget() => return Err(e),
            Err(cause) => cause,
        };
        let normal = self.plane.normal();
        for aside in [1e-4, -1e-4, 1e-3, -1e-3, ASIDE, -ASIDE] {
            let plane = Plane::facing(self.plane.origin() + normal.vector() * aside, normal)?;
            match solid.section(plane) {
                Ok(Some(sheet)) => {
                    return Ok(CachedSheet {
                        plane,
                        sheet: Some(sheet),
                        shift: aside.abs(),
                    });
                }
                Ok(None) => {}
                Err(e) if e.is_over_budget() => return Err(e),
                Err(_) => {}
            }
        }
        Err(cause)
    }
}
