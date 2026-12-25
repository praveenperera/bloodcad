//! Drives that turn: the shapes of their teeth, and their whole way without an overlap
//!
//! The judge of finished files proves the ways. It shares no code with the kernel

use std::f64::consts::{FRAC_PI_2, PI};

use feruscad_check::{Judged, Limits, Model, NamedMesh, Point, overlapping, read_bytes};
use feruscad_kernel::trig::{acos, asin, atan, atan2, cos, hypot, sin, tan};
use feruscad_kernel::{
    Axis, BevelSpec, Direction, FileMesh, GearDrive, ORIGIN, PartMove, Placement, PlanetaryGear,
    RackSpec, Solid, ToothPlane, V3, placement_at, v2,
};

use super::chord_for;
use super::cut::Cut;
use super::drives::{
    RackCase, RackMade, StepCase, bevel_case, make_bevel, make_set, make_train, make_worm,
    set_case, worm_case,
};
use super::judge::{Flanks, judge_flanks};
use super::truth::{Truth, lean_of};
use crate::mechanisms::MechanismVerdict;

/// Rounding of the kernel, in mm
const EXACT: f64 = 1e-7;

fn refused<E: std::fmt::Debug>(e: &E) -> MechanismVerdict {
    MechanismVerdict {
        refused: Some(format!("{e:?}")),
        ..MechanismVerdict::default()
    }
}

/// Solids by their names, where they are when a movement starts
#[derive(Clone)]
pub(in super::super) struct Placed(Vec<(String, Vec<[Point; 3]>)>);

/// Into how many pieces a way is split that is too long to be proven at once
const PIECES: u32 = 24;

/// At how many steps along a way a gap is measured where a proof of it takes too long
const PLACES: u32 = 100;

impl Placed {
    pub(in super::super) fn of(parts: &[(&str, &Solid)]) -> Self {
        let corners = |s: &Solid| {
            s.places()
                .map(|t| t.map(|p| Point::new(p.x, p.y, p.z)))
                .collect()
        };
        Self(
            parts
                .iter()
                .map(|(name, s)| ((*name).to_owned(), corners(s)))
                .collect(),
        )
    }

    /// Whether every line of facts holds. What the judge cannot tell counts as wrong too
    pub(in super::super) fn hold(self, v: &mut MechanismVerdict, facts: &str) {
        let told = self.measure(facts);
        Self::take(v, told);
    }

    pub(in super::super) fn measure(self, facts: &str) -> Result<Judged, String> {
        let model = Model::from_corners(self.0).map_err(|e| format!("{e:?}"))?;
        model.measure(facts).map_err(|e| format!("{e:?}"))
    }

    fn take(v: &mut MechanismVerdict, told: Result<Judged, String>) {
        match told {
            Ok(judged) => v.check(judged.holds(), || judged.told),
            Err(e) => v.check(false, || e),
        }
    }

    /// Whether the parts are this many mm apart at places all along a way. It says nothing about what
    /// is between two of them
    pub(in super::super) fn keep_at_places(self, v: &mut MechanismVerdict, way: &Move, least: f64) {
        const STEP: f64 = 1e-6;
        let places: String = (0..=PLACES)
            .map(|k| {
                // stay inside [0, 1], and the judge refuses a start that is no move
                let at = f64::from(k) / f64::from(PLACES) * (1.0 - STEP);
                let start = match k {
                    0 => String::new(),
                    _ => format!(" when {}", way.written(at)),
                };
                format!("free {} min {least}{start}\n", way.written(STEP))
            })
            .collect();
        self.hold(v, &places);
    }

