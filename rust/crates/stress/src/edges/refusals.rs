//! Rounds and flats that are mostly too large, to see what a refusal says

use bloodcad_kernel::{ChamferSize, FilletStop, LargestEdge, ShapeError};

use super::corners::{CornerShape, flat_edges, middles};
use super::{EdgeCase, EdgeWork};
use crate::dice::Dice;

/// Sizes of 1 to 16 mm on some edges of shapes of some 30 mm
#[derive(Clone, Debug)]
pub struct Asks {
    shape: CornerShape,
    dice: Dice,
}

impl Asks {
    /// The cases of a seed, which never end
    pub fn new(shape: CornerShape, seed: u64) -> Self {
        Self {
            shape,
            dice: Dice::new(seed),
        }
    }

    fn ask(&mut self) -> Result<EdgeCase, ShapeError> {
        let d = &mut self.dice;
        let solid = self.shape.build(d, 30.0)?.moved(d.turn())?;
        let all = middles(&flat_edges(&solid));
        // one edge, a few, or now and then all of them
        let first = d.row(all.len());
        let mut places = vec![all[first]];
        let share = d.pick(8);
        for (i, &p) in all.iter().enumerate() {
            if i != first && share > 2 && (share == 7 || d.pick(6) == 0) {
                places.push(p);
            }
        }
        let r = d.between(4.0, 16.0);
        let radii: Vec<f64> = places.iter().map(|_| d.between(1.0, 12.0)).collect();
        let work = match d.pick(4) {
            0 => EdgeWork::Round(r),
            1 => EdgeWork::Flat(r),
            2 => EdgeWork::Varying(vec![
                FilletStop {
                    share: 0.0,
                    radius: radii[0],
                },
                FilletStop {
                    share: 1.0,
                    radius: r,
                },
            ]),
            _ => EdgeWork::Each(radii),
        };
        Ok(EdgeCase {
            name: format!("{} edges with {work:?}", places.len()),
            solid,
            places,
            work,
        })
    }
}

impl Iterator for Asks {
    type Item = Result<EdgeCase, ShapeError>;

    fn next(&mut self) -> Option<Self::Item> {
        Some(self.ask())
    }
}

impl EdgeWork {
    /// The work that a refusal names in place of this one, or `None` where it names none
    ///
    /// Fails if that is not less than what was asked for
    pub fn instead(&self, largest: LargestEdge) -> Result<Option<Self>, String> {
        let odd = || Err(format!("{largest:?} is not less than {self:?}"));
        Ok(Some(match (self, largest) {
            (_, LargestEdge::NotFound | LargestEdge::Unsure) => return Ok(None),
            (&Self::Round(r), LargestEdge::Radius { radius, asked })
                if radius < r && asked == r =>
            {
                Self::Round(radius)
            }
            (&Self::Flat(r), LargestEdge::Chamfer { size, .. }) => match size {
                ChamferSize::Even(on) if on < r => Self::Flat(on),
                _ => return odd(),
            },
            (Self::Each(radii), LargestEdge::InPlaceOf { asked, radius })
                if radius < asked && radii.contains(&asked) =>
            {
                let less = |&r: &f64| if r == asked { radius } else { r };
                Self::Each(radii.iter().map(less).collect())
            }
            (Self::Each(radii), LargestEdge::Every(share)) if share < 1.0 => {
                Self::Each(radii.iter().map(|r| r * share).collect())
            }
            (Self::Varying(stops), LargestEdge::Every(share)) if share < 1.0 => {
                let slim = |s: &FilletStop| FilletStop {
                    radius: s.radius * share,
                    ..*s
                };
                Self::Varying(stops.iter().map(slim).collect())
            }
            _ => return odd(),
        }))
    }
}
