//! Follows the largest held inscribed disc of a thin stroke up and down across level cuts

use std::collections::{BTreeMap, VecDeque};

use feruscad_kernel::{
    Direction, ORIGIN, Plane, Probe, ShapeError, Solid, Table, ThinOrigin, ThinStart, Triangle, V2,
    V3, check_budget, trig, v2, v3,
};

use super::profile::{ContactKey, Disc, End, OPENS, Profile, SLIVER, Verdict, opens_steadily};
use super::{HALF_LAYER, Piece, ROUNDED, SKIN};

/// A disc is held by its contacts when the shortest convex combination of contact directions has
/// length at most sin(7.5 deg): two sides facing within 15 degrees
const CRITICAL: f64 = 0.130_526_192_220_051_6;

/// A width below which the stroke has vanished to zero in the mesh, in mm
const VANISHES: f64 = 2e-3;

/// Faces leaning less than 45 degrees from level are floors or roofs, not walls
const FLOOR_RISE: f64 = 0.7072;

/// Maximum rib reach searched along a stroke before stopping, in mm
const LONGEST_RIB: f64 = 3.0;

/// Default cap on adaptive height steps in one direction along a single track
pub(super) const MOST_TRACK_STEPS: usize = 4_000;

/// Default cap on distinct tracks judged per piece before marking `LeftOut::Tracking`
pub(super) const MOST_TRACKS: usize = 20_000;

/// Explicit caps for [`Follow`], exposed so tests can force any limit to run out
#[derive(Clone, Copy, Debug)]
pub(in crate::checks) struct TrackLimits {
    pub(in crate::checks) max_steps: usize,
    pub(in crate::checks) max_reach: f64,
    pub(in crate::checks) max_tracks: usize,
}

impl TrackLimits {
    pub(in crate::checks) fn for_least(least: f64) -> Self {
        Self {
            max_steps: MOST_TRACK_STEPS,
            max_reach: 500.0 * least.clamp(0.5, 10.0),
            max_tracks: MOST_TRACKS,
        }
    }
}

/// Checked geometric outcome of settling an inscribed disc at `(c, s)`
#[derive(Clone, Copy, Debug)]
enum DiscOutcome {
    /// Verified inside the solid, held by at least two boundary contacts with `pull <= CRITICAL`
    Held { disc: Disc, is_floor: bool },
    /// Proven sufficient width: verified inside the solid with clearance `>= 0.5 * least` to all
    /// boundary segments in a neighborhood covering at least `0.5 * least`
    Wide(V2),
    /// Verified outside the solid at `(c, s)`
    Outside,
    /// Could not prove sufficient width or settle into contact equilibrium (missing segments,
    /// uncovered neighborhood, or non-converged contacts); caller must propagate as `Unknown`
    Unresolved,
}

/// Result of checking whether a settled disc lies inside an acute 2D boundary corner
#[derive(Clone, Copy, Debug)]
enum CornerResolution {
    /// Not inside an excused 2D sharp corner; track this disc as-is
    Keep,
    /// Inside a 2D sharp corner that opens at `>= OPENS` into proven wide material (`>= least`)
    Wide,
    /// Inside a 2D sharp corner that opens at `>= OPENS` into a strictly wider held body disc
    Body(Disc),
}

/// Contact equilibrium summary from [`Follow::pull`]
#[derive(Clone, Copy, Debug)]
struct PullInfo {
    g: V2,
    across: V2,
    contacts: ContactKey,
    pair: Option<(usize, usize)>,
    count: usize,
    enclosed: bool,
}

/// A face projected into the tracking plane's `(x, y, s)` frame, with exact mesh adjacency
#[derive(Clone, Copy, Debug)]
struct Tri {
    face: Triangle,
    sheet: u32,
    p: [(V2, f64); 3],
    /// Adjacent solid triangle across half-edge `k -> (k + 1) % 3`
    nbr: [Triangle; 3],
    z_lo: f64,
    z_hi: f64,
    /// Unit face normal along the cut normal (`face_n.dot(plane_n) / |face_n|`)
    nz: f64,
}

/// One oriented 2D boundary segment of a cut (solid material always lies on the left of `a -> b`),
/// carrying its exact solid face ID, coplanar sheet ID, and loop neighbors
#[derive(Clone, Copy, Debug)]
struct Seg {
    face: Triangle,
    sheet: u32,
    prev_face: Triangle,
    next_face: Triangle,
    a: V2,
    b: V2,
    va: V2,
    vb: V2,
    nz: f64,
}

/// The region in which a local mesh or its cut has every boundary contact
#[derive(Clone, Copy, Default)]
enum Coverage {
    #[default]
    Empty,
    Local {
        at: V3,
        reach: f64,
    },
    Whole,
}

impl Coverage {
    fn covers(self, point: V3, radius: f64) -> bool {
        match self {
            Self::Empty => false,
            Self::Whole => true,
            Self::Local { at, reach } => (point - at).len() + radius <= reach - 1e-6,
        }
    }
}

/// A cut at one height, reused while walking away from a corner
#[derive(Default)]
struct LocalCut {
    coverage: Coverage,
    segments: Vec<Seg>,
}

/// Cached verdicts keyed by boundary ownership (`ContactKey`: sorted coplanar sheet IDs)
type SeenTracks = BTreeMap<ContactKey, Vec<(Disc, Disc, Verdict)>>;

/// Tracks held inscribed discs up and down through a solid along one plane normal
pub(super) struct Follow<'a> {
    solid: &'a Solid,
    probe: &'a Probe,
    least: f64,
    /// Tracking stops and marks `End::Lands` when descending to this height (first-layer boundary)
    pub(super) floor: f64,
    /// Explicit step, reach, and track limits
    limits: TrackLimits,
    x: V3,
    y: V3,
    n: V3,
    o: V3,
    is_level: bool,
    solid_diag: f64,
    sheet_id: &'a Table<Triangle, u32>,
    tris: Vec<Tri>,
    segs_buf: Vec<Seg>,
    local_buf: Vec<Seg>,
    coverage: Coverage,
    tracks_used: usize,
    seen: SeenTracks,
}

fn ordered_u32(a: u32, b: u32) -> ContactKey {
    if a <= b { [a, b] } else { [b, a] }
}

/// Groups edge-adjacent coplanar triangles into shared sheet IDs in O(T)
fn coplanar_sheets(solid: &Solid) -> Table<Triangle, u32> {
    let n = solid.triangle_count();
    let mut normals = Vec::with_capacity(n);
    for t in solid.triangles() {
        let nv = solid.normal(t);
        let l = nv.len();
        normals.push(if l > 0.0 {
            nv * (1.0 / l)
        } else {
            v3(0.0, 0.0, 0.0)
        });
    }
    let pair = solid.pair();
    let normals = Table::<Triangle, _>::from(normals);
    let mut sheet = Table::filled(n, u32::MAX);
    let mut queue = VecDeque::new();
    let mut next_id = 0u32;
    for start in solid.triangles() {
        if sheet[start] != u32::MAX {
            continue;
        }
        let id = next_id;
        next_id += 1;
        sheet[start] = id;
        queue.push_back(start);
        while let Some(cur) = queue.pop_front() {
            let cur_n = normals[cur];
            for side in cur.sides() {
                let nb = pair[side].triangle();
                if sheet[nb] == u32::MAX && cur_n.dot(normals[nb]) > 1.0 - 1e-5 {
                    sheet[nb] = id;
                    queue.push_back(nb);
                }
            }
        }
    }
    sheet
}

/// Closest point to `p` on segment `a..b`
fn near(p: V2, a: V2, b: V2) -> V2 {
    let d = b - a;
    let l = d.dot(d);
    if l == 0.0 {
        return a;
    }
    a + d * ((p - a).dot(d) / l).clamp(0.0, 1.0)
}

/// Squared distance from `p` to segment `a..b`
fn dist_sq(p: V2, a: V2, b: V2) -> f64 {
    let q = near(p, a, b);
    let d = p - q;
    d.dot(d)
}

/// Distance `t > 0` where ray `origin + dir * t` crosses segment `a..b`
fn ray_segment_hit(origin: V2, dir: V2, a: V2, b: V2) -> Option<f64> {
    let e = b - a;
    let denom = dir.cross(e);
    if denom.abs() <= 1e-12 {
        return None;
    }
    let diff = a - origin;
    let t = diff.cross(e) / denom;
    let u = diff.cross(dir) / denom;
    (t > 1e-9 && (-1e-7..=1.0 + 1e-7).contains(&u)).then_some(t)
}

/// Whether 2D point `p` lies inside or within `margin` of triangle `(a, b, c)`
fn point_near_tri_2d(p: V2, a: V2, b: V2, c: V2, margin: f64) -> bool {
    let s0 = (b - a).cross(p - a);
    let s1 = (c - b).cross(p - b);
    let s2 = (a - c).cross(p - c);
    let inside = (s0 >= -1e-12 && s1 >= -1e-12 && s2 >= -1e-12)
        || (s0 <= 1e-12 && s1 <= 1e-12 && s2 <= 1e-12);
    if inside {
        return true;
    }
    let m2 = margin * margin;
    dist_sq(p, a, b) <= m2 || dist_sq(p, b, c) <= m2 || dist_sq(p, c, a) <= m2
}

