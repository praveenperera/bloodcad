use super::{BoxTree, TreeKind};
use crate::bounds::Bounds;
use crate::vector::{ORIGIN, V3, v3};

/// Boxes of many sizes, some of them at the same place
fn scattered(count: usize) -> Vec<Bounds> {
    let mut state = 7u64;
    let mut next = || {
        state = state * 48271 % 2_147_483_647;
        (state % 1000) as f64
    };
    (0..count)
        .map(|i| {
            let mut three = || v3(next(), next(), next());
            let (low, size) = (three(), three());
            let low = V3 {
                z: low.z / 10.0,
                ..low
            };
            let size = if i % 7 == 0 { ORIGIN } else { size * 0.1 };
            Bounds {
                low,
                high: low + size,
            }
        })
        .collect()
}

#[test]
fn a_tree_finds_every_box_that_meets_a_probe_and_every_pair_of_boxes_that_meet() {
    for count in [0, 1, 4, 5, 33, 400] {
        let boxes = scattered(count);
        let tree = BoxTree::new(boxes.clone());
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        for probe in scattered(20) {
            tree.neighbors(probe, &mut stack, &mut found);
            let want: Vec<u32> = (0u32..)
                .zip(&boxes)
                .filter(|(_, b)| b.touches(probe))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(found, want);
        }
        let mut pairs = Vec::new();
        let none = tree.any_meeting(|a, b| {
            pairs.push((a.min(b), a.max(b)));
            Ok(false)
        });
        pairs.sort_unstable();
        let want: Vec<(usize, usize)> = (0..count)
            .flat_map(|i| (i + 1..count).map(move |k| (i, k)))
            .filter(|&(i, k)| boxes[i].touches(boxes[k]))
            .collect();
        assert_eq!(none, Ok(false));
        assert_eq!(pairs, want);
        if count == 400 {
            assert!(want.len() > 100);
            assert_eq!(tree.any_meeting(|a, b| Ok(a + b > 600)), Ok(true));
        }
    }
}

#[test]
fn boxes_in_one_place_and_boxes_without_a_width_still_make_a_tree() {
    let same = BoxTree::new(vec![Bounds::point(v3(1.0, 2.0, 3.0)); 50]);
    let (mut stack, mut found) = (Vec::new(), Vec::new());
    let room = |x: f64| Bounds {
        low: ORIGIN,
        high: v3(x, 5.0, 5.0),
    };
    same.collect(room(5.0), &mut stack, &mut found);
    assert_eq!(found.len(), 50);
    found.clear();
    same.collect(room(0.5), &mut stack, &mut found);
    assert_eq!(found, Vec::new());
}

/// `proofs/geometry/clearance/verus/pruned.rs` has models of these searches
#[test]
fn a_short_list_is_whole_or_told_as_cut_and_only_what_is_skipped_is_left_out() {
    let boxes = scattered(400);
    let tree = BoxTree::new(boxes.clone());
    let (mut stack, mut found) = (Vec::new(), Vec::new());
    let (mut whole, mut cut) = (0, 0);
    for probe in scattered(40) {
        // probes of all sizes, up to one around everything
        let probe = Bounds {
            low: probe.low * 0.5,
            ..probe
        };
        let want: Vec<u32> = (0u32..)
            .zip(&boxes)
            .filter(|(_, b)| b.touches(probe))
            .map(|(i, _)| i)
            .collect();
        for most in [1, 8, 64] {
            if tree.collect_few(probe, most, &mut stack, &mut found) {
                found.sort_unstable();
                assert_eq!(found, want);
                whole += 1;
            } else {
                assert!(found.iter().all(|i| want.contains(i)));
                cut += 1;
            }
        }
    }
    assert!(whole > 20 && cut > 20, "{whole} whole and {cut} cut");

    // the boxes below each node, by the tree itself
    let below = |node: usize| {
        let (mut open, mut all) = (vec![node], Vec::new());
        while let Some(n) = open.pop() {
            match tree.nodes[n].kind {
                TreeKind::Leaf { first, count } => {
                    all.extend(tree.order[TreeKind::leaf(first, count)].iter().copied());
                }
                TreeKind::Branch { right } => open.extend([n + 1, right as usize]),
            }
        }
        all
    };
    let unwanted = |node: usize| node % 7 == 5;
    let hidden: Vec<u32> = (0..tree.nodes.len())
        .filter(|&n| unwanted(n))
        .flat_map(below)
        .collect();
    let probe = tree.nodes[0].bounds;
    found.clear();
    tree.collect_unless(probe, unwanted, &mut stack, &mut found);
    found.sort_unstable();
    let shown: Vec<u32> = (0..400).filter(|i| !hidden.contains(i)).collect();
    assert_eq!(found, shown);
    assert!(!hidden.is_empty() && !shown.is_empty());

    let is_skipped = |i: usize, j: usize| (i * 31 + j) % 11 == 3;
    let mut skipped = Vec::new();
    let mut pairs = Vec::new();
    let none = tree.any_meeting_unless(
        |i, j| {
            if is_skipped(i, j) {
                skipped.push((i, j));
            }
            is_skipped(i, j)
        },
        |a, b| {
            pairs.push((a.min(b), a.max(b)));
            Ok(false)
        },
    );
    assert_eq!(none, Ok(false));
    for (i, j) in skipped {
        for a in below(i) {
            for b in below(j) {
                let (a, b) = (a as usize, b as usize);
                let is_once = i != j || a < b;
                if is_once && boxes[a].touches(boxes[b]) {
                    pairs.push((a.min(b), a.max(b)));
                }
            }
        }
    }
    pairs.sort_unstable();
    let want: Vec<(usize, usize)> = (0..boxes.len())
        .flat_map(|i| (i + 1..boxes.len()).map(move |k| (i, k)))
        .filter(|&(i, k)| boxes[i].touches(boxes[k]))
        .collect();
    assert_eq!(pairs, want);

    let mut asked = Vec::new();
    let none = tree.any_meeting(|a, b| {
        asked.push((a.min(b), a.max(b)));
        Ok(false)
    });
    assert_eq!(none, Ok(false));
    asked.sort_unstable();
    assert_eq!(asked, want);
}

