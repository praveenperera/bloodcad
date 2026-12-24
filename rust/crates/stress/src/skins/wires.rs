//! Lines of drawings on round faces: outlines that fit, and paths that go around the part or off it

use bloodcad_kernel::{
    Curve, DetailError, DetailErrorKind, Loop, Path, ShapeError, Skin, V2, Wire, v2,
};

use super::{Host, SkinCase, SkinVerdict, Unbuilt, Wall};
use crate::dice::Dice;

/// How far a wire may lie from the surface and from its drawing, in mm
const WIRE_SLACK: f64 = 3e-5;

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

/// What is wrong with a wire that follows some curves
fn wire_fault(host: Host, on: &Skin, curves: &[Curve], w: &Wire) -> Option<String> {
    for c in w.curves() {
        for i in 0..20 {
            let p = c.at((f64::from(i) + 0.5) / 20.0);
            let off = on.place(on.point(p), 0.0).distance_to(p);
            if off > WIRE_SLACK {
                return Some(format!("lies {off} mm off the surface at {p:?}"));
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
    w.curves().iter().find_map(|c| {
        let p = c.at(0.35);
        // on a ball or a barrel the drawing can be 1.25 times as large as the surface
        let off = l.nearest(on.point(p)).distance;
        (off > 1.25 * WIRE_SLACK).then(|| format!("misses its drawing by {off} mm at {p:?}"))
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
            // a long path can leave a ball, or meet the tip of a cone. A tube takes any
            let may_fail = match host {
                Host::Tube => false,
                Host::Funnel => matches!(
                    e.kind,
                    DetailErrorKind::OverlapsItself | DetailErrorKind::TooDeep
                ),
                Host::Shell | Host::Bulge => e.kind == DetailErrorKind::TooSteep,
            };
            if !may_fail {
                v.faults.push(format!("a path fails: {e}"));
            }
            v.refused = Some(e);
        }
    }
    v
}