impl<'a> Follow<'a> {
    pub(super) fn new(piece: &'a Piece<'_>, plane: Plane, least: f64, limits: TrackLimits) -> Self {
        let solid = piece.solid;
        let probe = piece.probe();
        let n = plane.normal().vector();
        let x = plane.x().vector();
        let y = plane.y().vector();
        // level tracks and the bed must use the same absolute heights, even for a shifted cut
        let is_level = n == Direction::Z.vector();
        let o = if is_level { ORIGIN } else { plane.origin() };
        let bounds = solid.bounds();
        let solid_diag = (bounds.high - bounds.low).len();
        Self {
            solid,
            probe,
            least,
            floor: f64::NEG_INFINITY,
            limits,
            x,
            y,
            n,
            o,
            is_level,
            solid_diag,
            sheet_id: piece.sheets.get_or_init(|| coplanar_sheets(solid)),
            tris: Vec::new(),
            segs_buf: Vec::new(),
            local_buf: Vec::new(),
            coverage: Coverage::Empty,
            tracks_used: 0,
            seen: BTreeMap::new(),
        }
    }

    pub(super) fn place(&self, c: V2, s: f64) -> V3 {
        self.o + self.x * c.x + self.y * c.y + self.n * s
    }

    fn inside(&self, c: V2, s: f64) -> bool {
        self.probe.contains(self.place(c, s))
    }

    fn max_step(&self) -> f64 {
        0.5 * self.least.clamp(0.5, 2.0)
    }

    /// Whether every face of the solid within distance `radius` of `(c, s)` is guaranteed to be in
    /// `self.tris`
    fn loaded_covers(&self, c: V2, s: f64, radius: f64) -> bool {
        self.coverage
            .covers(self.place(c, s), radius.min(self.solid_diag + 0.1))
    }

