//! Lines of drawings on round faces: outlines that fit, and paths that go around the part or off it

use bloodcad_kernel::{
    Curve, DetailError, DetailErrorKind, Loop, Path, ShapeError, Skin, V2, V3, Wire, v2,
};

use super::{Host, SkinCase, SkinVerdict, Unbuilt, Wall};
use crate::dice::Dice;

/// How far a wire may lie from the surface and from its drawing, in mm
const WIRE_SLACK: f64 = 3e-5;

/// The longest curve, in radii of the wall, that surely fits in 10,000 pieces
const LONG: f64 = 1000.0;

/// Steps along each curve of a drawing, for a start of the search for its nearest place
const STEPS: u32 = 400;

/// A wall, the outlines of a drawing that fits on it, and a path that may be much longer
#[derive(Clone, Debug)]
pub struct WireCase {
    /// The wall
    pub wall: Wall,
    /// Outlines around the place
    pub loops: Vec<Loop>,
    /// A path of one to four curves from a place nearby
    pub path: Path,
}

/// Some curves, one after the other, with their corners this far from the origin at most
fn wander(d: &mut Dice, far: f64) -> Result<Path, ShapeError> {
    let mut path = Path::start(v2(0.1 * d.between(-far, far), 0.1 * d.between(-far, far)))?;
    for _ in 0..1 + d.pick(4) {
        let mut spot = || -> V2 {
            let x = d.between(-far, far);
            v2(x, d.between(-far, far))
        };
        let (a, b, to) = (spot(), spot(), spot());
        match d.pick(3) {
            0 => path.line_to(to)?,
            1 => path.arc_through(a, to)?,
            _ => path.cubic_to(a, b, to)?,
        };
    }
    Ok(path)
}

impl WireCase {
    /// The case of a seed
    pub fn new(host: Host, seed: u64) -> Result<Self, Unbuilt> {
        let SkinCase {
            wall,
            shape,
            dice: mut d,
            ..
        } = SkinCase::new(host, seed)?;
        let far = d.between(0.3, 4.0) * wall.reach;
        let path = wander(&mut d, far).map_err(|_| Unbuilt::Undrawn)?;
        Ok(Self {
            loops: shape.loops().cloned().collect(),
            path,
            wall,
        })
    }

    /// The skin that everything goes on
    pub fn on(&self) -> Result<Skin, DetailError> {
        Ok(self.wall.part.skin_at(self.wall.at, self.wall.up)?)
    }
}

/// How far a Boolean moved an end of a curve off its own line, which leaves the drawing that vague
fn vague_by(curve: Curve) -> f64 {
    // an end is a stored point, and the formula holds right beside it
    let beside = [(0.0, f64::EPSILON), (1.0, 1.0 - f64::EPSILON)];
    beside
        .map(|(end, near)| (curve.at(end) - curve.at(near)).len())
        .into_iter()
        .fold(0.0, f64::max)
}

/// A curve of a drawing where it lies on the surface, also beyond the end of the face
struct LaidCurve<'a> {
    on: &'a Skin,
    curve: Curve,
    /// Places along it in even steps
    net: Vec<V3>,
    /// The longest way between two of them
    step: f64,
    /// How vague it is
    vague: f64,
}

impl<'a> LaidCurve<'a> {
    fn new(on: &'a Skin, curve: Curve) -> Self {
        let net: Vec<V3> = (0..=STEPS)
            .map(|i| on.place(curve.at(f64::from(i) / f64::from(STEPS)), 0.0))
            .collect();
        let step = net
            .windows(2)
            .map(|w| w[0].distance_to(w[1]))
            .fold(0.0, f64::max);
        Self {
            on,
            curve,
            net,
            step,
            vague: vague_by(curve),
        }
    }

    /// The distance to a place past what is vague, or endless if it is clearly more than a step
    fn gap(&self, p: V3) -> f64 {
        let far: Vec<f64> = self.net.iter().map(|q| q.distance_to(p)).collect();
        let last = far.len() - 1;
        let is_low = |i: usize| {
            let around = [i.saturating_sub(1), (i + 1).min(last)];
            far[i] <= self.step + self.vague + WIRE_SLACK
                && around.iter().all(|&k| far[i] <= far[k])
        };
        // a curve that crosses itself comes close more than once
        (0..=STEPS)
            .filter(|&i| is_low(i as usize))
            .map(|i| self.gap_near(p, i) - self.vague)
            .fold(f64::INFINITY, f64::min)
    }

