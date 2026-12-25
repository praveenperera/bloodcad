//! Measures a wall from the outside: which places are material, and how far the new faces are from
//! the old ones

use feruscad_kernel::{Bounds, Solid, V3, WallWay, v3};

use super::family::Shells;
use super::tree::{Closest, Triangle, TriangleTree, double_area, faces_alike, foot_on, normal};
use super::{Opening, WallCase, WallWork};
use crate::dice::Dice;
use crate::edges::verdict::files_well;

/// Spots in the space around a wall
const SPOTS: usize = 4000;

/// Places closer to the plane of an open face than this are on it
const ON_PLANE: f64 = 1e-6;

/// How far off a wall may be: the chord of the usual tolerance on both sides of it, and what the
/// facets of a round old face stand back
const SLACK: f64 = 0.05;

/// The walls of two faces that bend by up to 30 degrees end in a corner that stands out by as much
/// as this, in thicknesses. With more than two faces there it is a little more than for two
const CORNER: f64 = 1.04;

/// The cosine of the largest bend that ends in such a corner
const SAME_CORNER: f64 = 0.866;

/// How far a wall is off where it is the farthest off
#[derive(Clone, Copy, Debug, Default)]
pub struct WallMiss {
    /// In mm
    pub by: f64,
    /// Where. `None` if it is off nowhere
    pub at: Option<V3>,
}

impl WallMiss {
    fn add(&mut self, by: f64, at: V3) {
        // a distance that is no number counts as the largest
        if by > self.by || by.is_nan() {
            *self = Self { by, at: Some(at) };
        }
    }
}

/// Places in space where the material is wrong
#[derive(Clone, Copy, Debug, Default)]
pub struct WrongPlaces {
    /// How many there are
    pub count: usize,
    /// The first one
    pub first: Option<V3>,
}

impl WrongPlaces {
    fn add(&mut self, p: V3) {
        self.count += 1;
        self.first.get_or_insert(p);
    }
}

/// What a wall looks like from the outside
#[derive(Clone, Copy, Debug, Default)]
pub struct WallLook {
    /// How much thinner than asked for it is
    pub thin: WallMiss,
    /// How much thicker it is
    pub thick: WallMiss,
    /// Places in the layer that are no material
    pub missing: WrongPlaces,
    /// Places beyond the layer that are material
    pub extra: WrongPlaces,
    /// Places that were looked at
    pub spots: usize,
}

impl Opening {
    /// How far a place is out of the open face, below zero on the side of the part
    fn height(&self, p: V3) -> f64 {
        (p - self.at).dot(self.out)
    }

    fn holds(&self, p: V3) -> bool {
        self.height(p).abs() < ON_PLANE
    }
}

fn triangles(s: &Solid) -> Vec<Triangle> {
    s.triangles().map(|t| s.triangle(t)).collect()
}

fn grown(b: Bounds, by: f64) -> Bounds {
    let more = v3(by, by, by);
    Bounds {
        low: b.low - more,
        high: b.high + more,
    }
}

/// A place in a triangle, from the shares of its first two corners
fn mixed([p, q, r]: Triangle, a: f64, b: f64) -> V3 {
    p * a + q * b + r * (1.0 - a - b)
}

impl WallCase {
    fn is_near_open(&self, p: V3, within: f64) -> bool {
        self.open.iter().any(|o| o.height(p).abs() < within)
    }

    /// Whether a place in the part lies across the plane of an open face from the face that is
    /// closest and ends there
    ///
    /// Under a face that stands on an open step there is no wall
    fn is_beyond_end(&self, p: V3, face: Triangle) -> bool {
        self.work == WallWork::Inside
            && self.open.iter().any(|o| {
                let own = o.height(p);
                face.iter().any(|&q| o.holds(q))
                    && face.iter().all(|&q| o.height(q) * own <= 1e-6 * own.abs())
            })
    }

    /// Whether some face that ends at an open one covers a place where it goes on in its own plane,
    /// also if another face is closer
    fn is_over_end(&self, faces: &TriangleTree, p: V3, deep: f64) -> bool {
        self.work == WallWork::Inside
            && faces.triangles.iter().any(|&t| {
                let foot = foot_on(p, t);
                let far = p - foot;
                far.len() < 2.0 * deep
                    && self.is_near_open(foot, ON_PLANE)
                    && far.dot(normal(t)).abs() < deep
            })
    }

