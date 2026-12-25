//! What must hold for solids from free surfaces: they keep to the places that the surface was made
//! from, and have the shells and holes that such a surface gives

use feruscad_kernel::{
    END_FACE, FaceNumber, FreePatch, FreeSurface, FreeformError, FreeformErrorKind, LineEnds,
    LoftEnd, START_FACE, ShapeErrorKind, Solid, SurfaceSpot, SurfaceSweepError, V3, WallSide,
    trig::sin_cos_degrees, v3,
};

use super::{FREE_CHORD, Free, GridPlan, LoftPlan, PatchPlan, Plan, Pull, Skin, SweepPlan, Wall};
use crate::dice::Dice;
use crate::judge::{Filed, in_file, surrounds};

/// How far a place of the surface may lie from the solid, in mm. Facets leave it by [`FREE_CHORD`],
/// and a curve inside of a facet by a little more
const HOLD: f64 = 1.5 * FREE_CHORD;
/// How many places of a surface are compared with its solids
const LOOKS: usize = 12;
/// How far rounding may put a spot off
const ROUNDING: f64 = 1e-6;
/// How far a sweep may put a spot off, in mm. Between its rows it leaves the outline by a little
const SWEEP_HOLD: f64 = 0.01;

/// What the judge says about the solids of a seed
#[derive(Clone, Debug, Default)]
pub struct FreeVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// Whether the random numbers gave no outline
    pub is_unbuilt: bool,
    /// How many solids came out
    pub solids: usize,
    /// How many were refused for a reason that can be true of such a shape
    pub refused: usize,
    /// How many places of the surface have no clear side
    pub unclear: usize,
    /// How many solids are too thin for a file, where the outline of a sweep turns nearly at once
    pub no_file: usize,
    /// Whether that is so here
    can_spin: bool,
    /// How many places were compared
    pub samples: usize,
}

/// What a surface is, however it is bent
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// One border, like a sheet or a cap
    Disc,
    /// Two borders
    Tube,
    /// None, like a ball
    Ball,
    /// None, like a doughnut
    Torus,
}

/// How many surfaces a solid has, and its corners less its edges plus its triangles
type Count = (usize, i64);

impl Form {
    fn of(plan: &Plan) -> Self {
        match plan {
            Plan::Patch(_) => Self::Disc,
            Plan::Loft(plan) => match [plan.options.start, plan.options.end].map(is_tip) {
                [true, true] => Self::Ball,
                [false, false] => Self::Tube,
                _ => Self::Disc,
            },
            Plan::Sweep(plan) if plan.path.is_closed() => Self::Torus,
            Plan::Sweep(_) => Self::Tube,
            Plan::Grid(plan) => match (plan.ends.rows, plan.ends.columns) {
                (LineEnds::Ring, LineEnds::Ring) => Self::Torus,
                (LineEnds::Open, LineEnds::Open) => Self::Disc,
                _ if plan.has_tip() => Self::Disc,
                _ => Self::Tube,
            },
        }
    }

    /// The count of a wall along it
    fn wall(self) -> Count {
        match self {
            Self::Disc => (1, 2),
            Self::Tube => (1, 0),
            Self::Ball => (2, 4),
            Self::Torus => (2, 0),
        }
    }

    /// The count of the solid inside
    fn filled(self) -> Count {
        match self {
            Self::Disc | Self::Tube | Self::Ball => (1, 2),
            Self::Torus => (1, 0),
        }
    }

    /// The count of a block under it
    fn block(self) -> Option<Count> {
        match self {
            Self::Disc => Some((1, 2)),
            Self::Tube => Some((1, 0)),
            // the far side of it always hangs over
            Self::Ball | Self::Torus => None,
        }
    }
}

/// What makes a refusal right
#[derive(Clone, Copy)]
struct Odds {
    /// How thick the wall is
    thickness: f64,
    /// Whether an outline has sharp corners
    has_corners: bool,
    /// Whether an inner path joint can crease the skin
    may_crease_at_joint: bool,
    /// Whether an outline reaches to the middle of a bend of its path or past it, so that its skin folds
    /// over
    is_folded: bool,
    /// Whether the whole surface lies in one plane
    is_flat: bool,
    /// How far a surface may swing past its outlines, in mm
    bulge: f64,
}