    /// Whether the parts stay clear of each other on their whole way, by this many mm
    pub(in super::super) fn are_free(self, v: &mut MechanismVerdict, moves: &[&Move], least: f64) {
        let way = |from: f64, share: f64| {
            let all = |share: f64| {
                let all: Vec<_> = moves.iter().map(|m| m.written(share)).collect();
                all.join(", ")
            };
            let keep = if least > 0.0 {
                format!(" min {least}")
            } else {
                String::new()
            };
            let start = if from > 0.0 {
                format!(" when {}", all(from))
            } else {
                String::new()
            };
            format!("free {}{keep}{start}\n", all(share))
        };
        let mut told = self.clone().measure(&way(0.0, 1.0));
        if told.as_ref().is_ok_and(|t| !t.untold.is_empty()) {
            let share = 1.0 / f64::from(PIECES);
            let pieces: String = (0..PIECES)
                .map(|k| way(f64::from(k) * share, share))
                .collect();
            told = self.measure(&pieces);
        }
        Self::take(v, told);
    }
}

/// A straight way, a turn or a screw of one part, as the judge writes it
pub(in super::super) struct Move {
    part: String,
    /// One, or a turn and a slide at the same time
    how: Vec<How>,
}

enum How {
    Slide(V3),
    /// Degrees around an axis by its name, and its two other coordinates
    Turn(f64, &'static str, [f64; 2]),
}

impl Move {
    fn turn_z(part: String, degrees: f64, at: [f64; 2]) -> Self {
        Self {
            part,
            how: vec![How::Turn(degrees, "z", at)],
        }
    }

    /// The move of a drive, or none if its axis leans
    pub(in super::super) fn of(part: &str, moves: &[PartMove], value: f64) -> Option<Self> {
        let how: Option<Vec<_>> = moves.iter().map(|&m| How::of(m, value)).collect();
        Some(Self {
            part: part.into(),
            how: how?,
        })
    }

    /// This share of it
    pub(in super::super) fn written(&self, share: f64) -> String {
        let all = self.how.iter().map(|h| h.written(share));
        let all: Vec<_> = all.collect();
        format!("{} {}", self.part, all.join(" "))
    }
}

impl How {
    fn of(m: PartMove, value: f64) -> Option<Self> {
        let far = m.ratio() * value;
        Some(match m {
            PartMove::Slide { along, .. } => Self::Slide(along.vector() * far),
            PartMove::Turn { around, .. } => {
                let (way, at) = (around.direction.vector(), around.through);
                let ways = [
                    (way.x, "x", [at.y, at.z]),
                    (way.y, "y", [at.x, at.z]),
                    (way.z, "z", [at.x, at.y]),
                ];
                let (w, name, at) = ways.into_iter().find(|(w, ..)| w.abs() > 1.0 - 1e-12)?;
                Self::Turn(far * w.signum(), name, at)
            }
        })
    }

    fn written(&self, share: f64) -> String {
        match *self {
            Self::Slide(by) => {
                let by = by * share;
                format!("slide {} {} {}", by.x, by.y, by.z)
            }
            Self::Turn(degrees, axis, [a, b]) => {
                format!("turn {} around {axis} {a} {b}", degrees * share)
            }
        }
    }
}

/// Whether two parts overlap at one place
fn do_overlap(a: &Solid, b: &Solid) -> Result<bool, String> {
    let read = |s: &Solid, item| {
        let file = FileMesh::new([s]).map_err(|e| format!("{e:?}"))?.to_stl();
        let mut all =
            read_bytes(&file, "part.stl", &Limits::USUAL).map_err(|e| format!("{e:?}"))?;
        let mesh = all.pop().ok_or("an empty file")?;
        Ok::<_, String>(NamedMesh { item, ..mesh })
    };
    Ok(!overlapping(&[read(a, 0)?, read(b, 1)?]).is_empty())
}

/// How many places of a drive are looked at while it turns by one tooth, if its axes lean so that
/// no judge knows its way
const LOOKS: usize = 9;

/// Turns a drive by one tooth
fn judge_way(v: &mut MechanismVerdict, d: &GearDrive) {
    let second = match d.second.moved(d.place.map()) {
        Ok(s) => s,
        Err(e) => return v.check(false, || format!("{e:?}")),
    };
    if let Some(follow) = Move::of("second", &[d.follow], d.tooth) {
        let parts = Placed::of(&[("first", &d.first), ("second", &second)]);
        let drive = Move::turn_z("first".into(), d.tooth, [0.0; 2]);
        return parts.are_free(v, &[&drive, &follow], 0.0);
    }
    for k in 0..LOOKS {
        let value = d.tooth * k as f64 / LOOKS as f64;
        let first = PartMove::Turn {
            around: Axis {
                through: ORIGIN,
                direction: Direction::Z,
            },
            ratio: 1.0,
        };
        let at = |s: &Solid, m| {
            let place = placement_at(&[m], value).map_err(|e| format!("{e:?}"))?;
            s.moved(place.map()).map_err(|e| format!("{e:?}"))
        };
        let clash = at(&d.first, first)
            .and_then(|a| Ok((a, at(&second, d.follow)?)))
            .and_then(|(a, b)| do_overlap(&a, &b));
        v.check(clash == Ok(false), || {
            format!("the teeth overlap after {value} degrees: {clash:?}")
        });
    }
}

/// The least and the most, with how many numbers there were
#[derive(Clone, Copy)]
struct Span {
    least: f64,
    most: f64,
    count: usize,
}

impl Span {
    fn of(all: impl IntoIterator<Item = f64>) -> Self {
        let none = Self {
            least: f64::INFINITY,
            most: f64::NEG_INFINITY,
            count: 0,
        };
        all.into_iter().fold(none, |s, x| Self {
            least: s.least.min(x),
            most: s.most.max(x),
            count: s.count + 1,
        })
    }

