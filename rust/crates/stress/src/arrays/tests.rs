use bloodcad_kernel::{Affine, ORIGIN};

use super::{Act, Array, Brick, Plan, Ruler, Step};

fn step(act: Act, bricks: &[([usize; 3], [usize; 3])]) -> Step {
    let bricks = bricks.iter().map(|&(low, high)| Brick { low, high });
    Step {
        act,
        bricks: bricks.collect(),
    }
}

#[test]
fn the_measure_of_a_plan_is_that_of_its_cells() {
    // a block of 30 x 30 x 30 with walls of 5 around one cell of 20
    let r = Ruler {
        size: 30.0,
        wall: 5.0,
        gap: 1.0,
        count: 1,
    };
    let whole = step(Act::Add, &[([1; 3], [4; 3])]);
    let hollow = step(Act::Remove, &[([2; 3], [3; 3])]);
    let open = step(Act::Remove, &[([2; 3], [3, 3, 5])]);
    // two blocks that meet along an edge can be one body or two
    let pair = step(Act::Add, &[([1; 3], [2; 3]), ([2, 2, 1], [3, 3, 2])]);
    let cases = [
        (vec![whole.clone(), hollow], 19_000.0, 7800.0, Some(2)),
        (vec![whole, open], 17_000.0, 7400.0, Some(1)),
        (vec![pair], 125.0 + 2000.0, 150.0 + 1200.0, None),
    ];
    for (steps, volume, area, shells) in cases {
        let plan = Plan {
            rulers: [r, r, r],
            steps,
            around: Affine::shift(ORIGIN),
        };
        let m = plan.measure(Array::Blocks).unwrap();
        assert_eq!(m.shells, shells);
        assert!((m.volume - volume).abs() < 1e-9, "{}", m.volume);
        assert!((m.area - area).abs() < 1e-9, "{}", m.area);
    }
}