impl Odds {
    fn none(wall: Wall) -> Self {
        Self {
            thickness: wall.thickness,
            has_corners: false,
            may_crease_at_joint: false,
            is_folded: false,
            is_flat: false,
            bulge: 0.1,
        }
    }
}

fn is_flat(spots: &[SurfaceSpot]) -> bool {
    spots.iter().all(|s| {
        let front = spots[0].front.vector();
        front.dot(s.front.vector()) > 1.0 - 1e-12 && front.dot(s.at - spots[0].at).abs() < ROUNDING
    })
}

fn is_tip(end: LoftEnd) -> bool {
    matches!(end, LoftEnd::Point(_) | LoftEnd::Round(_))
}

/// Makes the solids of a seed and judges them
pub fn free_judge(family: Free, seed: u64) -> FreeVerdict {
    let mut v = FreeVerdict::default();
    let mut d = Dice::new(seed);
    let Ok(plan) = family.plan(&mut d) else {
        v.is_unbuilt = true;
        return v;
    };
    let wall = Wall::new(family, &mut d);
    let skin = match plan.skin() {
        Ok(skin) => skin,
        Err(e) => {
            v.refuse_plan(&plan, e, Odds::none(wall));
            return v;
        }
    };
    v.can_spin = matches!(&plan, Plan::Sweep(plan) if plan.can_spin());
    let mut d = Dice::new(seed ^ 0x5eed);
    v.keeps_to(&plan, &skin, &mut d);
    let held = plan.places(&mut d);
    let spots = v.spots(&plan, &skin, &mut d);
    let form = Form::of(&plan);
    let has_corners = match &plan {
        Plan::Loft(plan) => plan.slices.iter().any(|s| s.has_corners),
        Plan::Sweep(plan) => plan.has_corners(),
        Plan::Grid(_) | Plan::Patch(_) => false,
    };
    let odds = Odds {
        has_corners,
        may_crease_at_joint: matches!(&plan, Plan::Sweep(plan) if plan.may_crease_at_joint()),
        is_folded: matches!(&plan, Plan::Sweep(plan) if plan.bends_too_tightly()),
        is_flat: is_flat(&spots),
        ..Odds::none(wall)
    };
    match skin.wall(wall) {
        Ok(s) => {
            v.take("wall", &s, Some(form.wall()));
            let bare = match wall.side {
                WallSide::Front => Some(START_FACE),
                WallSide::Back => Some(END_FACE),
                WallSide::Middle => None,
            };
            if let Some(face) = bare {
                v.holds("wall", &s, face, &held);
            }
            let [backs, fronts]: [Vec<V3>; 2] =
                [0, 1].map(|i| spots.iter().map(|&spot| wall.faces_at(spot)[i]).collect());
            v.holds("back of the wall", &s, START_FACE, &backs);
            v.holds("front of the wall", &s, END_FACE, &fronts);
            for (back, front) in backs.iter().zip(&fronts) {
                v.lies("middle of the wall", &s, (*back + *front) * 0.5, true);
            }
        }
        Err(e) => v.refuse("wall", e, odds),
    }
    match skin.block() {
        Ok(s) => {
            v.take("block", &s, form.block());
            v.holds("block", &s, END_FACE, &held);
            let places: Vec<V3> = spots.iter().map(|spot| spot.at).collect();
            v.holds("block", &s, END_FACE, &places);
            // beside an upright side the facets may lie on either side of the spot
            for spot in spots.iter().filter(|p| p.front.vector().z.abs() >= 0.2) {
                let up = v3(0.0, 0.0, 1.0);
                v.lies("under the block's top", &s, spot.at - up, true);
                v.lies("over the block's top", &s, spot.at + up, false);
            }
        }
        Err(e) => v.refuse("block", e, odds),
    }
    match skin.filled() {
        Ok(s) => {
            v.take("filled", &s, Some(form.filled()));
            v.holds("filled", &s, FaceNumber::wall(0), &held);
            let places: Vec<V3> = spots.iter().map(|spot| spot.at).collect();
            v.holds("filled", &s, FaceNumber::wall(0), &places);
            v.has_volume_of(&plan, &s);
        }
        Err(e) => v.refuse("filled", e, odds),
    }
    v
}