    /// Ensures all faces within `needed_radius` of `(c, s)` (up to the full solid diagonal, never
    /// capped at an arbitrary constant) are loaded into `self.tris`
    fn load(&mut self, c: V2, s: f64, needed_radius: f64) {
        let p = self.place(c, s);
        let want = needed_radius.min(self.solid_diag + 0.1);
        if self.coverage.covers(p, want + 1e-3) {
            return;
        }
        let max_step = self.max_step();
        let reload = 0.30_f64.max(0.5 * max_step);
        let target = want + max_step + reload + 0.05;
        let bounds = self.solid.bounds();
        let far_corner = (p.x - bounds.low.x)
            .abs()
            .max((bounds.high.x - p.x).abs())
            .max((p.y - bounds.low.y).abs())
            .max((bounds.high.y - p.y).abs())
            .max((p.z - bounds.low.z).abs())
            .max((bounds.high.z - p.z).abs());
        let reach = if target >= far_corner {
            self.coverage = Coverage::Whole;
            far_corner + 0.1
        } else {
            self.coverage = Coverage::Local {
                at: p,
                reach: target,
            };
            target
        };
        let raw = self.probe.faces_near_indexed(p, reach);
        let pair = self.solid.pair();
        self.tris.clear();
        self.tris.reserve(raw.len());
        for pf in raw {
            let f = pf.corners;
            let mut proj = [(v2(0.0, 0.0), 0.0); 3];
            let (mut z_lo, mut z_hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for (k, &pt) in f.iter().enumerate() {
                let d = pt - self.o;
                let h = d.dot(self.n);
                proj[k] = (v2(d.dot(self.x), d.dot(self.y)), h);
                z_lo = z_lo.min(h);
                z_hi = z_hi.max(h);
            }
            let fn_vec = (f[1] - f[0]).cross(f[2] - f[0]);
            let fn_len = fn_vec.len();
            let nz = if fn_len > 0.0 {
                fn_vec.dot(self.n) / fn_len
            } else {
                0.0
            };
            let nbr = pf.face.sides().map(|side| pair[side].triangle());
            self.tris.push(Tri {
                face: pf.face,
                sheet: self.sheet_id[pf.face],
                p: proj,
                nbr,
                z_lo,
                z_hi,
                nz,
            });
        }
    }

    fn cut_into(&self, s: f64, out: &mut Vec<Seg>) {
        out.clear();
        for tri in &self.tris {
            if tri.z_hi <= s || tri.z_lo > s {
                continue;
            }
            let q = tri.p;
            let mut falling: Option<(V2, V2, Triangle)> = None;
            let mut rising: Option<(V2, V2, Triangle)> = None;
            for (k, &nbr) in tri.nbr.iter().enumerate() {
                let i = k;
                let j = (k + 1) % 3;
                let di = q[i].1 - s;
                let dj = q[j].1 - s;
                if di > 0.0 && dj <= 0.0 {
                    // edge falls from above `s` to at-or-below `s`
                    let v = (q[i].0 - q[j].0) * (1.0 / (di - dj));
                    falling = Some((q[j].0 + v * -dj, v, nbr));
                } else if di <= 0.0 && dj > 0.0 {
                    // edge rises from at-or-below `s` to above `s`
                    let v = (q[j].0 - q[i].0) * (1.0 / (dj - di));
                    rising = Some((q[i].0 + v * -di, v, nbr));
                }
            }
            if let (Some((a, va, prev_face)), Some((b, vb, next_face))) = (falling, rising) {
                out.push(Seg {
                    face: tri.face,
                    sheet: tri.sheet,
                    prev_face,
                    next_face,
                    a,
                    b,
                    va,
                    vb,
                    nz: tri.nz,
                });
            }
        }
    }

    fn radius(segs: &[Seg], c: V2) -> f64 {
        let best_sq = segs
            .iter()
            .map(|g| dist_sq(c, g.a, g.b))
            .fold(f64::INFINITY, f64::min);
        if best_sq.is_finite() {
            best_sq.sqrt()
        } else {
            f64::INFINITY
        }
    }

    /// Shortest vector in the convex hull of unit contact directions, its opposing axis, and the
    /// boundary ownership of the contacts holding the disc
    fn pull(segs: &[Seg], c: V2, r: f64, slack: f64) -> PullInfo {
        let mut stack = [(v2(0.0, 0.0), 0usize); 32];
        let mut n_u = 0usize;
        let mut extra: Vec<(V2, usize)> = Vec::new();
        let mut first = (f64::INFINITY, v2(1.0, 0.0), 0usize);
        let limit_sq = (r + slack) * (r + slack);
        for (idx, g) in segs.iter().enumerate() {
            let q = near(c, g.a, g.b);
            let diff = c - q;
            let d2 = diff.dot(diff);
            if d2 <= limit_sq && d2 > 0.0 {
                let d = d2.sqrt();
                let k = diff * (1.0 / d);
                if d < first.0 {
                    first = (d, k, idx);
                }
                let seen = stack[..n_u].iter().any(|w| w.0.dot(k) > 1.0 - 1e-12)
                    || extra.iter().any(|w| w.0.dot(k) > 1.0 - 1e-12);
                if !seen {
                    if n_u < stack.len() {
                        stack[n_u] = (k, idx);
                        n_u += 1;
                    } else {
                        extra.push((k, idx));
                    }
                }
            }
        }
        let u: &[(V2, usize)] = if extra.is_empty() {
            &stack[..n_u]
        } else {
            extra.extend_from_slice(&stack[..n_u]);
            &extra
        };
        let mut best = first.1;
        let mut across = first.1;
        let mut pair: Option<(usize, usize)> = None;
        for i in 0..u.len() {
            for j in 0..i {
                let q = near(v2(0.0, 0.0), u[i].0, u[j].0);
                if q.len() < best.len() {
                    best = q;
                    pair = Some((u[i].1, u[j].1));
                    let d = u[i].0 - u[j].0;
                    let dl = d.len();
                    if dl > 0.0 {
                        across = d * (1.0 / dl);
                    }
                }
            }
        }
        let mut enclosed = false;
        // origin lies inside the convex hull when no half-plane contains all contact directions
        if u.len() > 2 {
            let mut ang_stack = [0.0_f64; 32];
            let mut ang_extra: Vec<f64> = Vec::new();
            let ang: &mut [f64] = if u.len() <= ang_stack.len() {
                for (i, &(k, _)) in u.iter().enumerate() {
                    ang_stack[i] = trig::atan2(k.y, k.x);
                }
                &mut ang_stack[..u.len()]
            } else {
                ang_extra.extend(u.iter().map(|&(k, _)| trig::atan2(k.y, k.x)));
                &mut ang_extra
            };
            ang.sort_by(f64::total_cmp);
            let gap = (0..ang.len())
                .map(|i| {
                    if i + 1 < ang.len() {
                        ang[i + 1] - ang[i]
                    } else {
                        ang[0] + std::f64::consts::TAU - ang[i]
                    }
                })
                .fold(0.0_f64, f64::max);
            if gap < std::f64::consts::PI {
                best = v2(0.0, 0.0);
                enclosed = true;
            }
        }
        let contacts = match pair {
            Some((i, j)) => ordered_u32(segs[i].sheet, segs[j].sheet),
            None if !segs.is_empty() && first.0.is_finite() => {
                let sh = segs[first.2].sheet;
                [sh, sh]
            }
            None => [u32::MAX, u32::MAX],
        };
        PullInfo {
            g: best,
            across,
            contacts,
            pair,
            count: u.len(),
            enclosed,
        }
    }

    /// Whether a disc is held between opposing floor/roof faces leaning less than 45 degrees from
    /// level (one facing up, one facing down, with opposite horizontal contact directions)
    fn is_floor_disc(segs: &[Seg], c: V2, r: f64) -> bool {
        let limit_sq = (r * 1.03 + 1e-6) * (r * 1.03 + 1e-6);
        let mut up = [v2(0.0, 0.0); 16];
        let mut n_up = 0usize;
        let mut down = [v2(0.0, 0.0); 16];
        let mut n_down = 0usize;
        for g in segs {
            let q = near(c, g.a, g.b);
            let diff = c - q;
            let d2 = diff.dot(diff);
            if d2 <= limit_sq && d2 > 0.0 {
                let u = diff * (1.0 / d2.sqrt());
                if g.nz > FLOOR_RISE {
                    if down[..n_down]
                        .iter()
                        .any(|d| u.dot(*d) <= -0.965_925_826_289_068_3)
                    {
                        return true;
                    }
                    if n_up < up.len() {
                        up[n_up] = u;
                        n_up += 1;
                    }
                } else if g.nz < -FLOOR_RISE {
                    if up[..n_up]
                        .iter()
                        .any(|up_u| up_u.dot(u) <= -0.965_925_826_289_068_3)
                    {
                        return true;
                    }
                    if n_down < down.len() {
                        down[n_down] = u;
                        n_down += 1;
                    }
                }
            }
        }
        false
    }

    /// Moves a disc until its contacts hold it (`pull <= CRITICAL` with `>= 2` contacts) or proves
    /// clearance `>= 0.5 * least`; reloads local geometry whenever movement approaches the loaded
    /// radius and returns `DiscOutcome::Unresolved` on missing segments or unverified equilibrium
    fn settle_verified(&mut self, mut c: V2, s: f64, critical: f64) -> DiscOutcome {
        if !self.inside(c, s) {
            return DiscOutcome::Outside;
        }
        let half_least = 0.5 * self.least;
        self.load(c, s, half_least);
        let mut segs = std::mem::take(&mut self.segs_buf);
        let mut local = std::mem::take(&mut self.local_buf);
        self.cut_into(s, &mut segs);
        if segs.is_empty() {
            let still_inside =
                self.loaded_covers(c, s, half_least + 1e-4) && self.inside(c, s + 1e-7);
            let outside_top = !self.inside(c, s + 1e-7);
            self.segs_buf = segs;
            self.local_buf = local;
            return if outside_top {
                DiscOutcome::Outside
            } else if still_inside {
                DiscOutcome::Wide(c)
            } else {
                DiscOutcome::Unresolved
            };
        }

        let mut r = Self::radius(&segs, c);
        let slacks = [0.03, 1e-3, 1e-6];
        let max_iters_for = [128usize, 64, 64];
        let gs_iters_for = [14usize, 18, 24];
        for (si, &slack) in slacks.iter().enumerate() {
            for _ in 0..max_iters_for[si] {
                if !r.is_finite() {
                    self.segs_buf = segs;
                    self.local_buf = local;
                    return DiscOutcome::Unresolved;
                }
                if r >= half_least {
                    if !self.loaded_covers(c, s, half_least + 1e-4) {
                        self.load(c, s, half_least + 0.1);
                        self.cut_into(s, &mut segs);
                        r = Self::radius(&segs, c);
                        if !r.is_finite() || segs.is_empty() {
                            let empty = segs.is_empty();
                            self.segs_buf = segs;
                            self.local_buf = local;
                            return if empty && matches!(self.coverage, Coverage::Whole) {
                                DiscOutcome::Outside
                            } else {
                                DiscOutcome::Unresolved
                            };
                        }
                    }
                    if r >= half_least && self.inside(c, s) {
                        self.segs_buf = segs;
                        self.local_buf = local;
                        return DiscOutcome::Wide(c);
                    }
                }
                let p = Self::pull(&segs, c, r, slack * r + 1e-9);
                let l = p.g.len();
                if l <= critical && p.count >= 2 {
                    break;
                }
                if l <= 1e-12 {
                    break;
                }
                let way = p.g * (1.0 / l);
                let mut hi = (4.0 * r).max(1e-3).min(half_least);
                let tol = 1e-10 * r.max(1e-3);
                let needed = r + 2.0 * hi + 1e-4;
                if !self.loaded_covers(c, s, needed) {
                    self.load(c, s, needed.max(half_least));
                    self.cut_into(s, &mut segs);
                    if segs.is_empty() {
                        self.segs_buf = segs;
                        self.local_buf = local;
                        return if matches!(self.coverage, Coverage::Whole) {
                            DiscOutcome::Outside
                        } else {
                            DiscOutcome::Unresolved
                        };
                    }
                    r = Self::radius(&segs, c);
                    continue;
                }
                let reach = r + 2.0 * hi + 1e-7;
                let reach_sq = reach * reach;
                local.clear();
                for &seg in &segs {
                    if dist_sq(c, seg.a, seg.b) <= reach_sq {
                        local.push(seg);
                    }
                }
                let active: &[Seg] = if local.is_empty() { &segs } else { &local };
                // cap `hi` before the nearest boundary crossing along `way` so golden section on
                // unsigned `Self::radius` never jumps across a thin wall into air or another lobe
                let mut ray_hit = f64::INFINITY;
                for &seg in active {
                    if let Some(ht) = ray_segment_hit(c, way, seg.a, seg.b) {
                        ray_hit = ray_hit.min(ht);
                    }
                }
                if ray_hit.is_finite() {
                    hi = hi.min(0.99 * ray_hit);
                }
                while hi > tol && !self.inside(c + way * hi, s) {
                    hi *= 0.5;
                }
                let gain = |t: f64| Self::radius(active, c + way * t) - critical * t;
                while hi > tol && gain(0.25 * hi) <= r {
                    hi *= 0.25;
                }
                let mut lo = 0.0;
                const INV_PHI: f64 = 0.618_033_988_749_894_9;
                const INV_PHI2: f64 = 0.381_966_011_250_105_1;
                let mut m = lo + (hi - lo) * INV_PHI2;
                let mut n = lo + (hi - lo) * INV_PHI;
                let mut fm = gain(m);
                let mut fn_ = gain(n);
                for _ in 0..gs_iters_for[si] {
                    if hi - lo <= tol {
                        break;
                    }
                    if fm >= fn_ {
                        hi = n;
                        n = m;
                        fn_ = fm;
                        m = lo + (hi - lo) * INV_PHI2;
                        fm = gain(m);
                    } else {
                        lo = m;
                        m = n;
                        fm = fn_;
                        n = lo + (hi - lo) * INV_PHI;
                        fn_ = gain(n);
                    }
                }
                let t = 0.5 * (lo + hi);
                let next_c = c + way * t;
                let new = Self::radius(active, next_c);
                if new <= r + 1e-11 * r.max(1e-3) || !self.inside(next_c, s) {
                    break;
                }
                c = next_c;
                r = new;
            }
        }

        // final geometric verification against a neighborhood guaranteed to cover the final disc
        let verify_r = r.min(half_least) + 1e-4;
        if !self.loaded_covers(c, s, verify_r) {
            self.load(c, s, verify_r.max(half_least));
            self.cut_into(s, &mut segs);
        }
        let outcome = if segs.is_empty() {
            if !self.inside(c, s + 1e-7) {
                DiscOutcome::Outside
            } else if self.loaded_covers(c, s, half_least + 1e-4) {
                DiscOutcome::Wide(c)
            } else {
                DiscOutcome::Unresolved
            }
        } else if !self.inside(c, s) {
            DiscOutcome::Unresolved
        } else {
            let final_r = Self::radius(&segs, c);
            if !final_r.is_finite() {
                DiscOutcome::Unresolved
            } else if final_r < 5e-7 {
                // verified clearance has vanished to zero in the mesh
                DiscOutcome::Outside
            } else if final_r >= half_least {
                if self.loaded_covers(c, s, half_least + 1e-4) {
                    DiscOutcome::Wide(c)
                } else {
                    DiscOutcome::Unresolved
                }
            } else {
                let p = Self::pull(&segs, c, final_r, 0.02 * final_r + 1e-7);
                let accept_crit = critical.max(CRITICAL);
                if p.g.len() <= accept_crit + 1e-6 && p.count >= 2 {
                    let is_floor = self.is_level && Self::is_floor_disc(&segs, c, final_r);
                    DiscOutcome::Held {
                        disc: Disc {
                            s,
                            c,
                            w: 2.0 * final_r,
                            along: p.across.left(),
                            contacts: p.contacts,
                            enclosed: p.enclosed,
                        },
                        is_floor,
                    }
                } else if p.count == 1
                    && final_r < 2e-4
                    && !self.inside(c + p.g * (1e-5_f64.max(0.25 * final_r)), s)
                {
                    // degenerate mesh seam where moving microscopically inward from the sole
                    // boundary contact immediately exits the solid
                    DiscOutcome::Outside
                } else {
                    DiscOutcome::Unresolved
                }
            }
        };
        self.segs_buf = segs;
        self.local_buf = local;
        outcome
    }

    fn disc(&mut self, c: V2, s: f64) -> DiscOutcome {
        self.settle_verified(c, s, CRITICAL)
    }

    /// How the contacts carry a disc horizontally per mm of height
    fn drift(segs: &[Seg], d: &Disc) -> V2 {
        let across = d.along.left();
        let (mut a, mut n) = (0.0, 0.0);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let limit_sq = (0.51 * d.w + 1e-6) * (0.51 * d.w + 1e-6);
        for g in segs {
            let q = near(d.c, g.a, g.b);
            let diff = d.c - q;
            let far_sq = diff.dot(diff);
            if far_sq > limit_sq || far_sq == 0.0 {
                continue;
            }
            let far = far_sq.sqrt();
            let e = g.b - g.a;
            let l = e.len();
            let u = diff * (1.0 / far);
            let t = if l > 0.0 { (q - g.a).len() / l } else { 0.0 };
            let v = g.va + (g.vb - g.va) * t;
            let au = across.dot(u);
            let m = v.dot(u) / au.abs().max(0.3) * au.signum();
            lo = lo.min(m);
            hi = hi.max(m);
            let al = d.along.dot(u);
            if al.abs() > 0.3 {
                a += v.dot(u) / al;
                n += 1.0;
            }
        }
        if !lo.is_finite() {
            return v2(0.0, 0.0);
        }
        across * (0.5 * (lo + hi)) + d.along * if n > 0.0 { a / n } else { 0.0 }
    }

    /// Whether a flat horizontal cap face covers `(c, s)` facing `way` (`+1` top cap, `-1` bottom)
    fn has_cap_face(&self, c: V2, s: f64, way: f64, width: f64) -> bool {
        let z_tol = 5e-4;
        let margin = 0.25 * width + 1e-4;
        for tri in &self.tris {
            if tri.nz * way <= 1.0 - 1e-6 || (tri.z_hi - tri.z_lo) > 1e-4 {
                continue;
            }
            if (tri.z_lo - s).abs() > z_tol && (tri.z_hi - s).abs() > z_tol {
                continue;
            }
            if point_near_tri_2d(c, tri.p[0].0, tri.p[1].0, tri.p[2].0, margin) {
                return true;
            }
        }
        false
    }

    /// Follows a held disc up (`way = 1.0`) or down (`way = -1.0`) until it reaches `least`,
    /// splits/joins a branch, ends in air/solid, or hits a limit/unresolved transition
    fn follow(&mut self, from: Disc, way: f64) -> Result<(Vec<Disc>, End), ShapeError> {
        let mut out = vec![from];
        let mut segs = Vec::new();
        let mut next_segs = Vec::new();
        let max_ds = self.max_step();
        let mut steps = 0usize;
        loop {
            check_budget()?;
            let d = out[out.len() - 1];
            if d.w >= self.least - 1e-9 {
                return Ok((out, End::Arrives));
            }
            if way < 0.0 && d.s <= self.floor + 2e-5 {
                return Ok((out, End::Lands));
            }
            if steps >= self.limits.max_steps || (d.s - from.s).abs() >= self.limits.max_reach {
                return Ok((out, End::Unknown));
            }
            steps += 1;

            self.load(d.c, d.s, 0.5 * self.least);
            self.cut_into(d.s, &mut segs);
            let v = Self::drift(&segs, &d);
            let v_len = v.len();
            let v = if v_len > 30.0 { v * (30.0 / v_len) } else { v };
            let mut ds = (0.25 * d.w / v.len().max(0.05)).clamp(1e-4, max_ds);
            // stop just before any nearby mesh vertex where the slope can jump
            for tri in &self.tris {
                for &(xy, z) in &tri.p {
                    let h = (z - d.s) * way;
                    if h > 1e-3 && h - 1e-5 < ds && xy.distance_to(d.c) < 0.5 * d.w + 0.1 {
                        ds = h - 1e-5;
                    }
                }
            }
            let ds = ds.max(2e-5);
            let mut ds = if way < 0.0 {
                ds.min((d.s - self.floor).max(1e-5))
            } else {
                ds
            };

            let crit = if d.enclosed { 1e-4 } else { CRITICAL };
            let go = |me: &mut Self, step: f64| -> DiscOutcome {
                let nc = d.c + v * (way * step);
                let ns = d.s + way * step;
                match me.settle_verified(nc, ns, crit) {
                    DiscOutcome::Outside => match me.regain_same_branch(d, ns, 0.5 * d.w + step) {
                        DiscOutcome::Held { disc, is_floor } if disc.w <= d.w + 4.0 * step => {
                            DiscOutcome::Held { disc, is_floor }
                        }
                        DiscOutcome::Unresolved => DiscOutcome::Unresolved,
                        _ => DiscOutcome::Outside,
                    },
                    other => other,
                }
            };
            let mut n = go(self, ds);
            loop {
                match n {
                    DiscOutcome::Held { is_floor: true, .. } => {
                        return Ok((out, End::Arrives));
                    }
                    DiscOutcome::Wide(_) => {
                        if ds > 1e-4 {
                            ds *= 0.5;
                            n = go(self, ds);
                            continue;
                        }
                        if self.least - d.w <= 0.03 * self.least || self.least - d.w <= 10.0 * ds {
                            return Ok((out, End::Arrives));
                        }
                        let (nc, ns) = (d.c + v * (way * ds), d.s + way * ds);
                        self.load(nc, ns, 0.5 * self.least);
                        self.cut_into(ns, &mut next_segs);
                        let end = classify_jump(&segs, &next_segs, d, way, ds, self.inside(nc, ns));
                        return Ok((out, end));
                    }
                    DiscOutcome::Held {
                        disc: far,
                        is_floor: false,
                    } => {
                        if ds <= 1e-4 {
                            if far.w - d.w > 0.03 * self.least && far.w - d.w > 10.0 * ds {
                                let (nc, ns) = (d.c + v * (way * ds), d.s + way * ds);
                                self.load(nc, ns, 0.5 * self.least);
                                self.cut_into(ns, &mut next_segs);
                                let end = classify_jump(
                                    &segs,
                                    &next_segs,
                                    d,
                                    way,
                                    ds,
                                    self.inside(nc, ns),
                                );
                                return Ok((out, end));
                            }
                            out.push(far);
                            break;
                        }
                        let m = go(self, 0.5 * ds);
                        if let DiscOutcome::Held {
                            disc: mid,
                            is_floor: false,
                        } = m
                            && (mid.w - 0.5 * (d.w + far.w)).abs() <= 5e-3 * self.least
                            && mid.w < self.least
                        {
                            out.push(mid);
                            out.push(far);
                            break;
                        }
                        ds *= 0.5;
                        n = m;
                    }
                    DiscOutcome::Outside if ds > 2e-5 => {
                        ds *= 0.5;
                        n = go(self, ds);
                    }
                    DiscOutcome::Outside => {
                        // a hanging rib can graze the face of its support without landing on it
                        let across = d.along.left();
                        let next_c = d.c + v * (way * ds);
                        let next_s = d.s + way * (ds + 1e-5);
                        self.load(next_c, next_s, 0.5 * self.least);
                        self.cut_into(next_s, &mut next_segs);
                        let solid_at = |p: V2| {
                            self.inside(p, next_s)
                                && !next_segs.is_empty()
                                && Self::radius(&next_segs, p) > 1e-4
                        };
                        if solid_at(next_c) {
                            return Ok((out, End::Lands));
                        }
                        // one flank can rest on a ledge. At a saddle the center enters air
                        // between two branches that continue on opposite sides
                        let [left, right] = [-1.0, 1.0].map(|side| {
                            [0.25, 0.45]
                                .into_iter()
                                .any(|f| solid_at(next_c + across * (side * d.w * f)))
                        });
                        let split = left && right && !self.inside(next_c, next_s);
                        if (left || right) && !split {
                            return Ok((out, End::Lands));
                        }
                        let cap_s = d.s + way * ds;
                        self.load(d.c, cap_s, 0.5 * self.least);
                        let has_cap = self.has_cap_face(d.c, cap_s, way, d.w);
                        let end = if !has_cap && is_vanishing(&out, d) {
                            End::Vanishes
                        } else {
                            End::Cap(d.w)
                        };
                        return Ok((out, end));
                    }
                    DiscOutcome::Unresolved if ds > 2e-5 => {
                        ds *= 0.5;
                        n = go(self, ds);
                    }
                    DiscOutcome::Unresolved => {
                        return Ok((out, End::Unknown));
                    }
                }
            }
        }
    }

    /// Recovers a settled disc at height `s` strictly on boundary segments belonging to the same
    /// branch (`d.contacts` or immediately adjacent to `d.c` within `far`)
    fn regain_same_branch(&mut self, d: Disc, s: f64, far: f64) -> DiscOutcome {
        self.load(d.c, s, 0.5 * self.least);
        let mut segs = std::mem::take(&mut self.segs_buf);
        let mut local = std::mem::take(&mut self.local_buf);
        self.cut_into(s, &mut segs);
        let near_sq = (2.0 * far + 0.01) * (2.0 * far + 0.01);
        local.clear();
        for &g in &segs {
            if dist_sq(d.c, g.a, g.b) <= near_sq {
                local.push(g);
            }
        }
        let mut best: Option<(f64, V2)> = None;
        let far_sq = far * far;
        // prefer segments matching the tracked boundary sheets before falling back to immediate
        // adjacent faces when a smooth curved wall steps across a facet edge
        for same_sheet_only in [true, false] {
            for g in &local {
                if same_sheet_only && g.sheet != d.contacts[0] && g.sheet != d.contacts[1] {
                    continue;
                }
                let q0 = near(d.c, g.a, g.b);
                let d0 = q0 - d.c;
                if d0.dot(d0) >= far_sq {
                    continue;
                }
                let e = g.b - g.a;
                let el = e.len();
                if el == 0.0 {
                    continue;
                }
                // solid lies strictly on the LEFT of `a -> b`
                let inward = e.left() * (1.0 / el);
                for q in [q0, g.a, g.b, (g.a + g.b) * 0.5] {
                    let dq = q - d.c;
                    if dq.dot(dq) >= far_sq {
                        continue;
                    }
                    for t in [1e-5, 1e-3] {
                        let p = q + inward * t;
                        let r = Self::radius(&local, p);
                        if r > 1e-7 && best.is_none_or(|b| r > b.0) && self.inside(p, s) {
                            best = Some((r, p));
                        }
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        self.segs_buf = segs;
        self.local_buf = local;
        match best {
            Some((_, p)) => self.disc(p, s),
            None => DiscOutcome::Outside,
        }
    }

    /// Loads a larger cut without evicting the smaller mesh used for tracking
    fn expanded_cut(
        &mut self,
        first: Disc,
        reach: f64,
        segs: &mut Vec<Seg>,
        faces: &mut Vec<(Triangle, usize)>,
    ) -> Coverage {
        let saved = std::mem::take(&mut self.tris);
        let previous = std::mem::take(&mut self.coverage);
        self.load(first.c, first.s, reach);
        self.cut_into(first.s, segs);
        self.tris = saved;
        faces.clear();
        faces.extend(segs.iter().enumerate().map(|(i, g)| (g.face, i)));
        faces.sort_unstable_by_key(|&(face, _)| face);
        std::mem::replace(&mut self.coverage, previous)
    }

    /// Checks the boundary at the midpoint even after the walk leaves the original cut
    fn width_at(
        &mut self,
        c: V2,
        s: f64,
        coverage: Coverage,
        segs: &[Seg],
        nearby: &mut LocalCut,
    ) -> f64 {
        let point = self.place(c, s);
        let radius = (0.5 * self.least).min(self.solid_diag + 0.1);
        if coverage.covers(point, radius) {
            return 2.0 * Self::radius(segs, c);
        }
        if !nearby.coverage.covers(point, radius) {
            self.load(c, s, self.least);
            self.cut_into(s, &mut nearby.segments);
            nearby.coverage = self.coverage;
        }
        2.0 * Self::radius(&nearby.segments, c)
    }

    /// Exact boundary-geometry check for whether `first` sits inside an acute 2D corner (where two
    /// boundary chains meet at a zero-width vertex with no blunt cap):
    /// - corners opening at `>= OPENS` into wide material return `CornerResolution::Wide`,
    /// - corners peaking at an enclosed incenter (or widening at `>= OPENS` into a body) return
    ///   `CornerResolution::Body`,
    /// - slow thin blades (`< OPENS`) that eventually reach `least` return the canonical disc one
    ///   layer (`SKIN`) inside the sharp apex so their width is rotation- and seed-invariant
    fn resolve_2d_corner(&mut self, first: Disc) -> Result<CornerResolution, ShapeError> {
        self.load(first.c, first.s, 0.5 * self.least);
        let mut segs = Vec::new();
        self.cut_into(first.s, &mut segs);
        let mut coverage = self.coverage;
        if segs.is_empty() {
            return Ok(CornerResolution::Keep);
        }
        let r0 = 0.5 * first.w;
        let pull = Self::pull(&segs, first.c, r0, 0.02 * r0 + 1e-7);
        // an enclosed incenter (3+ contacts surrounding origin, e.g. a small triangle) is already
        // at its widest local circle and is never a 2D corner tip
        if pull.enclosed {
            return Ok(CornerResolution::Keep);
        }
        let Some((seg_a, seg_b)) = pull.pair else {
            return Ok(CornerResolution::Keep);
        };
        let initial_reach =
            (self.least / OPENS).min(self.solid_diag) + self.least.min(self.solid_diag);
        let mut face_map: Vec<(Triangle, usize)> =
            segs.iter().enumerate().map(|(i, g)| (g.face, i)).collect();
        face_map.sort_unstable_by_key(|&(face, _)| face);
        let lookup = |map: &[(Triangle, usize)], face: Triangle| -> Option<usize> {
            map.binary_search_by_key(&face, |&(f, _)| f)
                .ok()
                .map(|pos| map[pos].1)
        };

        let max_tip_arc = (2.0 * self.least / 0.005)
            .min(self.solid_diag)
            .max(20.0 * first.w);
        let mut expanded_once = false;
        let face_a = segs[seg_a].face;
        let face_b = segs[seg_b].face;
        let mut pairs = [(face_a, face_b), (face_b, face_a)];
        let mut pi = 0usize;
        while pi < pairs.len() {
            check_budget()?;
            let (start_face, end_face) = pairs[pi];
            let (Some(start_idx), Some(end_idx)) =
                (lookup(&face_map, start_face), lookup(&face_map, end_face))
            else {
                pi += 1;
                continue;
            };
            let s0 = segs[start_idx];
            let e0 = s0.b - s0.a;
            let e0_len = e0.len();
            if e0_len <= 1e-12 {
                pi += 1;
                continue;
            }
            let sign = if e0.dot(first.along) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let toward_end = first.along * sign;

            // walk the exact 2D boundary loop via `next_face` from `start_idx` to `end_idx`
            let mut chain = vec![start_idx];
            let mut cur = start_idx;
            let mut arc = 0.0;
            let mut reached = false;
            let mut hit_unloaded = false;
            for _ in 0..2048 {
                let Some(next) = lookup(&face_map, segs[cur].next_face) else {
                    hit_unloaded = true;
                    break;
                };
                if next == start_idx {
                    break;
                }
                chain.push(next);
                if next == end_idx {
                    reached = true;
                    break;
                }
                arc += segs[next].a.distance_to(segs[next].b);
                if arc > max_tip_arc {
                    break;
                }
                cur = next;
            }
            if !reached && hit_unloaded && !expanded_once && !matches!(coverage, Coverage::Whole) {
                expanded_once = true;
                let extra = initial_reach.max(0.5 * self.least);
                coverage = self.expanded_cut(first, extra, &mut segs, &mut face_map);
                // retry from the first pair with the expanded local cut
                pairs = [(face_a, face_b), (face_b, face_a)];
                pi = 0;
                continue;
            }
            pi += 1;
            if !reached || chain.len() < 2 {
                continue;
            }

            // locate the apex vertex `V = segs[chain[m]].b` farthest along `toward_end`
            let mut apex_m = 0usize;
            let mut best_proj = f64::NEG_INFINITY;
            for m in 0..(chain.len() - 1) {
                let v = segs[chain[m]].b;
                let proj = (v - first.c).dot(toward_end);
                if proj > best_proj {
                    best_proj = proj;
                    apex_m = m;
                }
            }
            if best_proj <= 0.0 {
                continue;
            }
            let apex = segs[chain[apex_m]].b;
            if apex.distance_to(segs[chain[apex_m + 1]].a) > 1e-3 {
                continue;
            }

            // distinguish a sharp zero-width apex from a narrow blunt-capped 2D wedge (e.g. a
            // >= 8 deg bore exiting a block corner): every segment on both approaching chains
            // advances along `toward_end` for a sharp apex; if a cap connects them, check whether
            // the two side chains widen steadily at `>= OPENS` all the way to `Wide` (exact 2D
            // counterpart of a taper into air)
            let mut is_blunt = false;
            for &idx in &chain[..=apex_m] {
                let seg = segs[idx];
                let d = seg.b - seg.a;
                let l = d.len();
                if l > VANISHES && (d * (1.0 / l)).dot(toward_end) <= 0.25 {
                    is_blunt = true;
                    break;
                }
            }
            if !is_blunt {
                for &idx in &chain[(apex_m + 1)..] {
                    let seg = segs[idx];
                    let d = seg.a - seg.b;
                    let l = d.len();
                    if l > VANISHES && (d * (1.0 / l)).dot(toward_end) <= 0.25 {
                        is_blunt = true;
                        break;
                    }
                }
            }
            if is_blunt {
                let mut left_end = 0usize;
                while left_end < chain.len() {
                    let seg = segs[chain[left_end]];
                    let d = seg.b - seg.a;
                    let l = d.len();
                    if l > VANISHES && (d * (1.0 / l)).dot(toward_end) <= 0.25 {
                        break;
                    }
                    left_end += 1;
                }
                if left_end == 0 {
                    continue;
                }
                let left_m = left_end - 1;
                let mut right_m = chain.len();
                while right_m > left_m + 1 {
                    let seg = segs[chain[right_m - 1]];
                    let d = seg.a - seg.b;
                    let l = d.len();
                    if l > VANISHES && (d * (1.0 / l)).dot(toward_end) <= 0.25 {
                        break;
                    }
                    right_m -= 1;
                }
                if right_m <= left_m || right_m >= chain.len() {
                    continue;
                }
                let p_left = segs[chain[left_m]].b;
                let p_right = segs[chain[right_m]].a;
                let w_cap = p_left.distance_to(p_right);
                if w_cap >= self.least - 1e-6 {
                    continue;
                }
                let away = toward_end * -1.0;
                let u_max = (self.least / OPENS).min(self.solid_diag) + self.least;
                let left_face = segs[chain[left_m]].face;
                let right_face = segs[chain[right_m]].face;
                let (mut l_pts, l_trunc) = collect_chain_away(
                    &segs,
                    |f| lookup(&face_map, f),
                    chain[left_m],
                    true,
                    away,
                    u_max,
                );
                let (mut r_pts, r_trunc) = collect_chain_away(
                    &segs,
                    |f| lookup(&face_map, f),
                    chain[right_m],
                    false,
                    away,
                    u_max,
                );
                if (l_trunc || r_trunc) && !matches!(coverage, Coverage::Whole) {
                    let extra = (4.0 * initial_reach).min(24.0).min(self.solid_diag + 0.1);
                    coverage = self.expanded_cut(first, extra, &mut segs, &mut face_map);
                    if let (Some(li), Some(ri)) =
                        (lookup(&face_map, left_face), lookup(&face_map, right_face))
                    {
                        (l_pts, _) = collect_chain_away(
                            &segs,
                            |f| lookup(&face_map, f),
                            li,
                            true,
                            away,
                            u_max,
                        );
                        (r_pts, _) = collect_chain_away(
                            &segs,
                            |f| lookup(&face_map, f),
                            ri,
                            false,
                            away,
                            u_max,
                        );
                    }
                }
                if l_pts.len() < 2 || r_pts.len() < 2 {
                    continue;
                }
                let u_limit = chain_arc_length(&l_pts)
                    .min(chain_arc_length(&r_pts))
                    .min(u_max);
                if u_limit <= 0.05 {
                    continue;
                }
                let mut curve_2d = vec![(0.0, w_cap)];
                let mut nearby = LocalCut::default();
                let step = (0.1 * self.least).clamp(0.02, 0.05);
                let mut u = step;
                let mut reached_steady_wide = false;
                for _ in 0..512 {
                    check_budget()?;
                    let pl = point_along_chain(&l_pts, u);
                    let pr = point_along_chain(&r_pts, u);
                    let mid = (pl + pr) * 0.5;
                    if !self.inside(mid, first.s) {
                        break;
                    }
                    let w_mid = self.width_at(mid, first.s, coverage, &segs, &mut nearby);
                    if !w_mid.is_finite() {
                        break;
                    }
                    curve_2d.push((u, w_mid));
                    if w_mid >= self.least - 1e-6 {
                        if opens_steadily(&curve_2d, self.least, false)
                            && matches!(self.disc(mid, first.s), DiscOutcome::Wide(_))
                        {
                            reached_steady_wide = true;
                        }
                        break;
                    }
                    if u >= u_limit {
                        break;
                    }
                    u = (u + step).min(u_limit);
                }
                if reached_steady_wide {
                    return Ok(CornerResolution::Wide);
                }
                continue;
            }

            // walk the two boundary chains away from `apex` to measure the real 2D opening rate
            let away = toward_end * -1.0;
            let u_max = (self.least / 0.002).min(self.solid_diag).max(self.least);
            let left_face = segs[chain[apex_m]].face;
            let right_face = segs[chain[apex_m + 1]].face;
            let (mut l_pts, l_trunc) = collect_chain_away(
                &segs,
                |f| lookup(&face_map, f),
                chain[apex_m],
                true,
                away,
                u_max,
            );
            let (mut r_pts, r_trunc) = collect_chain_away(
                &segs,
                |f| lookup(&face_map, f),
                chain[apex_m + 1],
                false,
                away,
                u_max,
            );
            // if either chain hit the edge of the local loaded sphere before reaching `u_max`,
            // grow the search radius locally without permanently loading the whole solid
            if (l_trunc || r_trunc) && !matches!(coverage, Coverage::Whole) {
                let extra = (4.0 * initial_reach).min(24.0).min(self.solid_diag + 0.1);
                coverage = self.expanded_cut(first, extra, &mut segs, &mut face_map);
                if let (Some(li), Some(ri)) =
                    (lookup(&face_map, left_face), lookup(&face_map, right_face))
                {
                    (l_pts, _) =
                        collect_chain_away(&segs, |f| lookup(&face_map, f), li, true, away, u_max);
                    (r_pts, _) =
                        collect_chain_away(&segs, |f| lookup(&face_map, f), ri, false, away, u_max);
                }
            }
            if l_pts.len() < 2 || r_pts.len() < 2 {
                continue;
            }

            let u_limit = chain_arc_length(&l_pts)
                .min(chain_arc_length(&r_pts))
                .min(u_max);
            let u_first = apex.distance_to(first.c);
            if u_limit <= u_first * 0.5 {
                continue;
            }

            let mut u = u_first.max(0.02);
            let mut peak: Option<(f64, V2, f64)> = None;
            let mut prev_w = first.w;
            let mut reached_wide: Option<f64> = None;
            let mut nearby = LocalCut::default();
            for _ in 0..2048 {
                check_budget()?;
                let pl = point_along_chain(&l_pts, u);
                let pr = point_along_chain(&r_pts, u);
                let mid = (pl + pr) * 0.5;
                if self.inside(mid, first.s) {
                    let w_mid = self.width_at(mid, first.s, coverage, &segs, &mut nearby);
                    if w_mid.is_finite() {
                        if w_mid >= self.least - 1e-6 {
                            let dist = apex.distance_to(mid).max(1e-9);
                            if w_mid / dist >= OPENS - 1e-4
                                && matches!(self.disc(mid, first.s), DiscOutcome::Wide(_))
                            {
                                return Ok(CornerResolution::Wide);
                            }
                            reached_wide = Some(u);
                            break;
                        }
                        if peak.is_none_or(|p| w_mid > p.2) {
                            peak = Some((u, mid, w_mid));
                        }
                        if u > u_first + 0.05 && w_mid <= prev_w + 1e-4 {
                            break;
                        }
                        prev_w = prev_w.max(w_mid);
                    }
                }
                if u >= u_limit {
                    break;
                }
                let step = (0.5 * prev_w).clamp(0.02, 0.5);
                u = (u + step).min(u_limit);
            }

            if let Some(u_wide) = reached_wide {
                // slow thin blade (`least / u_wide < OPENS`): report the canonical disc one layer
                // (`SKIN`) inside the sharp apex so width is invariant to seed choice and Z turns
                let u_canon = SKIN.min(0.5 * u_wide);
                let c_canon =
                    (point_along_chain(&l_pts, u_canon) + point_along_chain(&r_pts, u_canon)) * 0.5;
                if c_canon.distance_to(first.c) > 1e-4
                    && self.inside(c_canon, first.s)
                    && let DiscOutcome::Held {
                        disc,
                        is_floor: false,
                    } = self.disc(c_canon, first.s)
                    && disc.w < self.least - ROUNDED
                {
                    return Ok(CornerResolution::Body(disc));
                }
                return Ok(CornerResolution::Keep);
            }

            if let Some((u_peak, m_peak, _w_peak)) = peak {
                // settle `m_peak` to the true local maximum (`1e-4`) so finite corner strands
                // (even < 8 deg) snap cleanly to their 3-contact incenter, while corners opening
                // at `>= OPENS` snap into wider body material or `Wide`
                match self.settle_verified(m_peak, first.s, 1e-4) {
                    DiscOutcome::Wide(_) => {
                        let dist = apex.distance_to(m_peak).max(1e-9);
                        if self.least / dist >= OPENS - 1e-4 {
                            return Ok(CornerResolution::Wide);
                        }
                        let u_canon = SKIN.min(0.5 * u_peak);
                        let c_canon = (point_along_chain(&l_pts, u_canon)
                            + point_along_chain(&r_pts, u_canon))
                            * 0.5;
                        if c_canon.distance_to(first.c) > 1e-4
                            && self.inside(c_canon, first.s)
                            && let DiscOutcome::Held {
                                disc,
                                is_floor: false,
                            } = self.disc(c_canon, first.s)
                            && disc.w < self.least - ROUNDED
                        {
                            return Ok(CornerResolution::Body(disc));
                        }
                    }
                    DiscOutcome::Held {
                        disc,
                        is_floor: false,
                    } if (disc.enclosed && disc.w > first.w + 1e-4)
                        || (disc.w > 1.05 * first.w && disc.w / u_peak >= OPENS - 1e-4) =>
                    {
                        return Ok(CornerResolution::Body(disc));
                    }
                    _ => {}
                }
            }
        }
        Ok(CornerResolution::Keep)
    }

    /// Exact boundary-geometry rib reach at one height: ray-casts against cut segments for the air
    /// exit and evaluates exact vertex-projection intervals for wide-wall entry (no fixed 0.04 mm
    /// stepping)
    fn rib_reach_at(&mut self, d: &Disc) -> Option<(f64, f64)> {
        let needed = LONGEST_RIB + self.least;
        self.load(d.c, d.s, needed);
        let mut segs = Vec::new();
        self.cut_into(d.s, &mut segs);
        if segs.is_empty() {
            return None;
        }
        let across = d.along.left();
        let half = 0.5 * self.least;
        let lat_limit = self.least + 0.1;

        let is_wide = |me: &mut Self, c: V2, way: f64, t: f64| -> bool {
            let across_wide =
                me.inside(c + across * half, d.s) && me.inside(c - across * half, d.s) && {
                    let back = c + d.along * (way * half);
                    me.inside(back, d.s) && 2.0 * Self::radius(&segs, back) >= me.least - 1e-6
                };
            if across_wide {
                return true;
            }
            match me.settle_verified(c, d.s, 0.01) {
                DiscOutcome::Wide(wc) => way * (wc - d.c).dot(d.along) >= (t - 1e-4).max(0.0),
                DiscOutcome::Held { disc, .. } => {
                    disc.w >= me.least - 1e-6
                        && way * (disc.c - d.c).dot(d.along) >= (t - 1e-4).max(0.0)
                }
                _ => false,
            }
        };

        let mut one = |way: f64| -> Option<(f64, bool)> {
            let dir = d.along * way;
            // exact ray-to-boundary air exit
            let mut hits: Vec<f64> = segs
                .iter()
                .filter_map(|g| ray_segment_hit(d.c, dir, g.a, g.b))
                .filter(|&t| t <= LONGEST_RIB)
                .collect();
            hits.sort_by(f64::total_cmp);
            let mut t_air: Option<f64> = None;
            for h in hits {
                if !self.inside(d.c + dir * (h + 1e-4), d.s) {
                    t_air = Some(h);
                    break;
                }
            }
            let t_limit = t_air.unwrap_or(LONGEST_RIB);

            // collect exact critical `t` knots from vertices of segments near the ray
            let mut knots = vec![0.0, t_limit];
            for g in &segs {
                for p in [g.a, g.b] {
                    let rel = p - d.c;
                    if rel.dot(across).abs() <= lat_limit {
                        let proj = rel.dot(dir);
                        if proj > 1e-6 && proj < t_limit - 1e-6 {
                            knots.push(proj);
                        }
                    }
                }
            }
            knots.sort_by(f64::total_cmp);
            knots.dedup_by(|a, b| (*a - *b).abs() < 1e-5);

            // check each vertex-free interval (both midpoint and end) for wide-wall entry before
            // hitting air
            let mut prev = 0.0;
            for &t in knots.iter().skip(1) {
                let end_t = if t_air.is_some() && (t - t_limit).abs() < 1e-7 {
                    (t - 1e-4).max(prev)
                } else {
                    t
                };
                if end_t <= prev + 1e-7 {
                    prev = t;
                    continue;
                }
                for probe_t in [0.5 * (prev + end_t), end_t] {
                    let c = d.c + dir * probe_t;
                    if self.inside(c, d.s) && is_wide(self, c, way, probe_t) {
                        let (mut lo, mut hi) = (prev, probe_t);
                        for _ in 0..16 {
                            let mid = 0.5 * (lo + hi);
                            let mc = d.c + dir * mid;
                            if self.inside(mc, d.s) && is_wide(self, mc, way, mid) {
                                hi = mid;
                            } else {
                                lo = mid;
                            }
                        }
                        return Some((0.5 * (lo + hi), false));
                    }
                }
                prev = t;
            }
            t_air.map(|a| (a, true))
        };

        match (one(1.0), one(-1.0)) {
            (Some((a, true)), Some((b, false))) if a + b <= LONGEST_RIB => Some((-b, a + b)),
            (Some((a, false)), Some((b, true))) if a + b <= LONGEST_RIB => Some((a, a + b)),
            _ => None,
        }
    }

    /// Boundary-owned fast cache lookup before settling, using the candidate's own coplanar sheet
    /// pair
    fn known_origin(&self, origin: ThinOrigin, c: V2, s: f64) -> Option<Verdict> {
        let ThinOrigin::Faces([fa, fb]) = origin else {
            return None;
        };
        let key = ordered_u32(self.sheet_id[fa], self.sheet_id[fb]);
        self.seen.get(&key)?.iter().find_map(|(a, b, v)| {
            if b.s <= a.s {
                return None;
            }
            let f = (s - a.s) / (b.s - a.s);
            if !(0.0..=1.0).contains(&f) {
                return None;
            }
            let mc = a.c + (b.c - a.c) * f;
            let mw = a.w + (b.w - a.w) * f;
            (mw > 0.02 && mc.distance_to(c) <= 0.1 * mw.min(0.05 * self.least)).then_some(*v)
        })
    }

    /// Exact boundary-owned cache lookup after settling `d`, keyed strictly by `d.contacts`
    fn known_disc(&self, d: &Disc) -> Option<Verdict> {
        self.seen.get(&d.contacts)?.iter().find_map(|(a, b, v)| {
            if b.s <= a.s {
                return None;
            }
            let f = (d.s - a.s) / (b.s - a.s);
            let hit = (0.0..=1.0).contains(&f)
                && (a.c + (b.c - a.c) * f).distance_to(d.c) < 0.02 * self.least
                && (a.w + (b.w - a.w) * f - d.w).abs() < 0.01 * self.least;
            hit.then_some(*v)
        })
    }

    fn record_track(&mut self, whole: &[Disc], v: Verdict) {
        for w in whole.windows(2) {
            let (a, b) = (w[0], w[1]);
            if b.s <= a.s {
                continue;
            }
            self.seen.entry(a.contacts).or_default().push((a, b, v));
            if b.contacts != a.contacts {
                self.seen.entry(b.contacts).or_default().push((a, b, v));
            }
        }
    }

    /// Recovers a verified disc strictly on `start.origin`'s own boundary faces within
    /// `start.heights` when `start.at` lands on a seam or vertex plane
    fn recover_origin(&mut self, start: &ThinStart, c: V2, s: f64) -> DiscOutcome {
        let [h_lo, h_hi] = start.heights;
        let nudges = [1e-4, -1e-4, 5e-4, -5e-4];
        for ds in nudges {
            let ns = s + ds;
            if ns <= h_lo || ns >= h_hi {
                continue;
            }
            match self.disc(c, ns) {
                DiscOutcome::Outside => {}
                other => return other,
            }
        }
        // check slightly inward from the candidate's own boundary faces at height `s`
        let origin_sheets: Vec<u32> = match start.origin {
            ThinOrigin::Faces([a, b]) => vec![self.sheet_id[a], self.sheet_id[b]],
            ThinOrigin::CornerFace {
                corner: [a, b],
                face,
            } => {
                vec![self.sheet_id[a], self.sheet_id[b], self.sheet_id[face]]
            }
            ThinOrigin::Section { face } => vec![self.sheet_id[face]],
        };
        self.load(c, s, 0.5 * self.least);
        let mut segs = Vec::new();
        self.cut_into(s, &mut segs);
        let mut best: Option<(f64, V2)> = None;
        let far_sq = 0.05 * 0.05;
        for g in &segs {
            if !origin_sheets.contains(&g.sheet) {
                continue;
            }
            let q = near(c, g.a, g.b);
            let dq = q - c;
            if dq.dot(dq) >= far_sq {
                continue;
            }
            let e = g.b - g.a;
            let el = e.len();
            if el == 0.0 {
                continue;
            }
            let inward = e.left() * (1.0 / el);
            for t in [1e-5, 1e-3] {
                let p = q + inward * t;
                let r = Self::radius(&segs, p);
                if r > 1e-7 && best.is_none_or(|b| r > b.0) && self.inside(p, s) {
                    best = Some((r, p));
                }
            }
        }
        match best {
            Some((_, p)) => self.disc(p, s),
            None => DiscOutcome::Outside,
        }
    }

    /// Classifies a kernel [`ThinStart`] carrying its boundary identity and valid height interval
    pub(super) fn verdict_start(&mut self, start: &ThinStart) -> Result<Verdict, ShapeError> {
        let d = start.at - self.o;
        let (c, s) = (v2(d.dot(self.x), d.dot(self.y)), d.dot(self.n));
        if let Some(v) = self.known_origin(start.origin, c, s) {
            return Ok(v);
        }
        let outcome = match self.disc(c, s) {
            DiscOutcome::Outside => self.recover_origin(start, c, s),
            DiscOutcome::Unresolved => {
                // retry once with a tiny height nudge inside `start.heights` in case `s` fell on
                // a degenerate mesh vertex plane
                let [h_lo, h_hi] = start.heights;
                let mut retried = DiscOutcome::Unresolved;
                for ds in [1e-4, -1e-4] {
                    let ns = s + ds;
                    if ns > h_lo && ns < h_hi {
                        let o = self.disc(c, ns);
                        if matches!(o, DiscOutcome::Wide(_) | DiscOutcome::Held { .. }) {
                            retried = o;
                            break;
                        }
                    }
                }
                retried
            }
            other => other,
        };
        match outcome {
            DiscOutcome::Held { is_floor: true, .. } | DiscOutcome::Wide(_) => Ok(Verdict::Wide),
            // verified no solid material between `start.origin`'s own walls (e.g. occluded pair)
            DiscOutcome::Outside => Ok(Verdict::Wide),
            DiscOutcome::Unresolved => Ok(Verdict::Unknown),
            DiscOutcome::Held {
                disc,
                is_floor: false,
            } => self.judge_settled(disc),
        }
    }

    /// Classifies a confirmed interior cut point from `Cut::narrower_in`
    pub(super) fn verdict_cut(&mut self, at: V3) -> Result<Verdict, ShapeError> {
        let d = at - self.o;
        let (c, s) = (v2(d.dot(self.x), d.dot(self.y)), d.dot(self.n));
        let mut outcome = self.disc(c, s);
        if matches!(outcome, DiscOutcome::Outside | DiscOutcome::Unresolved) {
            for ds in [1e-4, -1e-4] {
                let o = self.disc(c, s + ds);
                if matches!(o, DiscOutcome::Held { .. } | DiscOutcome::Wide(_)) {
                    outcome = o;
                    break;
                }
            }
        }
        match outcome {
            DiscOutcome::Held { is_floor: true, .. } | DiscOutcome::Wide(_) => Ok(Verdict::Wide),
            DiscOutcome::Outside | DiscOutcome::Unresolved => Ok(Verdict::Unknown),
            DiscOutcome::Held {
                disc,
                is_floor: false,
            } => self.judge_settled(disc),
        }
    }

    /// Resolves any 2D sharp corner once up front, then builds and classifies an immutable
    /// [`Profile`] exactly once (never re-climbing or reclassifying after verdict)
    fn judge_settled(&mut self, mut first: Disc) -> Result<Verdict, ShapeError> {
        if first.w >= self.least - ROUNDED {
            return Ok(Verdict::Wide);
        }
        if let Some(v) = self.known_disc(&first) {
            return Ok(v);
        }
        let cr = self.resolve_2d_corner(first)?;
        match cr {
            CornerResolution::Wide => {
                return Ok(Verdict::Wide);
            }
            CornerResolution::Body(body) => {
                if body.w >= self.least - ROUNDED {
                    return Ok(Verdict::Wide);
                }
                first = body;
                if let Some(v) = self.known_disc(&first) {
                    return Ok(v);
                }
            }
            CornerResolution::Keep => {}
        }
        if self.tracks_used >= self.limits.max_tracks {
            return Ok(Verdict::Unknown);
        }
        self.tracks_used += 1;
        let (verdict, whole) = self.build_and_classify(first)?;
        self.record_track(&whole, verdict);
        Ok(verdict)
    }

    fn build_and_classify(&mut self, first: Disc) -> Result<(Verdict, Vec<Disc>), ShapeError> {
        let (mut up_discs, mut up_end) = self.follow(first, 1.0)?;
        let (mut down_discs, mut down_end) = self.follow(first, -1.0)?;

        // if a vertical track starting in an unbroken region walks into a sharp >= OPENS 2D
        // breakout corner (e.g. a horizontal bore breaking out of a wall partway down), trim the
        // branch at the first height where the 2D corner opens into wide material (`End::Opens`)
        for (branch, end) in [
            (&mut up_discs, &mut up_end),
            (&mut down_discs, &mut down_end),
        ] {
            if *end != End::Unknown
                && branch.len() >= 2
                && let Some((min_idx, min_d)) = branch
                    .iter()
                    .enumerate()
                    .skip(1)
                    .min_by(|a, b| a.1.w.total_cmp(&b.1.w))
                && min_d.w < first.w - 1e-4
                && matches!(self.resolve_2d_corner(*min_d)?, CornerResolution::Wide)
            {
                let (mut lo, mut hi) = (0usize, min_idx);
                while lo + 1 < hi {
                    let mid = (lo + hi) / 2;
                    if matches!(self.resolve_2d_corner(branch[mid])?, CornerResolution::Wide) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                branch.truncate(lo + 1);
                *end = End::Opens;
            }
        }

        // reclassify a landing that is actually closing to zero into air ahead (e.g. a saddle)
        for (all, end) in [
            (&mut up_discs, &mut up_end),
            (&mut down_discs, &mut down_end),
        ] {
            if *end == End::Lands && all.len() > 1 {
                let d = all[all.len() - 1];
                let p = all[all.len() - 2];
                let h = d.s - p.s;
                let inv = 1.0 / h.abs().max(1e-12);
                let rate = (p.w - d.w) * inv;
                let ahead = (d.w / rate.max(1e-9)).min(SLIVER) + 1e-3;
                if d.s + h.signum() * ahead > self.floor
                    && (d.w < VANISHES || d.w <= SLIVER * rate)
                    && !self.inside(d.c + (d.c - p.c) * (inv * ahead), d.s + h.signum() * ahead)
                {
                    *end = End::Vanishes;
                }
            }
        }

        // a flat or blunt foot resting on the print bed (`z < HALF_LAYER`) lands on the bed; a
        // sharp zero-width point (`Vanishes`, such as a cube on its corner or a tiny sphere) stays
        // `Vanishes`
        let mut on_bed = false;
        let bed = |me: &Self, d: Disc| me.is_level && me.place(d.c, d.s).z < HALF_LAYER;
        if let Some(&last_down) = down_discs.last()
            && bed(self, last_down)
        {
            if matches!(down_end, End::Cap(_) | End::Opens) {
                down_end = End::Lands;
                on_bed = true;
            } else if down_end == End::Lands {
                on_bed = true;
            }
        }
        if let Some(&last_up) = up_discs.last()
            && bed(self, last_up)
            && matches!(up_end, End::Cap(_) | End::Opens)
        {
            up_end = End::Lands;
        }

        let mut whole: Vec<Disc> = down_discs
            .iter()
            .rev()
            .chain(up_discs.iter().skip(1))
            .copied()
            .collect();

        // ensure exact samples at one layer inside air ends and at `HALF_LAYER` on the bed
        if whole.len() >= 2 && up_end != End::Unknown && down_end != End::Unknown {
            let low = whole[0].s;
            let high = whole[whole.len() - 1].s;
            let mut targets = Vec::new();
            if up_end.is_air() && high - low >= SKIN {
                targets.push(high - SKIN);
            }
            if down_end.is_air() && high - low >= SKIN {
                targets.push(low + SKIN);
            }
            if on_bed && low < HALF_LAYER && high > HALF_LAYER {
                targets.push(HALF_LAYER);
            }
            for target in targets {
                if !whole.iter().any(|d| (d.s - target).abs() < 5e-4) {
                    let idx = whole.partition_point(|d| d.s < target);
                    if idx > 0 && idx < whole.len() {
                        let (a, b) = (whole[idx - 1], whole[idx]);
                        let f = ((target - a.s) / (b.s - a.s)).clamp(0.0, 1.0);
                        let guess = a.c + (b.c - a.c) * f;
                        if let DiscOutcome::Held {
                            disc: exact,
                            is_floor: false,
                        } = self.disc(guess, target)
                        {
                            whole.insert(idx, exact);
                        }
                    }
                }
            }
        }

        let least = self.least;
        let profile = Profile {
            discs: &whole,
            down: down_end,
            up: up_end,
            start: first,
            on_bed,
        };
        let verdict = profile.classify(least, |discs| {
            let mut max_reach = 0.0_f64;
            let mut saw_any = false;
            let mut last_s = f64::NEG_INFINITY;
            for d in discs.iter().filter(|d| d.w < least - 1e-6) {
                if (d.s - last_s).abs() < 1e-6 {
                    continue;
                }
                last_s = d.s;
                let rr = self.rib_reach_at(d);
                match rr {
                    Some((_, r)) if r < LONGEST_RIB => {
                        saw_any = true;
                        max_reach = max_reach.max(r);
                    }
                    _ => return None,
                }
            }
            saw_any.then_some(max_reach)
        });
        Ok((verdict, whole))
    }
}

/// Distinguishes a sideways opening (`End::Opens`) from a solid join (`End::Lands`) across a
/// sudden width jump: if every contact of `d` remains on the boundary in the next cut (allowing for
/// each segment's own exact horizontal drift `v_q * way * ds`) while the center stays inside, no
/// new solid joined and the stroke opened sideways
fn classify_jump(
    segs: &[Seg],
    next_segs: &[Seg],
    d: Disc,
    way: f64,
    ds: f64,
    next_inside: bool,
) -> End {
    let limit_sq = (0.51 * d.w + 1e-7) * (0.51 * d.w + 1e-7);
    let held = segs
        .iter()
        .filter_map(|g| {
            let q = near(d.c, g.a, g.b);
            let diff = d.c - q;
            if diff.dot(diff) > limit_sq {
                return None;
            }
            let e = g.b - g.a;
            let l = e.len();
            let t = if l > 0.0 { (q - g.a).len() / l } else { 0.0 };
            let v_q = g.va + (g.vb - g.va) * t;
            Some((q, q + v_q * (way * ds)))
        })
        .all(|(q, q_next)| {
            Follow::radius(next_segs, q).min(Follow::radius(next_segs, q_next)) <= 8.0 * ds
        });
    if next_inside && held {
        End::Opens
    } else {
        End::Lands
    }
}

/// Collects polyline points along a cut boundary chain leaving an apex vertex in direction `away`
/// up to arc length `u_max`, returning `(points, truncated_at_unloaded_boundary)`
fn collect_chain_away(
    segs: &[Seg],
    lookup: impl Fn(Triangle) -> Option<usize>,
    start_idx: usize,
    walk_prev: bool,
    away: V2,
    u_max: f64,
) -> (Vec<V2>, bool) {
    let mut pts = Vec::new();
    let mut cur = start_idx;
    let first_pt = if walk_prev { segs[cur].b } else { segs[cur].a };
    pts.push(first_pt);
    let mut arc = 0.0;
    let mut truncated = false;
    for _ in 0..2048 {
        let seg = segs[cur];
        let (from, to) = if walk_prev {
            (seg.b, seg.a)
        } else {
            (seg.a, seg.b)
        };
        let d = to - from;
        let l = d.len();
        if l > VANISHES && (d * (1.0 / l)).dot(away) < -0.1 {
            break;
        }
        pts.push(to);
        arc += l;
        if arc >= u_max {
            break;
        }
        let next_face = if walk_prev {
            seg.prev_face
        } else {
            seg.next_face
        };
        let Some(next) = lookup(next_face) else {
            truncated = true;
            break;
        };
        if next == start_idx {
            break;
        }
        cur = next;
    }
    (pts, truncated)
}

fn chain_arc_length(pts: &[V2]) -> f64 {
    pts.windows(2).map(|w| w[0].distance_to(w[1])).sum()
}

fn point_along_chain(pts: &[V2], mut dist: f64) -> V2 {
    for w in pts.windows(2) {
        let l = w[0].distance_to(w[1]);
        if dist <= l || l <= 1e-12 {
            let t = if l > 1e-12 {
                (dist / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return w[0] + (w[1] - w[0]) * t;
        }
        dist -= l;
    }
    *pts.last().unwrap()
}

/// Whether the track is closing directly to zero at its last disc `d`
fn is_vanishing(out: &[Disc], d: Disc) -> bool {
    if d.w < VANISHES {
        return true;
    }
    if out.len() < 2 {
        return false;
    }
    let p = out[out.len() - 2];
    let ds = (d.s - p.s).abs();
    if ds <= 1e-12 {
        return false;
    }
    let rate = (p.w - d.w) / ds;
    rate > 0.0 && d.w <= SLIVER * rate
}
