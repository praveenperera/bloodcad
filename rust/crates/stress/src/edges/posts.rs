//! Posts with rounded uprights, a round at the foot and one around the top

use std::f64::consts::PI;

use bloodcad_kernel::trig::{cos, sin, tan};
use bloodcad_kernel::{
    Affine, EdgeError, EdgeRound, FilletRoom, InspectError, RoundOptions, ShapeError, Solid,
    Tolerance, V3, cylinder, v3,
};

use super::{CaseError, block_at};
use crate::dice::Dice;

/// What a round adds on each mm of a wall for a radius of 1
const BESIDE_WALL: f64 = 1.0 - PI / 4.0;
/// What it adds on each radian that it turns around a corner
const AROUND_CORNER: f64 = 5.0 / 6.0 - PI / 4.0;

/// The outline of a post: the line of each wall, and where they meet
#[derive(Clone, Debug)]
pub struct PostPlan {
    /// The middle of the foot of each upright
    corners: Vec<V3>,
    /// A place at the foot of each wall
    walls: Vec<V3>,
    body: Solid,
}

/// The rounds of a post
#[derive(Clone, Copy, Debug)]
pub struct Softened {
    /// The radius of the uprights, or less where there is no room for it
    pub upright: f64,
    /// The radius of the foot
    pub foot: f64,
    /// The radius around the top, as a share of that of the uprights
    pub top: Option<f64>,
}

/// A post with its rounds, made at once and one after the other
#[derive(Clone, Debug)]
pub struct SoftPost {
    /// What it is, for a report
    pub name: String,
    /// The post with rounded uprights
    pub bare: Solid,
    /// All rounds at once
    pub at_once: Result<Solid, EdgeError>,
    /// The uprights first
    pub after: Result<Solid, EdgeError>,
    /// What the rounds of the foot and the top add in mm³
    gain: f64,
    /// How far facets may be off that
    slack: f64,
}

impl PostPlan {
    /// A post with `n` flat walls `half` away from its middle, or a round one with `n` flats if
    /// `bow` is its radius
    pub fn new(n: usize, half: f64, bow: Option<f64>, turn: f64) -> Result<Self, ShapeError> {
        let step = 2.0 * PI / (if n == 1 { 2 } else { n }) as f64;
        let options = RoundOptions {
            at: v3(0.0, 0.0, -4.0),
            ..RoundOptions::default()
        };
        let mut body = cylinder(bow.unwrap_or(4.0 * half), 16.0, options)?;
        let mut corners = Vec::new();
        let mut walls = Vec::new();
        let away = bow.map_or_else(|| half * tan(0.5 * step), |r| (r * r - half * half).sqrt());
        for i in 0..n {
            let a = turn + i as f64 * step;
            let (x, y) = (v3(cos(a), sin(a), 0.0), v3(0.0 - sin(a), cos(a), 0.0));
            let beside = block_at(v3(200.0, 200.0, 200.0), v3(100.0 + half, 0.0, 0.0))?;
            body = body.cut(&beside.moved(Affine::turn_z(a * 180.0 / PI))?)?;
            walls.push(x * half);
            corners.push(x * half + y * away);
            if let Some(r) = bow {
                corners.push(x * half + y * (0.0 - away));
                // the middle of the round side that follows, which no round of an upright reaches
                let round = a + if n == 1 { PI } else { 0.5 * step };
                walls.push(v3(cos(round), sin(round), 0.0) * r);
            }
        }
        Ok(Self {
            corners,
            walls,
            body,
        })
    }