impl Plan {
    /// Places that every surface of this plan has to run through
    fn places(&self, d: &mut Dice) -> Vec<V3> {
        match self {
            // a sweep is compared with its path instead
            Self::Grid(GridPlan { pull: Some(_), .. }) | Self::Sweep(_) => Vec::new(),
            Self::Grid(plan) => plan.points.concat(),
            Self::Patch(plan) => {
                let rim = plan.rim.curves().iter();
                rim.flat_map(|c| (0..7).map(|i| c.at(f64::from(i) / 7.0)))
                    .chain(plan.points.iter().copied())
                    .collect()
            }
            Self::Loft(plan) => {
                let outlines = plan.slices.iter().map(|s| &s.wire);
                let curves = outlines
                    .chain(&plan.options.guides)
                    .flat_map(|w| w.curves());
                curves
                    .flat_map(|c| [(); 2].map(|()| c.at(d.between(0.0, 1.0))))
                    .collect()
            }
        }
    }
}

impl FreeVerdict {
    fn fault(&mut self, text: impl Into<String>) {
        self.faults.push(text.into());
    }

    /// Compares the surface itself with what the plan asks for
    fn keeps_to(&mut self, plan: &Plan, skin: &Skin, d: &mut Dice) {
        match (plan, skin) {
            (Plan::Grid(plan), Skin::Surface(s)) => {
                if let Some(pull) = &plan.pull {
                    self.pulled(plan, pull, s, d);
                }
            }
            (Plan::Patch(plan), Skin::Patch(p)) => self.patched(plan, p, d),
            (Plan::Loft(plan), Skin::Surface(s)) => self.leaves_as_told(plan, s, d),
            (Plan::Sweep(plan), Skin::Surface(s)) => self.follows(plan, s, d),
            _ => self.fault("a surface of another kind"),
        }
    }

    /// Compares spots with the definition of a surface from control points
    fn pulled(&mut self, plan: &GridPlan, pull: &Pull, s: &FreeSurface, d: &mut Dice) {
        for _ in 0..LOOKS {
            let (along, up) = (d.between(0.0, 1.0), d.between(0.0, 1.0));
            // a spot without a side still has a place, but it is not told
            let Ok(spot) = s.spot(along, up) else {
                self.unclear += 1;
                continue;
            };
            self.samples += 1;
            let off = spot.at.distance_to(pull.place(plan, along, up));
            if off > ROUNDING {
                self.fault(format!("off its control points by {off}"));
            }
        }
    }

    /// Compares a patch with its points and with the surface around it
    fn patched(&mut self, plan: &PatchPlan, p: &FreePatch, d: &mut Dice) {
        for &q in &plan.points {
            self.samples += 1;
            match p.spot(q) {
                Ok(spot) if spot.at.distance_to(q) <= ROUNDING => {}
                Ok(spot) => self.fault(format!("misses a point by {}", spot.at.distance_to(q))),
                Err(e) => self.fault(format!("no spot: {e}")),
            }
        }
        let Some(bowl) = plan.bowl else { return };
        let most = if bowl.is_tilted {
            0.01 * bowl.size
        } else {
            0.004
        };
        for _ in 0..20 {
            let (s, k) = sin_cos_degrees(d.between(0.0, 360.0));
            let r = bowl.size * d.between(0.0, 0.95);
            let at = bowl.at(plan.middle.x + r * k, plan.middle.y + r * bowl.flat * s);
            self.samples += 1;
            match p.spot(at) {
                Ok(spot) if spot.at.distance_to(at) <= most => {}
                Ok(spot) => {
                    let off = spot.at.distance_to(at);
                    self.fault(format!("leaves the surface around it by {off}"));
                }
                Err(e) => self.fault(format!("no spot: {e}")),
            }
        }
    }

