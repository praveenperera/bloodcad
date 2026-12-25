//! Plates whose sizes turn like dials, so the part with the new size can also be built from scratch

use bloodcad_kernel::{
    Affine, Bounds, BoxPosition, ChamferSize, Direction, DrillHead, DrillOptions, FaceReach,
    FeatureFinder, FeatureKind, RoundOptions, Solid, Tolerance, V3, block, cylinder, v3,
};

use super::{Findings, Source, Tried, other_features, round_box};
use crate::dice::Dice;

/// The facets of `Tolerance::STANDARD` lie this far inside a round wall at most, in mm
const CHORD: f64 = 0.01;

/// A plate with holes, a pocket and a boss, at places and of sizes that change one at a time
#[derive(Clone, Copy, Debug)]
struct Dial {
    high: f64,
    x: f64,
    hole: f64,
    boss: f64,
    tall: f64,
    pocket: f64,
    deep: f64,
    soft: Option<Soft>,
}

/// The rounds and chamfers of a plate
#[derive(Clone, Copy, Debug)]
struct Soft {
    corner: f64,
    mouth: f64,
    inner: f64,
    foot: f64,
    lid: f64,
}

/// A plate with one size turned, and the same plate built with it
pub(super) struct Turned {
    pub(super) tried: Tried,
    /// None when no plate has the new size
    want: Option<Solid>,
    /// The exact box around a boss that got another radius, and how far its facets may stay inside
    boss: Option<(Bounds, f64)>,
    is_soft_file: bool,
}

fn cube(size: [f64; 3], at: [f64; 3]) -> Option<Solid> {
    let [size, at] = [size, at].map(|[x, y, z]| v3(x, y, z));
    block(size, BoxPosition::Corner(at)).ok()
}

fn rounded(s: &Solid, places: &[V3], radius: f64) -> Option<Solid> {
    let edges = s.edges_at(places).ok()?;
    s.fillet(&edges, radius, Tolerance::STANDARD).ok()
}

impl Dial {
    fn made(self) -> Option<Solid> {
        let h = self.high;
        let mut s = cube([80.0, 40.0, h], [0.0; 3])?;
        if let Some(soft) = self.soft {
            let corners = [(0.0, 0.0), (80.0, 0.0), (0.0, 40.0), (80.0, 40.0)];
            s = rounded(&s, &corners.map(|(x, y)| v3(x, y, 1.0)), soft.corner)?;
        }
        let down = Direction::Z.reversed();
        s = s
            .drill(&DrillOptions::through(v3(self.x, 10.0, h), down, self.hole))
            .ok()?;
        if let Some(soft) = self.soft {
            s = rounded(&s, &[v3(self.x, 10.0 + self.hole, h)], soft.mouth)?;
        }
        let sunk = DrillOptions {
            head: DrillHead::Countersink {
                radius: 3.4,
                degrees: 90.0,
            },
            ..DrillOptions::through(v3(25.0, 10.0, h), down, 1.7)
        };
        s = s.drill(&sunk).ok()?;
        let mut hollow = cube([12.0, self.pocket, self.deep], [40.0, 4.0, h - self.deep])?;
        if let Some(soft) = self.soft {
            let y = 4.0 + self.pocket;
            let corners = [(40.0, 4.0), (52.0, 4.0), (40.0, y), (52.0, y)];
            let places = corners.map(|(x, y)| v3(x, y, h - 0.5 * self.deep));
            hollow = rounded(&hollow, &places, soft.inner)?;
        }
        s = s.cut(&hollow).ok()?;
        let at = RoundOptions {
            at: v3(65.0, 25.0, h),
            ..RoundOptions::default()
        };
        s = s.union(&cylinder(self.boss, self.tall, at).ok()?).ok()?;
        if let Some(soft) = self.soft {
            let side = 65.0 + self.boss;
            s = rounded(&s, &[v3(side, 25.0, h)], soft.foot)?;
            let lid = s.edges_at(&[v3(side, 25.0, h + self.tall)]).ok()?;
            s = s.chamfer(&lid, ChamferSize::Even(soft.lid), None).ok()?;
        }
        Some(s)
    }
}

/// The exact box around the wall and the top of the boss, and how far inside its facets may lie
///
/// A wall that gets wider keeps its facets, so they lie farther from it in the same measure
fn wide_boss(old: Dial, new: Dial, place: Affine) -> (Bounds, f64) {
    let lid = new.soft.map_or(0.0, |s| s.lid);
    let top = new.high + new.tall - lid;
    let ends = [new.high, top].map(|z| place.point(v3(65.0, 25.0, z)));
    let axis = place.vector(v3(0.0, 0.0, 1.0));
    let sag = CHORD * (new.boss / old.boss).max(1.0);
    // the ring around the top reaches out where the boss lies on its side
    let ring = place.point(v3(65.0, 25.0, new.high + new.tall));
    let ring = round_box([ring; 2], axis, new.boss - lid);
    (round_box(ends, axis, new.boss).join(ring), sag)
}

fn has_boss_cone(part: &Solid) -> bool {
    part.topology().is_ok_and(|t| {
        let all = t.features();
        let mut kinds = all.iter().map(|f| f.kind());
        kinds.any(|k| matches!(k, FeatureKind::Cone { hollow: false, .. }))
    })
}

/// How far a box reaches out of another one along any axis, in mm
fn past(a: Bounds, b: Bounds) -> f64 {
    let (low, high) = (b.low - a.low, a.high - b.high);
    [low.x, low.y, low.z, high.x, high.y, high.z]
        .into_iter()
        .fold(0.0, f64::max)
}