    /// Rounds the uprights, the foot and the top
    pub fn softened(&self, wanted: Softened) -> Result<SoftPost, CaseError> {
        let slab = block_at(v3(60.0, 60.0, 8.0), v3(0.0, 0.0, -4.0))?;
        let s = slab.union(&self.body)?;
        let tolerance = Tolerance::STANDARD;
        let edges = |s: &Solid, places: &[V3], z: f64| {
            let lifted: Vec<V3> = places.iter().map(|&p| p + v3(0.0, 0.0, z)).collect();
            s.edges_at(&lifted)
        };
        let up = edges(&s, &self.corners, 6.0)?;
        // between two flats there may be less room
        let upright = match s.fillet_room(&up, wanted.upright, tolerance)? {
            FilletRoom::Enough => wanted.upright,
            FilletRoom::Limited { radius, .. } => 0.9 * radius,
        };
        let foot = wanted.foot;
        let top = wanted.top.map(|share| share * upright);
        let bare = s.fillet(&up, upright, tolerance)?;
        let around = top_outline(&bare, 12.0);
        // the exact shape: beside each wall a piece of a groove, and around all corners together one
        // full turn
        let mut gain =
            BESIDE_WALL * foot * foot * around + 2.0 * PI * AROUND_CORNER * foot * foot * foot;
        let later = |s: &Solid| {
            let mut rounds = vec![EdgeRound {
                edges: edges(s, &self.walls, 0.0)?,
                radius: foot,
            }];
            if let Some(radius) = top {
                rounds.push(EdgeRound {
                    edges: edges(s, &self.walls, 12.0)?,
                    radius,
                });
            }
            Ok::<_, InspectError>(rounds)
        };
        let mut all = vec![EdgeRound {
            edges: up,
            radius: upright,
        }];
        all.extend(later(&s)?);
        if let Some(t) = top {
            gain -= BESIDE_WALL * t * t * around - 2.0 * PI * AROUND_CORNER * t * t * t;
        }
        let after = if top.is_some() {
            bare.fillet_each(&later(&bare)?, tolerance)
        } else {
            bare.fillet(&edges(&bare, &self.walls, 0.0)?, foot, tolerance)
        };
        // the facets of the grooves lie up to 0.01 mm above the exact round, which is 1.6 times as
        // wide as its radius
        let slack = 0.01
            * (1.6 * (foot * around + 7.0 * foot * foot) + top.map_or(0.0, |t| 1.6 * t * around));
        Ok(SoftPost {
            name: format!("upright {upright} foot {foot}"),
            at_once: s.fillet_each(&all, tolerance),
            after,
            bare,
            gain,
            slack,
        })
    }
}

impl SoftPost {
    /// What is wrong with the two results
    pub fn faults(&self) -> Vec<String> {
        [("at once", &self.at_once), ("after", &self.after)]
            .into_iter()
            .filter_map(|(how, made)| {
                let off = match made {
                    Ok(m) => m.volume() - self.bare.volume() - self.gain,
                    Err(e) => return Some(format!("{} {how}: {e}", self.name)),
                };
                let is_right =
                    off.abs() <= self.slack && made.as_ref().is_ok_and(|m| m.euler() == 2);
                (!is_right).then(|| format!("{} {how}: off by {off} of {}", self.name, self.gain))
            })
            .collect()
    }
}

/// How long the outline of a solid is at its flat top
fn top_outline(s: &Solid, z: f64) -> f64 {
    let mut sum = 0.0;
    for t in s.triangles() {
        if s.normal(t).unit().z > 0.5 {
            continue;
        }
        let [a, b, c] = s.triangle(t);
        for (a, b) in [(a, b), (b, c), (c, a)] {
            if (a.z - z).abs() < 1e-9 && (b.z - z).abs() < 1e-9 {
                sum += (b - a).len();
            }
        }
    }
    sum
}

/// Twelve posts of any outline, turned by any angle, some with a round at the top
pub fn mixed_posts(seed: u64) -> Result<Vec<SoftPost>, CaseError> {
    let mut d = Dice::new(seed);
    (0..12)
        .map(|_| {
            let is_round = d.pick(2) == 1;
            let n = if is_round { 1 + d.row(3) } else { 3 + d.row(4) };
            let half = d.between(4.0, 7.0);
            let turn = d.between(0.0, 2.0 * PI);
            let bow = is_round.then(|| d.between(1.1, 1.6) * half);
            let plan = PostPlan::new(n, half, bow, turn)?;
            let upright = d.between(0.2, 0.8 * half);
            let foot = d.between(0.3, 8.0);
            let top = (d.pick(2) == 1).then(|| d.between(0.2, 0.95));
            let mut made = plan.softened(Softened { upright, foot, top })?;
            made.name = format!(
                "{n} walls, round {is_round}, half {half}, turn {turn}: {}",
                made.name
            );
            Ok(made)
        })
        .collect()
}