    /// The least distance within a step of a place of the net
    fn gap_near(&self, p: V3, i: u32) -> f64 {
        let share = |i: u32| f64::from(i.min(STEPS)) / f64::from(STEPS);
        let gap = |t: f64| self.on.place(self.curve.at(t), 0.0).distance_to(p);
        let (mut low, mut high) = (share(i.saturating_sub(1)), share(i + 1));
        for _ in 0..50 {
            let third = (high - low) / 3.0;
            if gap(low + third) < gap(high - third) {
                high -= third;
            } else {
                low += third;
            }
        }
        gap(0.5 * (low + high))
    }
}

/// What is wrong with a wire that follows some curves
fn wire_fault(host: Host, on: &Skin, curves: &[Curve], w: &Wire) -> Option<String> {
    // not by the point under a place: past the end of a barrel that is one at its end, while the
    // surface goes on straight
    let laid: Vec<LaidCurve> = curves.iter().map(|&c| LaidCurve::new(on, c)).collect();
    for c in w.curves() {
        for i in 0..20 {
            let p = c.at((f64::from(i) + 0.5) / 20.0);
            let off = laid.iter().map(|l| l.gap(p)).fold(f64::INFINITY, f64::min);
            // a gap without a number is a fault as well
            let is_on = off <= WIRE_SLACK;
            if !is_on {
                return Some(format!("lies {off} mm off its drawing at {p:?}"));
            }
        }
    }
    let wanted: f64 = curves.iter().map(|c| c.length()).sum();
    // these two unroll without a stretch
    let is_even = matches!(host, Host::Tube | Host::Funnel);
    let off = (w.length() - wanted).abs();
    if is_even && off > 1e-4 * wanted.max(1.0) {
        return Some(format!("is {} mm long and not {wanted}", w.length()));
    }
    None
}

/// Whether the outline of a drawing comes back as itself
fn outline_fault(on: &Skin, l: &Loop, w: &Wire) -> Option<String> {
    if !w.is_closed() {
        return Some("is open".into());
    }
    let vague = l.curves().iter().copied().map(vague_by).fold(0.0, f64::max);
    w.curves().iter().find_map(|c| {
        let p = c.at(0.35);
        // on a ball or a barrel the drawing can be 1.25 times as large as the surface
        let off = l.nearest(on.point(p)).distance;
        (off > 1.25 * WIRE_SLACK + vague)
            .then(|| format!("misses its drawing by {off} mm at {p:?}"))
    })
}

/// Lays lines on a random wall and looks at places along them
pub(super) fn wire_judge(seed: u64) -> SkinVerdict {
    let mut v = SkinVerdict::default();
    let host = Host::ALL[(seed % 4) as usize];
    let case = match WireCase::new(host, seed) {
        Ok(case) => case,
        Err(Unbuilt::NoWall(e)) => {
            v.faults.push(format!("the wall fails with {e}"));
            return v;
        }
        Err(Unbuilt::Undrawn | Unbuilt::Unmoved) => return v,
    };
    let on = match case.on() {
        Ok(on) => on,
        Err(e) => {
            v.faults.push(format!("the wall has no skin: {e}"));
            return v;
        }
    };
    for l in &case.loops {
        match l.on_skin(&on) {
            Ok(w) => {
                let fault =
                    wire_fault(host, &on, l.curves(), &w).or_else(|| outline_fault(&on, l, &w));
                v.faults.extend(fault.map(|f| format!("an outline {f}")));
            }
            // all of the drawing lies near the place
            Err(e) => v.faults.push(format!("an outline fails: {e}")),
        }
    }
    match case.path.on_skin(&on) {
        Ok(w) => {
            let fault = wire_fault(host, &on, case.path.curves(), &w);
            v.faults.extend(fault.map(|f| format!("a path {f}")));
            v.is_built = v.faults.is_empty();
        }
        Err(e) => {
            let is_long = case
                .path
                .curves()
                .iter()
                .any(|c| c.length() > LONG * case.wall.radius);
            // a long path can leave a ball, or meet the tip of a cone. A tube takes any
            let may_fail = match host {
                Host::Tube => false,
                Host::Funnel => matches!(
                    e.kind,
                    DetailErrorKind::OverlapsItself | DetailErrorKind::TooDeep
                ),
                Host::Shell | Host::Bulge => e.kind == DetailErrorKind::TooSteep,
            };
            let is_too_long = is_long && e.kind == DetailErrorKind::TooFine;
            if !may_fail && !is_too_long {
                v.faults.push(format!("a path fails: {e}"));
            }
            v.refused = Some(e);
        }
    }
    v
}