    /// Whether a new triangle beside an old one is the side of the wall that lies on the part
    fn is_near_side(&self, made: Triangle, old: Triangle) -> bool {
        match self.work {
            WallWork::Inside => faces_alike(made, old) >= 0.0,
            WallWork::Around => faces_alike(made, old) <= 0.0,
            WallWork::Grown | WallWork::Shrunk => false,
        }
    }

    /// The distance of a place from the old faces. Beside an open face the last face goes on in its
    /// own plane, as the wall does
    fn height_over(&self, faces: &TriangleTree, p: V3, near: Closest) -> f64 {
        let face = faces.triangles[near.on];
        let foot = foot_on(p, face);
        if self.is_near_open(foot, ON_PLANE) {
            (p - foot).dot(normal(face)).abs()
        } else {
            near.gap
        }
    }

    /// Compares a result with what the distances to the old faces ask for
    ///
    /// `slack` is how far off a face may be before a place in space counts as wrong. The faces
    /// themselves are measured without it
    pub fn look(&self, made: &Solid, slack: f64, seed: u64) -> WallLook {
        let all = triangles(&self.part);
        let is_kept = |t: &Triangle| {
            let is_on = |o: &Opening| t.iter().all(|&p| o.holds(p));
            !self.open.iter().any(is_on)
        };
        let judge = Judge {
            case: self,
            faces: TriangleTree::new(all.iter().copied().filter(is_kept).collect()),
            old: TriangleTree::new(all),
            new: TriangleTree::new(triangles(made)),
            slack,
            side: match self.work {
                WallWork::Inside | WallWork::Shrunk => -1.0,
                WallWork::Around | WallWork::Grown => 1.0,
            },
        };
        let mut look = WallLook::default();
        judge.faces(&mut look);
        judge.space(&mut look, &mut Dice::new(seed + 77));
        look
    }
}

/// One wall beside the part that it belongs to
struct Judge<'a> {
    case: &'a WallCase,
    /// The faces that get a wall
    faces: TriangleTree,
    old: TriangleTree,
    new: TriangleTree,
    slack: f64,
    /// The way from an old face into the layer, along its normal
    side: f64,
}