    /// Whether a loft leaves its first and last outline in the directions of its options
    fn leaves_as_told(&mut self, plan: &LoftPlan, s: &FreeSurface, d: &mut Dice) {
        // close to a guide the surface leaves the outlines as the guide does
        if !plan.options.guides.is_empty() {
            return;
        }
        // a wavy outline is not quite flat to the eye of a spline, and a corner leans to neither
        // side
        let has_corners = plan.slices.iter().any(|s| s.has_corners);
        let most = if has_corners { 0.1 } else { 0.02 };
        let (options, last) = (&plan.options, plan.slices.len() - 1);
        for (up, end, slice) in [(0.0, options.start, 0), (1.0, options.end, last)] {
            let (way, sink) = match end {
                LoftEnd::Leaning(angle) => (plan.slices[slice].onward, -sin_cos_degrees(angle).0),
                LoftEnd::Along(way) => (way.vector(), 0.0),
                LoftEnd::Free | LoftEnd::Point(_) | LoftEnd::Round(_) => continue,
            };
            for _ in 0..8 {
                let Ok(spot) = s.spot(d.between(0.0, 1.0), up) else {
                    self.unclear += 1;
                    continue;
                };
                self.samples += 1;
                let off = (spot.front.vector().dot(way) - sink).abs();
                if off > most {
                    self.fault(format!("leaves the outline at {up} off by {off}"));
                }
            }
        }
    }

    /// Whether every spot of a sweep lies square beside its place on the path, matches the solid
    /// sweep for orientation, size, guides, and stop outlines, and stays as far from the path as
    /// the first outline times any known single-factor growth
    fn follows(&mut self, plan: &SweepPlan, s: &FreeSurface, d: &mut Dice) {
        let solid = plan.solid().ok();
        let is_one_outline =
            plan.stops.len() == 2 && plan.stops[0].profile == plan.stops[1].profile;
        let solid_hold = 4.0 * crate::swept::CHORD + SWEEP_HOLD;
        for _ in 0..2 * LOOKS {
            let (along, up) = (d.between(0.0, 1.0), d.between(0.0, 1.0));
            let (Ok(here), Ok(first)) = (s.spot(along, up), s.spot(along, 0.0)) else {
                self.unclear += 1;
                continue;
            };
            let (Ok(at), Ok(way)) = (plan.path.at(up), plan.path.tangent(up)) else {
                self.fault("a path without a place");
                continue;
            };
            self.samples += 1;
            let arm = here.at - at;
            let off = arm.dot(way.vector()).abs();
            if off > SWEEP_HOLD {
                self.fault(format!(
                    "{off} before or behind its place at {up}, {}",
                    plan.label
                ));
            }
            if is_one_outline
                && let Some(ref part) = solid
                && let Ok(near) = part.nearest(here.at)
            {
                let gap = (near - here.at).len();
                if gap > solid_hold {
                    self.fault(format!("{gap} off the solid sweep at {up}, {}", plan.label));
                }
            }
            let Some(growth) = plan.growth(up) else {
                continue;
            };
            let off = (arm.len() - growth * first.at.distance_to(plan.path.first_place())).abs();
            if off > SWEEP_HOLD {
                self.fault(format!("{off} too near or too far at {up}, {}", plan.label));
            }
        }
        // for changing outlines, verify exact orientation, size, and shape against the solid sweep
        // at every stop (between stops, NURBS loft and polygon sweep interpolate differently)
        if !is_one_outline && let Some(ref part) = solid {
            for stop in &plan.stops {
                for _ in 0..LOOKS {
                    let along = d.between(0.0, 1.0);
                    let Ok(here) = s.spot(along, stop.at) else {
                        self.unclear += 1;
                        continue;
                    };
                    self.samples += 1;
                    if let Ok(near) = part.nearest(here.at) {
                        let gap = (near - here.at).len();
                        if gap > solid_hold {
                            self.fault(format!(
                                "{gap} off the solid sweep at stop {}, {}",
                                stop.at, plan.label
                            ));
                        }
                    }
                }
            }
        }
    }

