use super::BoxTree;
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
