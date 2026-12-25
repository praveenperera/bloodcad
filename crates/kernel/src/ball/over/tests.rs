use super::*;

fn hull(points: &[[f64; 3]]) -> Solid {
    let points: Vec<V3> = points.iter().map(|&[x, y, z]| v3(x, y, z)).collect();
    Solid::hull_of_points(&points).unwrap()
}

/// A block with a notch that comes to a point in its middle, and is so high 12 mm behind it
fn notched(high: f64) -> Solid {
    let [low, up] = [-10.0, 10.0];
    let block: Vec<[f64; 3]> = (0..8)
        .map(|k| [k & 1, k >> 1 & 1, k >> 2].map(|side| if side == 0 { low } else { up }))
        .collect();
    let notch = hull(&[
        [0.0, 0.0, 0.0],
        [12.0, 6.0, 0.0],
        [12.0, -6.0, 0.0],
        [12.0, 0.0, high],
    ]);
    hull(&block).cut(&notch).unwrap()
}

#[test]
fn a_limit_of_nothing_searches_edges_and_tips_too() {
    let solid = notched(4.0);
    let search = Search::new(&solid, 0.0);
    // the notch has three edges that point into the material, which end in one tip
    assert_eq!(search.edges().count(), 2 * 3);
    let tips = search.tips().unwrap();
    assert!(!tips.is_empty() && tips.iter().all(|t| t.at[0].len() < 1e-9));
}

#[test]
fn a_tip_counts_however_little_one_of_its_edges_bends() {
    // the upper side of this notch bends by 0.02 degrees. A ball that touches its tip may still go
    // up, down or anywhere between
    let solid = notched(0.0012);
    let tips = Search::new(&solid, 5e-4).tips().unwrap();
    assert!(!tips.is_empty() && tips.iter().all(|t| t.at[0].len() < 1e-9));
}

#[test]
fn a_ball_at_the_end_of_the_smallest_patch_is_not_passed_over() {
    // one half of the floor rises by 0.03. Balls that touch the other half have room from a place on
    // which a larger one needs farther away from the crease
    let turn: f64 = 0.03;
    let rise = 5.0 * crate::trig::tan(turn);
    let ends = [-5.0, 5.0].map(|x| {
        [
            [x, 0.0, 0.0],
            [x, 5.0, 0.0],
            [x, -5.0, rise],
            [x, 5.0, 5.0],
            [x, -5.0, 5.0],
        ]
    });
    let solid = hull(&ends.concat());
    let radius = 0.05;
    let mut search = Search::new(&solid, radius);
    let from = (radius + LOOSE) * crate::trig::tan(turn / 2.0);
    let at = |y: f64| from - 4.2e-8 + y;
    let patch = Patch::new(
        vec![
            v3(0.0, at(-6.1e-8), 0.0),
            v3(1e-9, at(0.0), 0.0),
            v3(0.0, at(6.1e-8), 0.0),
        ],
        vec![v3(0.0, 0.0, 1.0)],
    );
    let far = Patch::new(vec![patch.at[2]], patch.ways.clone());
    let promised = radius + 2.0 * LOOSE;
    assert!(matches!(search.way_of(&far, promised), Ok(Way::Free)));
    assert!(!matches!(search.look(&patch, false), Ok(Look::Done)));
}

#[test]
fn walls_that_nobody_can_get_past_make_no_corner() {
    // the first three lean toward each other and nearly share a line, so the way past them is long
    // or there is none. The floor alone would give a short one
    let around = |degrees: f64, up: f64| {
        let turn = degrees.to_radians();
        v3(crate::trig::cos(turn), crate::trig::sin(turn), up).unit()
    };
    let flat = [0.0, 115.0, 235.0].map(|d| (around(d, 1e-7), 1.0));
    assert_eq!(corner::way_beyond(&flat), None);
    let steep = [0.0, 120.0, 240.0].map(|d| (around(d, 0.02), 1.0));
    let way = corner::way_beyond(&steep).unwrap();
    assert!((way.z - 50.0).abs() < 0.1, "{way:?}");
}

#[test]
fn a_tip_with_many_edges_keeps_to_the_time_of_the_budget() {
    let edges: Vec<V3> = (0..3000)
        .map(|k| f64::from(k) * std::f64::consts::TAU / 3000.0)
        .map(|turn| v3(crate::trig::cos(turn), crate::trig::sin(turn), -1.0).unit())
        .collect();
    let budget = crate::budget::Budget {
        time: Some(std::time::Duration::ZERO),
        ..Default::default()
    };
    let start = std::time::Instant::now();
    assert_eq!(
        budget.run(|| ways_from(&edges).map(|w| w.len())),
        Err(Limit::Time)
    );
    assert!(start.elapsed().as_secs_f64() < 0.05);
}
