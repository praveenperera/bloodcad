//! Which corners and triangles are left once a file has rounded them

use std::mem::take;

use super::point_in_file;
use crate::ids::Id;
use crate::solid::Solid;
use crate::vector::V3;

/// The order in which [`join_in_file`] numbers the places
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceOrder {
    /// That of the points as they are given
    Given,
    /// That in which the triangles use them
    Used,
}

/// Triangles as a file holds them, with one number for each place
#[derive(Clone, Debug, PartialEq)]
pub struct JoinedInFile {
    /// The places that a triangle uses, each of them once
    pub points: Vec<V3>,
    /// Three different places for each triangle that is left
    pub triangles: Vec<[u32; 3]>,
    /// The number of each of them among those that were given
    pub kept: Vec<usize>,
}

/// Rounds points to 32 bits and gives those at one place one number
///
/// This is the only place that decides what rounding joins and what it takes away, so that every
/// file of a part has the same triangles. A triangle with two corners at one place covers nothing
/// and is left out. The edges beside it still meet, as it brought each of them there and back.
/// Points that differ stay apart, since moving them would hide a gap
///
/// Whether the triangles close, or lie on one line with three different corners, is not asked here.
/// Panics when a triangle names a point that is not given
pub fn join_in_file(
    points: impl IntoIterator<Item = V3>,
    triangles: impl IntoIterator<Item = [u32; 3]>,
    order: PlaceOrder,
) -> JoinedInFile {
    let rounded: Vec<V3> = points.into_iter().map(point_in_file).collect();
    let first = first_at_place(&rounded);
    let (mut named, mut kept) = (Vec::new(), Vec::new());
    for (k, t) in triangles.into_iter().enumerate() {
        let [a, b, c] = t.map(|p| first[p as usize]);
        if a != b && b != c && c != a {
            named.push([a, b, c]);
            kept.push(k);
        }
    }
    let places: Vec<u32> = match order {
        PlaceOrder::Given => {
            let mut is_used = vec![false; rounded.len()];
            for &p in named.iter().flatten() {
                is_used[p as usize] = true;
            }
            let used = (0..).zip(is_used).filter(|&(_, is_used)| is_used);
            used.map(|(p, _)| p).collect()
        }
        PlaceOrder::Used => {
            let mut is_new = vec![true; rounded.len()];
            let used = named.iter().flatten().copied();
            used.filter(|&p| take(&mut is_new[p as usize])).collect()
        }
    };
    let mut numbers = vec![0; rounded.len()];
    for (number, &p) in (0..).zip(&places) {
        numbers[p as usize] = number;
    }
    JoinedInFile {
        points: places.iter().map(|&p| rounded[p as usize]).collect(),
        triangles: named
            .into_iter()
            .map(|t| t.map(|p| numbers[p as usize]))
            .collect(),
        kept,
    }
}

impl Solid {
    /// Its triangles as a file holds them, as [`join_in_file`] gives them
    pub fn joined_in_file(&self, order: PlaceOrder) -> JoinedInFile {
        let number = |h| u32::try_from(self.corners()[h].row()).expect("a point has 32 bits");
        let triangles = self.triangles().map(|t| t.sides().map(number));
        join_in_file(self.points().iter().copied(), triangles, order)
    }
}

/// Tells whether two rounded numbers are the same
pub(super) fn bits(x: f64) -> u32 {
    (x as f32).to_bits()
}

/// For each point the first one at its place
fn first_at_place(rounded: &[V3]) -> Vec<u32> {
    // sorted, as a table with a hash for each point takes longer and more room
    let mut spots: Vec<([u32; 3], u32)> = rounded
        .iter()
        .map(|p| [p.x, p.y, p.z].map(bits))
        .zip(0..)
        .collect();
    spots.sort_unstable();
    let mut first: Vec<u32> = (0..).take(rounded.len()).collect();
    for same in spots.chunk_by(|a, b| a.0 == b.0) {
        for &(_, p) in same {
            first[p as usize] = same[0].1;
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::{JoinedInFile, PlaceOrder, join_in_file};
    use crate::vector::{ORIGIN, v3};

    #[test]
    fn what_rounding_puts_into_one_place_becomes_one_point() {
        let points = [
            // nobody uses this one
            v3(7.0, 7.0, 7.0),
            v3(1.0, 0.0, 0.0),
            v3(-0.0, 0.0, 0.0),
            v3(0.0, 2.0, 0.0),
            // rounded onto the corner before it
            v3(0.0, 2.0 + 1e-9, 0.0),
            // the next number of a file
            v3(0.0, 2.000_000_238_418_579, 0.0),
            v3(0.0, 0.0, 0.0),
        ];
        let triangles = [[3, 2, 1], [3, 4, 1], [5, 6, 1]];
        let joined = |order| join_in_file(points, triangles, order);
        let (x, y) = (v3(1.0, 0.0, 0.0), v3(0.0, 2.0, 0.0));
        let far = v3(0.0, 2.000_000_238_418_579, 0.0);
        assert_eq!(
            joined(PlaceOrder::Given),
            JoinedInFile {
                points: vec![x, ORIGIN, y, far],
                triangles: vec![[2, 1, 0], [3, 1, 0]],
                kept: vec![0, 2],
            }
        );
        assert_eq!(
            joined(PlaceOrder::Used),
            JoinedInFile {
                points: vec![y, ORIGIN, x, far],
                triangles: vec![[0, 1, 2], [3, 1, 2]],
                kept: vec![0, 2],
            }
        );
    }
}
