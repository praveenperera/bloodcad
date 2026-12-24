//! Roofs over random outlines
//!
//! A surface over the whole outline that is level at its edge, whose every part rises at one slope
//! away from a side, is the roof. So the judge looks at the slope of each triangle and at the side
//! where its plane ends

use std::f64::consts::TAU;

use bloodcad_kernel::trig::{cos, sin, tan};
use bloodcad_kernel::{Drawing, Loop, Profile, Solid, Tolerance, V2, V3, extrude, v2};

use super::EditedVerdict;
use crate::dice::Dice;

/// A roof with the outline under it
pub(super) struct Roofed {
    loops: Vec<Vec<V2>>,
    degrees: f64,
    /// A thin plate of the same outline, for its area
    pub(super) floor: Solid,
    pub(super) made: Result<Solid, String>,
}

/// Points around a center at random distances. Its sides cannot cross
fn star(d: &mut Dice, near: f64, far: f64) -> Vec<V2> {
    let n = 3 + d.pick(10);
    (0..n)
        .map(|i| {
            let angle = TAU * (i as f64 + d.between(0.1, 0.9)) / n as f64;
            let r = d.between(near, far);
            v2(r * cos(angle), r * sin(angle))
        })
        .collect()
}

impl Roofed {
    pub(super) fn of(seed: u64) -> Option<Self> {
        let mut d = Dice::new(seed);
        let outer = star(&mut d, 6.0, 20.0);
        let has_hole = d.pick(2) == 0;
        let mut hole = star(&mut d, 0.5, 2.5);
        hole.reverse();
        let degrees = d.between(5.0, 80.0);
        let mut loops = vec![outer];
        if has_hole {
            loops.push(hole);
        }
        let mut curves = loops.iter().map(|l| Loop::polygon(l).ok());
        let outline = curves.next()??;
        let holes = curves.collect::<Option<Vec<_>>>()?;
        let profile = Profile::with_holes(outline, holes).ok()?;
        let floor = extrude(&profile, 1.0, Tolerance::STANDARD).ok()?;
        let made = Drawing::from(profile).roof(degrees, Tolerance::STANDARD);
        Some(Self {
            loops,
            degrees,
            floor,
            made: made.map_err(|e| e.to_string()),
        })
    }

    pub(super) fn judged(&self) -> EditedVerdict {
        let made = match &self.made {
            Ok(made) => made,
            Err(why) => return EditedVerdict::refused(why),
        };
        let mut v = EditedVerdict::default();
        v.check_soundness("roof", made);
        let slope = tan(self.degrees * TAU / 360.0);
        let sides: Vec<(V2, V2)> = self
            .loops
            .iter()
            .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
            .collect();
        let mut covered = 0.0;
        for t in made.places() {
            let normal = (t[1] - t[0]).cross(t[2] - t[0]);
            if normal.z < 0.0 {
                let is_floor = t.iter().all(|p| p.z.abs() < 1e-9);
                if !is_floor {
                    v.faults.push("a slope that hangs over".into());
                }
                continue;
            }
            covered += normal.z / 2.0;
            v.samples += 1;
            // a sliver between two places that met knows no slope
            if normal.len() < 1e-4 {
                continue;
            }
            // the plane of a triangle rises from the line of one side
            let rises_from = |&(a, b): &(V2, V2)| {
                let along = (b - a) * (1.0 / (b - a).len());
                let height = |p: V3| along.cross(v2(p.x, p.y) - a) * slope;
                t.iter()
                    .all(|&p| (height(p) - p.z).abs() < 1e-5 * (1.0 + slope))
            };
            if !sides.iter().any(rises_from) {
                v.faults
                    .push(format!("no side for the slope at {:?}", t[0]));
            }
        }
        let share = covered / self.floor.volume() - 1.0;
        if share.abs() > 1e-9 {
            v.faults
                .push(format!("the slopes cover {share} more than the outline"));
        }
        v.faults.truncate(3);
        v
    }
}