impl Turned {
    pub(super) fn plain(seed: u64, source: Source) -> Option<Self> {
        Self::of(seed, source, |_| None)
    }

    pub(super) fn soft(seed: u64, source: Source) -> Option<Self> {
        Self::of(seed, source, |d| {
            Some(Soft {
                corner: d.between(1.0, 4.0),
                mouth: d.between(0.2, 0.6),
                inner: d.between(0.8, 2.0),
                foot: d.between(0.4, 1.2),
                lid: d.between(0.3, 1.0),
            })
        })
    }

    fn of(seed: u64, source: Source, soft: impl Fn(&mut Dice) -> Option<Soft>) -> Option<Self> {
        let mut d = Dice::new(seed);
        let old = Dial {
            high: d.between(6.0, 12.0),
            x: d.between(6.0, 9.0),
            hole: d.between(1.0, 3.0),
            boss: d.between(3.0, 6.0),
            tall: d.between(3.0, 9.0),
            pocket: d.between(5.0, 9.0),
            deep: d.between(1.0, 4.0),
            soft: soft(&mut d),
        };
        let place = d.place(90.0);
        let by = d.between(-0.9, 3.0);
        let kind = d.pick(7);
        let mut new = match kind {
            0 => Dial {
                hole: old.hole + by / 2.0,
                ..old
            },
            1 => Dial {
                x: old.x + by,
                ..old
            },
            2 => Dial {
                boss: old.boss + by / 2.0,
                ..old
            },
            3 => Dial {
                tall: old.tall + by,
                ..old
            },
            4 => Dial {
                deep: old.deep + by,
                ..old
            },
            5 => Dial {
                pocket: old.pocket + by,
                ..old
            },
            _ => Dial {
                high: old.high + by,
                tall: old.tall - by,
                deep: old.deep + by,
                ..old
            },
        };
        let laid = |dial: Dial, source: Source| source.hold(dial.made()?.moved(place).ok()?);
        let part = laid(old, source)?;
        // a bevel that is wide for its boss is a cone of its own, and a cone stays where it is
        if let Some(soft) = &mut new.soft
            && has_boss_cone(&part)
        {
            soft.lid += match kind {
                2 => by / 2.0,
                3 => by,
                _ => 0.0,
            };
        }
        // what was joined from halves has to be like what never was in pieces
        let ideal = match source {
            Source::Halves => Source::Built,
            Source::Built | Source::File => source,
        };
        let want = laid(new, ideal);
        let feature = |finder: FeatureFinder, at: V3| {
            let t = part.topology().map_err(|e| e.to_string())?;
            let all = t.features();
            let found = all.nearest(&finder, place.point(at));
            found.cloned().map_err(|e| e.to_string())
        };
        let hole = || feature(FeatureFinder::new().holes(), v3(old.x, 10.0, old.high));
        let boss = || feature(FeatureFinder::new().bosses(), v3(65.0, 25.0, old.high));
        let push = |at: V3, by: f64| {
            let face = part.faces_at(&[place.point(at)], FaceReach::Flat);
            let face = face.map_err(|e| e.to_string())?;
            part.push_faces(&face, by).map_err(|e| e.to_string())
        };
        let (h, y) = (old.high, 4.0 + old.pocket);
        let after = match kind {
            0 => hole().and_then(|f| {
                let done = part.resize_feature(&f, 2.0 * new.hole);
                done.map_err(|e| e.to_string())
            }),
            1 => hole().and_then(|f| {
                let done = part.move_feature(&f, place.vector(v3(by, 0.0, 0.0)));
                done.map_err(|e| e.to_string())
            }),
            2 => boss().and_then(|f| {
                let done = part.resize_feature(&f, 2.0 * new.boss);
                done.map_err(|e| e.to_string())
            }),
            3 => push(v3(65.0, 25.0, h + old.tall), by),
            4 => push(v3(46.0, 6.0, h - old.deep), -by),
            5 => push(v3(46.0, y, h - 0.5 * old.deep), -by),
            _ => push(v3(6.0, 30.0, h), by),
        };
        Some(Self {
            tried: Tried {
                what: format!("dial {kind} by {by}"),
                before: part,
                after,
            },
            want,
            boss: (kind == 2).then(|| wide_boss(old, new, place)),
            is_soft_file: old.soft.is_some() && source == Source::File,
        })
    }

    pub(super) fn judged(&self) -> Result<Findings, String> {
        let what = &self.tried.what;
        let made = match &self.tried.after {
            Ok(made) => made,
            Err(why) => return Err(format!("{what}: {why}")),
        };
        let mut v = Findings::default();
        v.check_soundness(what, made);
        let Some(want) = &self.want else {
            v.faults.push(format!("{what}: no plate has this size"));
            return Ok(v);
        };
        let share = made.volume() / want.volume() - 1.0;
        // round walls can have fewer facets than those of a new part
        if share.abs() > 2e-4 {
            v.faults.push(format!("{what}: volume off by {share}"));
        }
        let (is, wanted) = (made.bounds(), want.bounds());
        let off = match self.boss {
            // facets of both walls lie inside the round one, and not at the same places
            Some((boss, sag)) => {
                let exact = wanted.join(boss);
                past(is, exact).max(past(exact, is) - sag)
            }
            None => past(is, wanted).max(past(wanted, is)),
        };
        if off > 2.5e-4 {
            v.faults.push(format!("{what}: box off by {off} mm"));
        }
        // rounds that follow the facets of a file are of no ring that the finder knows
        if !self.is_soft_file
            && let Some(difference) = other_features(made, want)
        {
            v.faults.push(format!("{what}: {difference}"));
        }
        Ok(v)
    }
}
