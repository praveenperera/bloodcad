use super::{Weaving, part_fans};
use crate::ids::{Id, PointId, Side, Table};
use crate::vector::{V3, v3};

/// The model that Verus proves something about
#[path = "../../../../proofs/code/verus/sides.rs"]
mod model;

/// Numbers that look random and are the same in each run
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0 * 48271 % 2_147_483_647;
        self.0 as usize % most
    }
}

/// The sides of some triangles in random pairs, the fan of each side, and the number of fans
fn any_pairs(count: usize, dice: &mut Dice) -> (Vec<usize>, Vec<usize>, usize) {
    let mut open: Vec<usize> = (0..3 * count).collect();
    let mut pair = vec![0; 3 * count];
    while let Some(h) = open.pop() {
        let other = open.swap_remove(dice.below(open.len()));
        (pair[h], pair[other]) = (other, h);
    }
    let mut fan = vec![usize::MAX; 3 * count];
    let mut fans = 0;
    for h in 0..fan.len() {
        let mut k = h;
        while fan[k] == usize::MAX {
            fan[k] = fans;
            k = Side::new(pair[k]).after().row();
        }
        fans += usize::from(fan[h] == fans);
    }
    (pair, fan, fans)
}

#[test]
fn the_model_for_verus_gives_the_same_points_to_the_same_fans() {
    let mut dice = Dice(5);
    let mut shared = 0;
    for round in 0..3000 {
        let (pair, fan, fans) = any_pairs(2 * (1 + round % 9), &mut dice);
        // points that several fans share are loose, and so are a few others
        let count = 1 + dice.below(fans + 2);
        let of_fan: Vec<usize> = (0..fans).map(|_| dice.below(count)).collect();
        let users = |p: usize| of_fan.iter().filter(|&&q| q == p).count();
        shared += (0..count).filter(|&p| users(p) > 1).count();
        // the points behind the end of the list are loose too
        let known = (0..count).rfind(|&p| users(p) == 1).unwrap_or(0);
        let loose: Vec<bool> = (0..known)
            .map(|p| users(p) > 1 || dice.below(4) == 0)
            .collect();
        let mut corners: Vec<usize> = fan.iter().map(|&f| of_fan[f]).collect();
        let places: Vec<i64> = (0..count as i64).map(|p| 7 * p).collect();

        let mut own: Table<Side, PointId> = corners.iter().map(|&p| PointId::new(p)).collect();
        let points: Table<PointId, V3> = places.iter().map(|&x| v3(x as f64, 0.0, 0.0)).collect();
        let sides: Table<Side, Side> = pair.iter().map(|&h| Side::new(h)).collect();
        let marks: Table<PointId, bool> = loose.iter().copied().collect();
        let found = part_fans(&points, &mut own, &sides, &marks);
        let wanted = model::part_fans(&places, &mut corners, &pair, &loose);

        let own: Vec<usize> = own.iter().map(|p| p.row()).collect();
        assert_eq!(own, corners);
        let found: Vec<i64> = found.iter().map(|p| p.x as i64).collect();
        assert_eq!(found, wanted);
        assert_eq!(found.len(), fans);
    }
    assert!(shared > 1000, "only {shared} points had several fans");
}

/// The triangles of some closed bodies, some of which share points
fn any_bodies(dice: &mut Dice) -> Vec<[usize; 3]> {
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    let mut points = 0;
    for _ in 0..=dice.below(3) {
        let first = triangles.len();
        let corners = [[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]];
        triangles.extend(corners.map(|t| t.map(|p| points + p)));
        points += 4;
        for _ in 0..dice.below(6) {
            // a point more parts a triangle into three
            let t = first + dice.below(triangles.len() - first);
            let [a, b, c] = triangles[t];
            triangles[t] = [b, points, a];
            triangles.extend([[points, b, c], [c, a, points]]);
            points += 1;
        }
    }
    for _ in 0..dice.below(3) {
        let (one, other) = (dice.below(points), dice.below(points));
        let corners = triangles.iter_mut().flatten();
        corners.filter(|p| **p == other).for_each(|p| *p = one);
    }
    triangles
}

#[test]
fn the_model_for_verus_pairs_the_same_sides_and_refuses_the_same_surfaces() {
    let mut dice = Dice(3);
    let mut closed = 0;
    for round in 0..4000 {
        let mut triangles = any_bodies(&mut dice);
        let most = triangles.iter().flatten().max().map_or(0, |&p| p + 1);
        if round % 5 == 0 {
            let t = dice.below(triangles.len());
            triangles[t][dice.below(3)] = dice.below(most);
        }
        let points: Table<PointId, V3> = (0..most).map(|p| v3(p as f64, 0.0, 0.0)).collect();
        let numbered = triangles.iter().map(|t| t.map(PointId::new)).collect();
        let found = Weaving::of(&points, numbered).ok();
        let found = found.map(|w| w.pair.iter().map(|h| h.row()).collect::<Vec<_>>());
        assert_eq!(found, model::weave(triangles.as_flattened()));
        closed += usize::from(found.is_some());
    }
    assert!((1000..3000).contains(&closed), "{closed} were closed");
}