/// The model that Verus proves something about
#[expect(
    clippy::manual_while_let_some,
    reason = "the proof needs the stack as it was before a node left it"
)]
#[path = "../../../../proofs/code/verus/tree.rs"]
mod model;

/// Boxes with whole numbers for coordinates, many of them alike and some of them empty
fn whole(count: usize, state: &mut u64, sizes: u64) -> Vec<Bounds> {
    let mut next = |most: u64| {
        *state = *state * 48271 % 2_147_483_647;
        (*state % most) as f64
    };
    let mut one = || {
        let low = v3(next(sizes), next(sizes), next(sizes));
        let size = v3(next(4) - 1.0, next(4), next(4));
        Bounds {
            low,
            high: low + size,
        }
    };
    (0..count).map(|_| one()).collect()
}

fn of_model(b: model::Bounds) -> Bounds {
    let point = |(x, y, z): (i64, i64, i64)| v3(x as f64, y as f64, z as f64);
    Bounds {
        low: point(b.low),
        high: point(b.high),
    }
}

fn for_model(b: Bounds) -> model::Bounds {
    let point = |p: V3| (p.x as i64, p.y as i64, p.z as i64);
    model::Bounds {
        low: point(b.low),
        high: point(b.high),
    }
}

#[test]
fn the_model_for_verus_makes_the_same_tree_and_finds_the_same_boxes() {
    let mut state = 11;
    for round in 0..600 {
        let count = 1 + round % 47;
        let boxes = whole(count, &mut state, [2, 6, 400][round % 3]);
        let tree = BoxTree::new(boxes.clone());
        // the row that `BoxTree::new` sorts
        let centers: Vec<V3> = boxes.iter().map(|b| b.center()).collect();
        let around = Bounds::of(&centers);
        let size = around.size();
        let longest = size.x.max(size.y).max(size.z);
        let steps = if longest > 0.0 {
            2_097_151.0 / longest
        } else {
            0.0
        };
        let keyed = centers.iter().zip(0u32..);
        let mut keyed: Vec<(u64, u32)> = keyed
            .map(|(&c, i)| (super::curve_place(c, around.low, steps), i))
            .collect();
        keyed.sort_unstable();
        let copy = model::BoxTree::new(boxes.iter().map(|&b| for_model(b)).collect(), &keyed);
        assert_eq!(copy.order, tree.order);
        assert_eq!(copy.nodes.len(), tree.nodes.len());
        for (a, b) in copy.nodes.iter().zip(&tree.nodes) {
            assert_eq!(of_model(a.bounds), b.bounds);
            match (a.kind, b.kind) {
                (
                    model::Kind::Leaf { first, count },
                    TreeKind::Leaf {
                        first: one,
                        count: many,
                    },
                ) => assert_eq!((first, count), (one, many)),
                (model::Kind::Branch { right }, TreeKind::Branch { right: other }) => {
                    assert_eq!(right, other);
                }
                _ => panic!("a leaf in one and a branch in the other"),
            }
        }
        for probe in whole(8, &mut state, 8) {
            let (mut stack, mut found, mut wanted) = (Vec::new(), vec![7], vec![7]);
            tree.collect(probe, &mut stack, &mut found);
            copy.collect(for_model(probe), &mut stack, &mut wanted);
            assert_eq!(found, wanted);
        }
    }
}