    /// Whether a solid holds as much as the outline sweeps. Facets take up to their tolerance away
    fn has_volume_of(&mut self, plan: &Plan, s: &Solid) {
        let Plan::Sweep(plan) = plan else { return };
        let Some(volume) = plan.volume else { return };
        self.samples += 1;
        if (s.volume() - volume).abs() > FREE_CHORD * s.area() {
            self.fault(format!(
                "holds {} and not {volume}, {}",
                s.volume(),
                plan.label
            ));
        }
    }

    /// Counts a plan without a surface
    fn refuse_plan(&mut self, plan: &Plan, e: SurfaceSweepError, odds: Odds) {
        match (e, plan) {
            (e, Plan::Sweep(plan)) if plan.explains(e) => self.refused += 1,
            (SurfaceSweepError::Surface(e), Plan::Sweep(plan)) => {
                let bulge = plan.options.bulge;
                self.refuse("surface", e, Odds { bulge, ..odds });
            }
            (SurfaceSweepError::Surface(e), _) => self.refuse("surface", e, odds),
            (SurfaceSweepError::Sweep(e), Plan::Sweep(plan)) => {
                self.fault(format!("surface refused: {e}, {}", plan.label));
            }
            (SurfaceSweepError::Sweep(e), _) => self.fault(format!("surface refused: {e}")),
        }
    }

    /// Random spots of the surface, away from the borders, where the facets of the rim come close
    fn spots(&mut self, plan: &Plan, skin: &Skin, d: &mut Dice) -> Vec<SurfaceSpot> {
        let mut out = Vec::with_capacity(LOOKS);
        for _ in 0..LOOKS {
            let spot = match (plan, skin) {
                (_, Skin::Surface(s)) => s.spot(d.between(0.05, 0.95), d.between(0.05, 0.95)),
                (Plan::Patch(plan), Skin::Patch(p)) => {
                    let (s, k) = sin_cos_degrees(d.between(0.0, 360.0));
                    let r = plan.room * d.between(0.0, 1.0);
                    p.spot(plan.middle + v3(r * k, r * s, 0.0))
                }
                (_, Skin::Patch(p)) => p.spot(V3::default()),
            };
            match spot {
                Ok(spot) => out.push(spot),
                Err(_) => self.unclear += 1,
            }
        }
        out
    }

    /// Whether places lie on a face of a solid
    fn holds(&mut self, name: &str, s: &Solid, face: FaceNumber, places: &[V3]) {
        let own: Vec<[V3; 3]> = s
            .places()
            .zip(s.face_numbers())
            .filter_map(|(t, &f)| (f == face).then_some(t))
            .collect();
        for &p in places {
            self.samples += 1;
            let off = own
                .iter()
                .map(|&t| reach(p, t))
                .fold(f64::INFINITY, f64::min);
            if off > HOLD {
                self.fault(format!("{name} is {off} off"));
            }
        }
    }

    fn lies(&mut self, name: &str, s: &Solid, p: V3, is_inside: bool) {
        self.samples += 1;
        let turns = surrounds(s, p);
        let expected = f64::from(u8::from(is_inside));
        if (turns - expected).abs() > 0.01 {
            self.fault(format!("{name} is surrounded {turns} times"));
        }
    }

    /// Reads the file of a solid with the checker, which shares no code with the kernel
    fn take(&mut self, name: &str, s: &Solid, count: Option<Count>) {
        self.solids += 1;
        match in_file(s) {
            Filed::Sound => {}
            Filed::TouchesItself => self.fault(format!("{name} touches itself")),
            // a turn at once leaves needles, which saving refuses
            Filed::TooThin if self.can_spin => self.no_file += 1,
            Filed::TooThin => self.fault(format!("{name} is too thin for a file")),
            Filed::Wrong(faults) => self.fault(format!("{name}: {faults:?}")),
        }
        let own = (s.shell_count(), s.euler());
        if Some(own) != count {
            self.fault(format!("{name} has {own:?} and not {count:?}"));
        }
    }