impl Judge<'_> {
    /// Measures the new faces. Large triangles have more places to look at
    fn faces(&self, look: &mut WallLook) {
        for &made in &self.new.triangles {
            let [a, b, c] = made;
            let longest = (b - a).len().max((c - b).len()).max((a - c).len());
            let n = (longest / self.case.wall).ceil().clamp(1.0, 12.0) as u32;
            let part = |i: u32| f64::from(i) / f64::from(n);
            for i in 0..=n {
                for j in 0..=n - i {
                    self.face_place(made, mixed(made, part(i), part(j)), look);
                }
            }
        }
    }

    fn face_place(&self, made: Triangle, p: V3, look: &mut WallLook) {
        let Self {
            case, faces, slack, ..
        } = self;
        let wall = case.wall;
        let Some(near) = faces.nearest(p) else {
            return;
        };
        let face = faces.triangles[near.on];
        // on the plane of an open face the wall ends, and beyond it there is none
        if case.is_near_open(p, 2.0 * slack) {
            if case.work == WallWork::Around {
                look.spots += 1;
                look.thick.add(self.height_at_end(p, near) - wall, p);
            }
            return;
        }
        if case.is_beyond_end(p, face) || near.gap < 1e-4 {
            return;
        }
        // where a Boolean cut the old faces anew. The near side of a wall looks the other way than
        // its far side, and a groove or spur there as thin as a hair takes nothing from the wall
        // that counts
        if near.gap < 2.0 * slack && case.is_near_side(made, face) {
            return;
        }
        if near.gap < 0.02 && matches!(case.work, WallWork::Inside | WallWork::Around) {
            let middle = p + normal(face) * (0.5 * self.side * wall);
            if self.new.holds(middle) {
                return;
            }
        }
        // the end of a wall around a part, beyond a rim that leans out. The nearest place is on the
        // rim then, or as close to it as the end may be off
        if case.work == WallWork::Around && case.is_near_open(foot_on(p, face), *slack) {
            look.spots += 1;
            look.thick.add(self.height_at_end(p, near) - wall, p);
            return;
        }
        look.spots += 1;
        look.thin.add(wall - near.gap, p);
        if near.gap > wall {
            let over = case.height_over(faces, p, near);
            look.thick
                .add(over - wall.max(self.corner_over(p, near)), p);
        }
    }

    /// How far a place at the end of a wall stands over the planes of the old faces that end there
    ///
    /// The end lies in line with the open face. Around a rim that leans out it reaches farther to
    /// the side than the wall is thick, but no farther from these planes
    fn height_at_end(&self, p: V3, near: Closest) -> f64 {
        let foot = foot_on(p, self.faces.triangles[near.on]);
        self.faces
            .touching(foot)
            .filter(|t| !self.case.open.iter().any(|o| t.iter().all(|&q| o.holds(q))))
            .map(|t| (p - foot).dot(normal(t)))
            .fold(0.0, f64::max)
    }

    /// How far a wall may reach from a place where the old faces bend a little
    ///
    /// Their walls meet in one corner there without a round, as over the facets of a rod. It lies
    /// at the thickness from the planes of all these faces, and so a little farther from the place
    /// Beside a sharp edge there is nothing to spare, as the wall goes around that in a round
    fn corner_over(&self, p: V3, near: Closest) -> f64 {
        let wall = self.case.wall;
        let foot = foot_on(p, self.faces.triangles[near.on]);
        let ways: Vec<V3> = self.faces.touching(foot).map(normal).collect();
        let bends_little = ways
            .iter()
            .all(|a| ways.iter().all(|b| a.dot(*b) >= SAME_CORNER));
        let highest = ways
            .iter()
            .map(|n| (p - foot).dot(*n).abs())
            .fold(0.0, f64::max);
        if bends_little && highest <= wall + self.slack {
            near.gap.min(CORNER * wall)
        } else {
            wall
        }
    }

    /// Looks at places in space, most of them close to where the wall ends
    fn space(&self, look: &mut WallLook, dice: &mut Dice) {
        let bounds = grown(self.case.part.bounds(), 1.5 * self.case.wall);
        let mut sum = 0.0;
        let sums: Vec<f64> = self
            .faces
            .triangles
            .iter()
            .map(|&t| {
                sum += double_area(t);
                sum
            })
            .collect();
        for i in 0..SPOTS {
            let anywhere = v3(
                dice.between(bounds.low.x, bounds.high.x),
                dice.between(bounds.low.y, bounds.high.y),
                dice.between(bounds.low.z, bounds.high.z),
            );
            let p = if i % 4 == 0 {
                Some(anywhere)
            } else {
                self.place_over_face(i % 4, sum, &sums, dice)
            };
            if let Some(p) = p {
                self.space_place(p, look);
            }
        }
    }

    /// A place over a face, just in the layer, just beyond it or anywhere there
    fn place_over_face(&self, kind: usize, sum: f64, sums: &[f64], dice: &mut Dice) -> Option<V3> {
        let (wall, slack) = (self.case.wall, self.slack);
        let spot = dice.between(0.0, sum);
        let on = sums.partition_point(|&s| s < spot).min(sums.len() - 1);
        let face = self.faces.triangles[on];
        let (mut a, mut b) = (dice.between(0.0, 1.0), dice.between(0.0, 1.0));
        if a + b > 1.0 {
            (a, b) = (1.0 - a, 1.0 - b);
        }
        if double_area(face) == 0.0 {
            return None;
        }
        let high = match kind {
            1 => wall - 1.5 * slack,
            2 => wall + 1.5 * slack,
            _ => dice.between(-0.5, 3.0) * wall,
        };
        Some(mixed(face, a, b) + normal(face) * (self.side * high))
    }

    fn space_place(&self, p: V3, look: &mut WallLook) {
        let Self {
            case, faces, slack, ..
        } = self;
        let wall = case.wall;
        // beyond an open face, and right at it, other rules hold
        if case.is_near_open(p, 2.0 * slack) {
            return;
        }
        let Some(near) = faces.nearest(p) else {
            return;
        };
        if near.gap < *slack
            || (near.gap - wall).abs() < *slack
            || case.is_beyond_end(p, faces.triangles[near.on])
        {
            return;
        }
        let is_within = self.old.holds(p);
        let over = case.height_over(faces, p, near);
        let is_past_rim = over < near.gap - 1e-6;
        // straight over the end of a face the plane of that face says where the layer is
        if is_past_rim && (over - wall).abs() < slack + 0.1 * (near.gap - over) {
            return;
        }
        let is_past = case.open.iter().any(|o| o.height(p) > 0.0);
        let in_layer = over < wall;
        let is_wanted = match case.work {
            WallWork::Inside => is_within && in_layer,
            WallWork::Around => !is_within && in_layer && !is_past,
            WallWork::Grown => is_within || in_layer,
            WallWork::Shrunk => is_within && !in_layer,
        };
        // a wall around a part covers nothing beyond its rim that is not over a face
        if case.work == WallWork::Around && !is_within && is_past_rim {
            return;
        }
        look.spots += 1;
        let is_there = self.new.holds(p);
        if is_wanted && !is_there {
            look.missing.add(p);
        }
        if !is_wanted && is_there && !case.is_over_end(faces, p, wall + slack) {
            look.extra.add(p);
        }
    }
}