    /// Depths of corners inside of a flank
    fn is_within(self, v: &mut MechanismVerdict, what: &str, [low, high]: [f64; 2]) {
        v.check(
            self.count > 0 && self.least >= low && self.most <= high,
            || {
                format!(
                    "{} corners of the {what} are from {} to {} mm inside, and not from {low} to {high}",
                    self.count, self.least, self.most
                )
            },
        );
    }
}

/// How far a corner of a rack is inside of the nearest tooth, square to its flank in a level cut
fn rack_depth(s: &RackSpec, p: V3, thickness: f64) -> f64 {
    let (lean, turns_back) = lean_of(s.lean);
    let (pitch, slope) = {
        let (pitch, slope) = (PI * s.module, tan(s.pressure_angle.to_radians()));
        match s.plane {
            ToothPlane::Normal => (pitch / cos(lean), slope / cos(lean)),
            ToothPlane::Transverse => (pitch, slope),
        }
    };
    let climb = if turns_back && p.z > thickness / 2.0 {
        thickness - p.z
    } else {
        p.z
    };
    let along = (p.y - climb * tan(lean)) / pitch - 0.5;
    let beside = (along - along.round()).abs() * pitch;
    let half = pitch / 4.0 - s.flank_thinning + p.x * slope;
    (half - beside) / hypot(1.0, slope)
}

pub(in super::super) fn judge_rack(seed: u64) -> MechanismVerdict {
    let case = RackCase::new(seed);
    let (rack, drive) = match case.make() {
        RackMade::Refused(e) => return refused(&e),
        RackMade::Alone(rack) | RackMade::Apart(rack, _) => (rack.solid, None),
        RackMade::Drive(d) => (d.second.clone(), Some(d)),
    };
    let mut v = MechanismVerdict::default();
    v.file("rack", &rack);
    let (s, m) = (&case.rack, case.rack.module);
    let bounds = rack.bounds();
    let flanks = rack.points().iter().filter(|p| {
        let is_end = (p.y - bounds.low.y).min(bounds.high.y - p.y) < EXACT;
        !is_end && p.x > -m - EXACT && p.x < m * (1.0 + s.clearance) + EXACT
    });
    let depths = flanks.map(|&p| rack_depth(s, p, case.thickness));
    Span::of(depths).is_within(&mut v, "rack", [-EXACT, EXACT]);
    if let Some(d) = drive {
        judge_way(&mut v, &d);
        judge_rack_play(&mut v, &case, &d);
    }
    v
}

/// Compares the gap between the flanks with what both sizes take off
fn judge_rack_play(v: &mut MechanismVerdict, case: &RackCase, d: &GearDrive) {
    const PLACES: usize = 48;
    let kind = feruscad_kernel::GearKind::External;
    let Ok(geometry) = feruscad_kernel::GearGeometry::new(case.gear, kind) else {
        return;
    };
    let truth = Truth::of(&case.gear, false);
    let gear = Cut::of(&d.first, 0.0).flanks_of(&geometry, false);
    let mut rack = Cut::of(&d.second, 0.0);
    rack.edges
        .retain(|[a, b]| (a.x - b.x).abs() > EXACT && a.x.max(b.x) < d.second.bounds().high.x);
    let at = d.place.map().origin;
    let step = 2.0 * PI / case.gear.teeth as f64;
    let least = (0..PLACES)
        .map(|k| {
            let turn = step * k as f64 / PLACES as f64;
            let near = 2.0 * case.gear.module;
            let slid = rack
                .moved(0.0, v2(at.x, at.y + turn * truth.pitch))
                .near(|p| p.len() < truth.tip + near);
            let turned = gear
                .moved(turn, v2(0.0, 0.0))
                .near(|p| p.x > truth.root - near);
            turned.gap_to(&slid).unwrap_or(0.0)
        })
        .fold(f64::INFINITY, f64::min);
    let play = (case.gear.flank_thinning + case.rack.flank_thinning) * cos(truth.angle);
    v.check(least > play - EXACT, || {
        format!("flanks {least} mm apart instead of {play} mm")
    });
    if d.contact >= 1.0 {
        let chord = chord_for(case.gear.module);
        v.check(least < play + 2.0 * chord, || {
            format!("the teeth do not come closer than {least} mm, and should to {play} mm")
        });
    }
}

/// The turn of an involute on a sphere, from the base cone on
fn ball_inv(base: f64, to: f64) -> f64 {
    acos((cos(to) / cos(base)).min(1.0)) / sin(base) - acos((tan(base) / tan(to)).min(1.0))
}

/// Compares the teeth of one bevel gear with involutes on spheres around the tip of its cone
fn judge_cone(
    v: &mut MechanismVerdict,
    s: &BevelSpec,
    (gear, apex): (&Solid, f64),
    is_first: bool,
) {
    let (z, other) = if is_first {
        (s.teeth as f64, s.mate_teeth as f64)
    } else {
        (s.mate_teeth as f64, s.teeth as f64)
    };
    let x = if is_first { s.shift } else { -s.shift };
    let (shaft, alpha) = (s.shaft_angle.to_radians(), s.pressure_angle.to_radians());
    let pitch = atan2(sin(shaft), other / z + cos(shaft));
    let base = asin(sin(pitch) * cos(alpha));
    let reach = z * s.module / 2.0 / sin(pitch);
    let (tip, root) = (
        pitch + s.module * (1.0 + x) / reach,
        pitch - s.module * (1.0 + s.clearance - x) / reach,
    );
    let half = (FRAC_PI_2 + 2.0 * x * tan(alpha)) / z - 2.0 * s.flank_thinning / (z * s.module);
    let chord = chord_for(s.module);
    let depths = |from: f64| {
        gear.points().iter().filter_map(move |p| {
            let (out, down) = (hypot(p.x, p.y), apex - p.z);
            let cone = atan2(out, down);
            (cone > from + 1e-9 && cone < tip - 2.0 * chord / reach).then(|| {
                let step = 2.0 * PI / z;
                let around = atan2(p.y, p.x) / step;
                let beside = (around - around.round()).abs() * step;
                out * (half + ball_inv(base, pitch) - ball_inv(base, cone) - beside)
            })
        })
    };
    let name = if is_first {
        "first gear"
    } else {
        "second gear"
    };
    // the corners of the other gear may cut away more of a foot, and never leave more
    let all = Span::of(depths(base.max(root)));
    all.is_within(v, name, [-chord - EXACT, f64::INFINITY]);
    let above = format!("{name} above its pitch cone");
    Span::of(depths(pitch)).is_within(v, &above, [-chord - EXACT, chord + EXACT]);
}

pub(in super::super) fn judge_bevel(seed: u64) -> MechanismVerdict {
    let spec = bevel_case(seed);
    let g = match make_bevel(seed) {
        Ok(g) => g,
        Err(e) => return refused(&e),
    };
    let mut v = MechanismVerdict::default();
    let d = &g.drive;
    v.file("first", &d.first);
    v.file("second", &d.second);
    judge_cone(&mut v, &spec, (&d.first, g.apex[0]), true);
    judge_cone(&mut v, &spec, (&d.second, g.apex[1]), false);
    judge_way(&mut v, d);
    v
}

pub(in super::super) fn judge_worm(seed: u64) -> MechanismVerdict {
    let spec = worm_case(seed);
    let w = match make_worm(seed) {
        Ok(w) => w,
        Err(e) => return refused(&e),
    };
    let mut v = MechanismVerdict::default();
    let d = &w.drive;
    let chord = chord_for(spec.module);
    v.file("wheel", &d.first);
    v.file("worm", &d.second);
    judge_flanks(
        &mut v,
        &Flanks {
            solid: &d.first,
            geometry: &w.wheel,
            thickness: spec.wheel_thickness,
            wall: spec.wheel_bore.map(|b| b / 2.0),
            chord,
        },
    );
    let (truth, lead) = Truth::of_worm(&spec);
    v.check((w.lead - lead).abs() < EXACT, || "another lead".into());
    let depths = d.second.points().iter().filter_map(|&p| {
        let r = hypot(p.x, p.y);
        let is_flank = r > truth.root + chord + EXACT && r < truth.tip - chord - EXACT;
        // along the worm, where a thread is as thick as its size says
        is_flank.then(|| truth.depth(p, f64::INFINITY) / truth.base * lead / (2.0 * PI))
    });
    Span::of(depths).is_within(&mut v, "worm", [-EXACT, 3.0 * chord]);
    judge_way(&mut v, d);
    v
}

/// The three kinds of gears of a train against their involutes
fn judge_teeth(v: &mut MechanismVerdict, t: &PlanetaryGear, walls: [Option<f64>; 3]) {
    let named = [("sun", &t.sun), ("planet", &t.planet), ("ring", &t.ring)];
    for ((name, gear), wall) in named.into_iter().zip(walls) {
        v.file(name, &gear.solid);
        judge_flanks(
            v,
            &Flanks {
                solid: &gear.solid,
                geometry: &gear.geometry,
                thickness: gear.solid.bounds().high.z,
                wall,
                chord: chord_for(gear.geometry.spec().module),
            },
        );
    }
}

/// All gears of a train on their way over one tooth of the sun, with the carrier at rest
fn judge_planets(v: &mut MechanismVerdict, t: &PlanetaryGear, least: f64) {
    let mut parts = Vec::new();
    let mut add = |name: String, s: &Solid, place: Placement| {
        parts.extend(s.moved(place.map()).ok().map(|s| (name, s)));
    };
    let teeth = |g: &feruscad_kernel::Gear| g.geometry.spec().teeth as f64;
    let back = |g| -360.0 / teeth(g);
    let sun = "sun".to_owned();
    let drive = Move::turn_z(sun.clone(), -back(&t.sun), [0.0; 2]);
    add(sun, &t.sun.solid, Placement::default());
    let mut planets: Vec<Move> = Vec::new();
    for (i, p) in t.layout.planet_placements().iter().enumerate() {
        let name = format!("planet{i}");
        let at = [p.center.x, p.center.y];
        planets.push(Move::turn_z(name.clone(), back(&t.planet), at));
        add(name, &t.planet.solid, p.placement);
    }
    let ring = "ring".to_owned();
    let follow = Move::turn_z(ring.clone(), back(&t.ring), [0.0; 2]);
    add(ring, &t.ring.solid, t.ring_placement);
    let all = Placed::of(
        &parts
            .iter()
            .map(|(n, s)| (n.as_str(), s))
            .collect::<Vec<_>>(),
    );
    all.clone().hold(v, &format!("gap all min {least}"));
    // every planet goes the same way as the first one, only earlier or later in the same tooth, so
    // one of them tells about all
    let second = planets.swap_remove(1);
    let first = planets.swap_remove(0);
    let only = |names: &[&str]| {
        let is_in = |(n, _): &&(String, _)| names.contains(&n.as_str());
        Placed(all.0.iter().filter(is_in).cloned().collect())
    };
    only(&["planet0", "planet1"]).are_free(v, &[&first, &second], least);
    let beside = only(&["sun", "planet0", "ring"]);
    beside.are_free(v, &[&drive, &first, &follow], least);
}

pub(in super::super) fn judge_train(seed: u64) -> MechanismVerdict {
    let asked = super::drives::train_case(seed);
    let t = match make_train(seed) {
        Ok(t) => t,
        Err(e) => return refused(&e),
    };
    let mut v = MechanismVerdict::default();
    let m = asked.train.module;
    let ring = t.ring.geometry.pitch_radius() + 2.0 * m;
    let half = |bore: Option<f64>| bore.map(|b| b / 2.0);
    let walls = [half(asked.sun_bore), half(asked.planet_bore), Some(ring)];
    judge_teeth(&mut v, &t, walls);
    judge_planets(&mut v, &t, 0.0);
    v
}

pub(in super::super) fn judge_set(seed: u64) -> MechanismVerdict {
    let asked = set_case(seed);
    let s = match make_set(seed) {
        Ok(s) => s,
        Err(e) => return refused(&e),
    };
    let mut v = MechanismVerdict::default();
    let m = asked.train.module;
    let ring = s.train.ring.geometry.pitch_radius() + 2.0 * m;
    judge_teeth(&mut v, &s.train, [None, None, Some(ring)]);
    judge_planets(&mut v, &s.train, asked.gap);
    v
}

/// How many places of a step drive are looked at over a turn of its crank. The wheel follows
/// unevenly, so no judge knows its way
const STEP_LOOKS: usize = 40;

/// How many turns of a wheel at rest up to half a step are looked at
const HOLD_LOOKS: u32 = 12;

pub(in super::super) fn judge_steps(seed: u64) -> MechanismVerdict {
    let case = StepCase::new(seed);
    let g = match case.make() {
        Ok(g) => g,
        Err(e) => return refused(&e),
    };
    let mut v = MechanismVerdict::default();
    v.file("crank", &g.crank);
    v.file("wheel", &g.wheel);
    let turned = |s: &Solid, degrees: f64| {
        s.moved(feruscad_kernel::Affine::turn_z(degrees))
            .map_err(|e| format!("{e:?}"))
    };
    let step = 360.0 / case.spec.steps as f64;
    let share = sin(PI / case.spec.steps as f64);
    let clash = |crank: f64, wheel: f64| {
        let crank = turned(&g.crank, crank)?;
        let wheel = turned(&g.wheel, wheel)?
            .moved(g.place.map())
            .map_err(|e| format!("{e:?}"))?;
        do_overlap(&crank, &wheel)
    };
    for k in 0..STEP_LOOKS {
        let crank = 360.0 * k as f64 / STEP_LOOKS as f64;
        // the pin starts away from the wheel, and is in a slot while the slot can point at it
        let ahead = (crank - 180.0).to_radians();
        let truth = if (crank - 180.0).abs() < 90.0 - step / 2.0 {
            let seen = atan(share * sin(ahead) / (1.0 - share * cos(ahead)));
            -(step / 2.0 + seen.to_degrees())
        } else if crank < 180.0 {
            0.0
        } else {
            -step
        };
        let told = g.wheel_turn(crank);
        v.check((told - truth).abs() < 1e-9, || {
            format!("the wheel has turned {told} degrees instead of {truth}")
        });
        let found = clash(crank, told);
        v.check(found == Ok(false), || {
            format!("crank and wheel overlap after {crank} degrees: {found:?}")
        });
    }
    // at rest the disk holds the wheel on both sides
    for way in [-0.5, 0.5] {
        // a narrow disk may fit into a wide slot half a step on, but not on the way there
        let found: Vec<_> = (1..=HOLD_LOOKS)
            .map(|k| clash(0.0, way * step * f64::from(k) / f64::from(HOLD_LOOKS)))
            .collect();
        v.check(found.contains(&Ok(true)), || {
            format!("nothing holds the wheel: {found:?}")
        });
    }
    v
}