    /// Counts a refusal, and complains about one that explains nothing
    fn refuse(&mut self, name: &str, e: FreeformError, odds: Odds) {
        use FreeformErrorKind::{
            Bulges, Creased, Crosses, NotClosed, Overhang, Overlaps, Pinched, Shape, TooThick,
        };
        self.refused += 1;
        let is_reason = match e.kind {
            TooThick { radius } => radius < 1.01 * odds.thickness,
            Bulges { by } => by > odds.bulge,
            Pinched | Crosses | Overhang | Overlaps => true,
            // a box with sharp corners or a creased path joint has no wall of one thickness
            Creased => {
                name == "wall" && (odds.has_corners || odds.is_folded || odds.may_crease_at_joint)
            }
            // there is nothing between a flat patch and its loop
            Shape(ShapeErrorKind::Degenerate) => name == "filled" && odds.is_flat,
            NotClosed => name == "filled",
            _ => false,
        };
        let needs_place = !matches!(e.kind, NotClosed | Shape(_));
        if !is_reason || needs_place && e.place.is_none() {
            self.fault(format!("{name} refused: {e}"));
        }
    }
}

impl GridPlan {
    fn has_tip(&self) -> bool {
        self.points
            .last()
            .is_some_and(|row| row.iter().all(|&p| p.distance_to(row[0]) < ROUNDING))
    }
}

impl Pull {
    /// The surface by its definition: the mean of all points, each weighted by its own weight and
    /// by its basis functions
    fn place(&self, plan: &GridPlan, along: f64, up: f64) -> V3 {
        let [row, column] = [
            Basis::new(plan.points[0].len(), self.along, plan.ends.rows),
            Basis::new(plan.points.len(), self.up, plan.ends.columns),
        ];
        let (rights, ups) = (row.shares(along), column.shares(up));
        let (mut sum, mut total) = (V3::default(), 0.0);
        for (&(r, b), &(c, a)) in ups.iter().flat_map(|u| rights.iter().map(move |a| (u, a))) {
            let weight = a * b * self.weights[r][c];
            sum = sum + plan.points[r][c] * weight;
            total += weight;
        }
        sum * (1.0 / total)
    }
}

/// The basis functions of one direction, with pieces of length 1
struct Basis {
    count: usize,
    degree: usize,
    ends: LineEnds,
}

impl Basis {
    fn new(count: usize, degree: usize, ends: LineEnds) -> Self {
        Self {
            count,
            degree,
            ends,
        }
    }

    fn knot(&self, i: usize) -> f64 {
        match self.ends {
            LineEnds::Open => i.clamp(self.degree, self.count) as f64,
            LineEnds::Ring => i as f64,
        }
    }

    /// The rows of the points that count at a share of the way, and how much
    fn shares(&self, share: f64) -> Vec<(usize, f64)> {
        let (points, pieces) = match self.ends {
            LineEnds::Open => (self.count, self.count - self.degree),
            // the first points count again at the end of the round
            LineEnds::Ring => (self.count + self.degree, self.count),
        };
        let at = self.degree as f64 + share * pieces as f64;
        (0..points)
            .map(|i| (i % self.count, self.value(i, self.degree, at)))
            .collect()
    }

    /// The formula of Cox and de Boor
    fn value(&self, i: usize, degree: usize, at: f64) -> f64 {
        let k = |i| self.knot(i);
        if degree == 0 {
            return f64::from(u8::from(k(i) <= at && at < k(i + 1)));
        }
        let part = |over: f64, under: f64, i: usize| {
            if under > 0.0 {
                over / under * self.value(i, degree - 1, at)
            } else {
                0.0
            }
        };
        let end = i + degree + 1;
        part(at - k(i), k(end - 1) - k(i), i) + part(k(end) - at, k(end) - k(i + 1), i + 1)
    }
}

/// Distance from a point to a triangle: to its plane, or to the nearest of its sides
fn reach(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let sides = [(a, b), (b, c), (c, a)];
    let is_over = n.len() > 0.0
        && sides
            .iter()
            .all(|&(from, to)| (to - from).cross(p - from).dot(n) >= 0.0);
    if is_over {
        return (p - a).dot(n).abs() / n.len();
    }
    let to_side = |&(from, to): &(V3, V3)| {
        let way = to - from;
        let square = way.dot(way);
        let share = if square > 0.0 {
            ((p - from).dot(way) / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance_to(from + way * share)
    };
    sides.iter().map(to_side).fold(f64::INFINITY, f64::min)
}
