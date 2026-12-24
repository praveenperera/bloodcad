//! Feet of blocks whose walls end close to a corner of their slab

use std::f64::consts::PI;

use bloodcad_kernel::trig::{atan2, cos, sin};
use bloodcad_kernel::{Affine, EdgeError, ShapeError, Solid, V3, v3};

use super::{CaseError, EdgeCase, EdgeWork, block_at};
use crate::dice::Dice;

/// What else is rounded or beveled in the same step as the foot of a block
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtherCorner {
    /// Nothing
    None,
    /// Two edges of another post, which meet at a miter under the slab
    Below,
    /// A second wall of the block, which meets the first
    OwnEdge,
}

/// The edge of a wall, as the way out of it and how far from the middle it stands
#[derive(Clone, Copy, Debug)]
struct FootLine {
    x: f64,
    y: f64,
    far: f64,
    size: f64,
}

/// A block on a slab, and what the work on its feet has to give
#[derive(Clone, Debug)]
pub struct SlabFoot {
    /// The block on its slab
    pub case: EdgeCase,
    lines: Vec<FootLine>,
    /// Each wall alone on a wide floor
    alone: Vec<EdgeCase>,
    /// The post under the slab alone
    below: Option<EdgeCase>,
}

impl FootLine {
    fn new(way: f64, through: V3, size: f64) -> Self {
        let (x, y) = (cos(way), sin(way));
        Self {
            x,
            y,
            far: x * through.x + y * through.y,
            size,
        }
    }

    fn ahead(&self, x: f64, y: f64) -> f64 {
        self.x * x + self.y * y - self.far
    }

    /// All that lies behind the line, from the slab up to `top`
    fn block(&self, top: f64) -> Result<Solid, ShapeError> {
        let center = v3(self.far - 200.0, 0.0, 0.5 * top);
        block_at(v3(400.0, 300.0, top), center)?
            .moved(Affine::turn_z(atan2(self.y, self.x) * 180.0 / PI))
    }
}

/// The feet of 25 blocks
pub fn slab_feet(
    seed: u64,
    other: OtherCorner,
    is_flat: bool,
) -> Result<Vec<SlabFoot>, ShapeError> {
    let mut d = Dice::new(seed);
    (0..25)
        .map(|i| slab_foot(&mut d, i, other, is_flat))
        .collect()
}

