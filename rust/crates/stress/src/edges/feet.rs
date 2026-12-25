//! Feet of posts whose walls lean

use std::f64::consts::PI;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{Affine, Axis, Direction, ORIGIN, ShapeError, Solid, Tolerance, V3, v3};

use super::{CaseError, EdgeCase, EdgeWork, block_at};
use crate::dice::Dice;

/// What the work on the foot of a post does
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootWork {
    /// A round of its own for each wall
    Rounds,
    /// The same round for all
    Round,
    /// The same flat for all
    Flat,
    /// A flat that is wider on the slab
    Uneven,
}

/// A post on a slab, and what the work on its foot has to give
///
/// A post is what many wide blocks have in common, each with one of its walls. With rounds at the
/// foot this stays so: over a corner of the slab lies the lower one of the two rounds. So the post
/// is compared with what such blocks have in common after each has got its round alone
#[derive(Clone, Debug)]
pub struct Foot {
    /// The post, and the work on its foot
    pub case: EdgeCase,
    /// Each wall on a slab of its own, with the same work
    pub alone: Vec<EdgeCase>,
}

const POSTS: usize = 30;

/// The feet of a seed, on posts with 3 to 6 walls that lean by up to `lean` degrees
pub fn feet(seed: u64, work: FootWork, lean: f64) -> Result<Vec<Foot>, ShapeError> {
    let mut d = Dice::new(seed);
    (0..POSTS).map(|i| foot(&mut d, i, work, lean)).collect()
}

fn foot(d: &mut Dice, i: usize, work: FootWork, lean: f64) -> Result<Foot, ShapeError> {
    let slab = block_at(v3(80.0, 80.0, 5.0), v3(0.0, 0.0, -2.5))?;
    let above = block_at(v3(80.0, 80.0, 14.0), v3(0.0, 0.0, 7.0))?;
    let n = 3 + d.row(4);
    let turn = d.between(0.0, 360.0);
    // the direction out of each wall, and how far from the middle it stands on the slab
    let ways: Vec<f64> = (0..n)
        .map(|j| (turn + 360.0 * (j as f64 + d.between(-0.2, 0.2)) / n as f64) * PI / 180.0)
        .collect();
    let far: Vec<f64> = (0..n).map(|_| d.between(8.0, 9.5)).collect();
    let one = d.between(0.5, 3.0);
    let sizes: Vec<f64> = (0..n)
        .map(|_| {
            if work == FootWork::Rounds {
                d.between(0.5, 3.0)
            } else {
                one
            }
        })
        .collect();
    let mut post: Option<Solid> = None;
    let mut blocks = Vec::with_capacity(n);
    for (&way, &far) in ways.iter().zip(&far) {
        let around = Axis {
            through: ORIGIN,
            direction: Direction::Y,
        };
        let turned = Affine::turn_z(way * 180.0 / PI);
        let there = block_at(v3(200.0, 200.0, 200.0), v3(-100.0, 0.0, 0.0))?
            .moved(Affine::turn(d.between(-lean, lean), around))?
            .moved(Affine::shift(v3(far, 0.0, 0.0)))?
            .moved(turned)?;
        let wall = above.intersect(&there)?;
        // each wall alone on a slab of its own, which ends square to it far away from the post
        let floor = block_at(v3(300.0, 200.0, 5.0), v3(0.0, 0.0, -2.5))?.moved(turned)?;
        let room = block_at(v3(300.0, 200.0, 14.0), v3(0.0, 0.0, 7.0))?.moved(turned)?;
        blocks.push(floor.union(&room.intersect(&there)?)?);
        post = Some(match post {
            Some(post) => post.intersect(&wall)?,
            None => wall,
        });
    }
    let solid = slab.union(&post.expect("a post has walls"))?;
    // the corners of the foot, where the lines of two walls cross
    let corners: Vec<V3> = (0..n)
        .map(|j| {
            let before = (j + n - 1) % n;
            let (a, b, p, q) = (ways[before], ways[j], far[before], far[j]);
            let sine = sin(b - a);
            v3(
                (p * sin(b) - q * sin(a)) / sine,
                (q * cos(a) - p * cos(b)) / sine,
                0.0,
            )
        })
        .collect();
    let edges: Vec<V3> = (0..n)
        .map(|j| (corners[j] + corners[(j + 1) % n]) * 0.5)
        .collect();
    // the work for some walls, with a place on the slab in front of the first
    let work_on = |walls: &[usize]| match work {
        FootWork::Rounds if walls.len() > 1 => EdgeWork::Each(sizes.clone()),
        FootWork::Round | FootWork::Rounds => EdgeWork::Round(sizes[walls[0]]),
        FootWork::Flat => EdgeWork::Flat(one),
        FootWork::Uneven => {
            let way = ways[walls[0]];
            EdgeWork::Uneven {
                on: one,
                across: 0.6 * one,
                face: edges[walls[0]] + v3(5.0 * cos(way), 5.0 * sin(way), 0.0),
            }
        }
    };
    let name = format!("post {i} with {n} walls and {one} mm");
    let alone = blocks
        .into_iter()
        .enumerate()
        .map(|(j, solid)| EdgeCase {
            name: format!("{name}, wall {j} alone"),
            solid,
            places: vec![edges[j]],
            work: work_on(&[j]),
        })
        .collect();
    let every: Vec<usize> = (0..n).collect();
    let work = work_on(&every);
    Ok(Foot {
        case: EdgeCase {
            name,
            solid,
            places: edges,
            work,
        },
        alone,
    })
}

/// The most that a foot may add too much or too little, as a part of what it adds
const GAIN_OFF: f64 = 6e-3;

impl Foot {
    /// What is wrong with the result
    pub fn faults(&self, made: &Solid) -> Result<Vec<String>, CaseError> {
        let mut out = Vec::new();
        let s = &self.case.solid;
        // the facets of a foot and of the walls alone may differ. When that is all, they come
        // closer with finer facets
        let mut off = self.gain_off(made, Tolerance::STANDARD)?;
        if !is_near(off) {
            let fine = Tolerance::new(0.001, 5.0)?;
            off = self.gain_off(&self.case.made_to(fine)?, fine)?;
        }
        if !is_near(off) {
            out.push(format!("off by {off}"));
        }
        let (was, now) = (s.bounds(), made.bounds());
        if (now.low - was.low).len() + (now.high - was.high).len() > 0.05 {
            out.push(format!("grows to {now:?}"));
        }
        Ok(out)
    }

    /// How much too much a foot adds beside what the walls alone have in common, as a part of that
    fn gain_off(&self, made: &Solid, tolerance: Tolerance) -> Result<f64, CaseError> {
        let mut right = block_at(v3(80.0, 80.0, 19.0), v3(0.0, 0.0, 4.5))?;
        for case in &self.alone {
            right = right.intersect(&case.made_to(tolerance)?)?;
        }
        let (right, before) = (right.volume(), self.case.solid.volume());
        Ok((made.volume() - right) / (right - before))
    }
}

/// Never for a number that is none
fn is_near(off: f64) -> bool {
    off.abs() < GAIN_OFF
}