/// Which calls a run over walls makes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallCalls {
    /// `any_shell` and its kin, which go over to a grid
    Any,
    /// `shell`, `shell_around`, `hollow` and `offset` alone
    Exact,
}

impl WallCalls {
    /// The calls of a word on the command line
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "any" => Some(Self::Any),
            "exact" => Some(Self::Exact),
            _ => None,
        }
    }
}

/// What the judge says about the walls of a seed
#[derive(Clone, Debug, Default)]
pub struct WallVerdict {
    /// How many are right
    pub right: usize,
    /// How many of all that were made come from a grid
    pub on_grid: usize,
    /// What is wrong, with the name of the case
    pub wrong: Vec<String>,
    /// Why there is no wall, with the name of the case
    pub refused: Vec<String>,
    /// How many places were looked at
    pub spots: usize,
    /// The largest share of the error it states or may have that a wall is off by
    pub share: f64,
}

/// Builds and measures the walls of a seed. A seed without a shape gives an empty verdict
pub fn shell_judge(family: Shells, calls: WallCalls, seed: u64) -> WallVerdict {
    let mut v = WallVerdict::default();
    for case in family.cases(seed).unwrap_or_default() {
        let made = match calls {
            WallCalls::Any => case.any().map(|w| (w.solid, w.way)),
            WallCalls::Exact => case.exact().map(|s| (s, WallWay::Exact)),
        };
        match made {
            Ok((solid, way)) => v.add(&case, &solid, way, seed),
            Err(e) => v.refused.push(format!("{}: {e}", case.label)),
        }
    }
    v
}

impl WallVerdict {
    /// Whether the seed had no shape
    pub fn is_empty(&self) -> bool {
        self.right + self.wrong.len() + self.refused.len() == 0
    }

    fn add(&mut self, case: &WallCase, made: &Solid, way: WallWay, seed: u64) {
        let (error, most) = match way {
            WallWay::Exact => (0.0, 0.0),
            WallWay::Grid(grid) => {
                self.on_grid += 1;
                (grid.error, 1.5 * grid.cell)
            }
        };
        let slack = SLACK + error;
        let look = case.look(made, slack, seed);
        let mut faults = case.size_faults(made);
        faults.extend(files_well(made).err());
        if error > most {
            faults.push(format!("{error} mm off by its own word"));
        }
        for (what, miss) in [("thin", look.thin), ("thick", look.thick)] {
            // written so that a distance that is no number is a fault
            let is_right = miss.by <= slack;
            if !is_right {
                faults.push(format!("{:.3} mm too {what} at {:?}", miss.by, miss.at));
            }
            self.share = self.share.max(miss.by / slack);
        }
        for (what, places) in [("missing", look.missing), ("extra", look.extra)] {
            if places.count > 0 {
                let (count, first) = (places.count, places.first);
                faults.push(format!("{count} places {what}, one at {first:?}"));
            }
        }
        self.spots += look.spots;
        if faults.is_empty() {
            self.right += 1;
        } else {
            let wall = case.wall;
            self.wrong
                .push(format!("{} {wall:.3}: {}", case.label, faults.join(", ")));
        }
    }
}

impl WallCase {
    /// What no wall can be, whatever its faces look like
    fn size_faults(&self, made: &Solid) -> Vec<String> {
        let mut faults = Vec::new();
        let by = match self.work {
            WallWork::Inside => 0.0,
            // the widest place can be one where the faces bend a little
            WallWork::Around | WallWork::Grown => CORNER * self.wall,
            WallWork::Shrunk => -self.wall,
        };
        // the exact way measures from true rounds, which stand out over their facets by up to the
        // tolerance
        let most = grown(self.part.bounds(), by + 0.01 + 1e-6);
        // the end around a rim that leans out reaches farther, and is looked at on its own
        let is_end = |p: V3| self.work == WallWork::Around && self.is_near_open(p, ON_PLANE);
        let is_out = |&p: &V3| !(is_end(p) || most.holds(Bounds { low: p, high: p }));
        if let Some(p) = made.points().iter().copied().find(is_out) {
            faults.push(format!("{p:?} is out of {most:?}"));
        }
        let more = made.volume() - self.part.volume();
        if self.work != WallWork::Around && (more > 0.0) != (self.work == WallWork::Grown) {
            faults.push(format!("{more} mm³ more than the part"));
        }
        faults
    }
}