fn slab_foot(
    d: &mut Dice,
    i: usize,
    other: OtherCorner,
    is_flat: bool,
) -> Result<SlabFoot, ShapeError> {
    let slab = block_at(v3(80.0, 80.0, 5.0), v3(0.0, 0.0, -2.5))?;
    let above = block_at(v3(80.0, 80.0, 14.0), v3(0.0, 0.0, 7.0))?;
    let floor = block_at(v3(400.0, 400.0, 5.0), v3(0.0, 0.0, -2.5))?;
    let one = d.between(0.5, 3.0);
    let sizes: [f64; 4] = std::array::from_fn(|_| if is_flat { one } else { d.between(0.5, 3.0) });
    // the wall begins on the side at y = 40, up to 6 mm from the corner at x = -40, or leans the
    // other way there
    let lean = d.between(10.0, 80.0);
    let a = (180.0 + lean) * PI / 180.0;
    let start = d.between(0.3, 6.0);
    let begin = v3(start - 40.0, 40.0, 0.0);
    let mut lines = vec![FootLine::new(a, begin, sizes[0])];
    // along the wall, away from where it begins
    let along = v3(-lines[0].y, lines[0].x, 0.0);
    // the wall ends at one of the two sides across
    let long = ((80.0 - start) / along.x).min(80.0 / along.y.abs());
    let bend = d.between(5.0, 0.7 * long);
    let mut places = vec![begin + along * (0.5 * long)];
    if other == OtherCorner::OwnEdge {
        // the second wall does not turn back to the side at y = 40
        let b = a + d.between(35.0, (150.0 - lean).min(100.0)) * PI / 180.0;
        let at = begin + along * bend;
        let l = FootLine::new(b, at, sizes[1]);
        lines.push(l);
        places = vec![
            begin + along * (0.5 * bend),
            v3(at.x - 1.5 * l.y, at.y + 1.5 * l.x, 0.0),
        ];
    }
    let mut block = above;
    for l in &lines {
        block = block.intersect(&l.block(14.0)?)?;
    }
    let mut solid = slab.union(&block)?;
    let work_of = |radii: &[f64]| {
        if is_flat {
            EdgeWork::Flat(one)
        } else {
            EdgeWork::Each(radii.to_vec())
        }
    };
    let alone = lines
        .iter()
        .map(|l| {
            Ok(EdgeCase {
                name: "one wall".into(),
                solid: floor.union(&l.block(20.0)?)?,
                places: vec![v3(l.x * l.far, l.y * l.far, 0.0)],
                work: if is_flat {
                    EdgeWork::Flat(l.size)
                } else {
                    EdgeWork::Round(l.size)
                },
            })
        })
        .collect::<Result<_, ShapeError>>()?;
    let mut radii: Vec<f64> = lines.iter().map(|l| l.size).collect();
    let mut below = None;
    if other == OtherCorner::Below {
        let post = block_at(v3(8.0, 8.0, 14.0), v3(10.0, 5.0, -12.0))?;
        let feet = [v3(6.0, 5.0, -5.0), v3(10.0, 1.0, -5.0)];
        below = Some(EdgeCase {
            name: "the post below".into(),
            solid: slab.union(&post)?,
            places: feet.to_vec(),
            work: work_of(&sizes[2..]),
        });
        solid = solid.union(&post)?;
        places.extend(feet);
        radii.extend(&sizes[2..]);
    }
    Ok(SlabFoot {
        case: EdgeCase {
            name: format!("block {i}, start {start}, sizes {radii:?}"),
            solid,
            places,
            work: work_of(&radii),
        },
        lines,
        alone,
        below,
    })
}

impl SlabFoot {
    /// Whether there is room for the work: a corner of the slab in front of the block needs one of
    /// the walls to be farther away than the work there
    pub fn has_room(&self) -> bool {
        [(-40.0, 40.0), (40.0, 40.0), (40.0, -40.0), (-40.0, -40.0)]
            .into_iter()
            .filter(|&(x, y)| !self.lines.iter().all(|l| l.ahead(x, y) < 1e-6))
            .all(|(x, y)| {
                self.lines
                    .iter()
                    .any(|l| l.ahead(x, y) > 1.05 * l.size + 0.05)
            })
    }

    /// What is wrong with the result
    ///
    /// The right shape has each wall alone on a wide floor, and is then cut to the size of the slab
    pub fn faults(&self, made: &Result<Solid, CaseError>) -> Result<Vec<String>, CaseError> {
        let m = match made {
            Ok(m) => m,
            Err(CaseError::Edge(EdgeError::NoRoom(_))) if !self.has_room() => return Ok(Vec::new()),
            Err(e) => return Ok(vec![e.to_string()]),
        };
        let mut right = block_at(v3(80.0, 80.0, 19.0), v3(0.0, 0.0, 4.5))?;
        for case in &self.alone {
            right = right.intersect(&case.made()?)?;
        }
        let mut expected = right.volume();
        if let Some(post) = &self.below {
            // without the slab, which is in both
            expected += post.made()?.volume() - 80.0 * 80.0 * 5.0;
        }
        let s = &self.case.solid;
        let mut out = Vec::new();
        let off = m.volume() - expected;
        let gain = expected - s.volume();
        if off.is_nan() || off.abs() >= 0.01 * gain + 1e-3 {
            out.push(format!("off by {off} of {gain}"));
        }
        // up to 0.02 mm in the middle of a triangle count as facets, which is three times as much at
        // one of its corners
        let (was, now) = (s.bounds(), m.bounds());
        if (now.low - was.low).len() > 0.065 || (now.high - was.high).len() > 0.065 {
            out.push(format!("grows to {now:?}"));
        }
        Ok(out)
    }
}
