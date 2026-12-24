use crate::*;

fn refused<T>(made: Result<T, ShapeError>) -> Option<ShapeErrorKind> {
    made.err().map(|e| e.kind)
}

#[test]
fn smooth_loops_run_through_their_points_without_a_corner() {
    let around: Vec<V2> = (0..12).map(|i| toward(30.0 * f64::from(i)) * 5.0).collect();
    let l = Loop::through(&around).unwrap();
    assert_eq!(l.curves().len(), 12);
    assert_near(l.area(), 25.0 * PI, 0.02);
    for c in l.curves() {
        assert_near(c.at(0.5).len(), 5.0, 0.002);
    }
    assert_eq!(drawn(l).profiles()[0].corners().len(), 0);
    assert_eq!(
        refused(Loop::through(&around[..2])),
        Some(ShapeErrorKind::Degenerate)
    );
}

#[test]
fn a_path_follows_a_function() {
    let wave = Path::along(0.0, PI, 40, |t| v2(t * 2.0, trig::sin(t))).unwrap();
    assert_eq!(wave.curves().len(), 40);
    for c in wave.curves() {
        let q = c.at(0.5);
        assert_near(q.y, trig::sin(q.x / 2.0), 1e-6);
    }
    let around = |t| v2(3.0 * trig::cos(t), 2.0 * trig::sin(t));
    let whole = Path::along(0.0, 2.0 * PI, 60, around).unwrap();
    assert_near(whole.close().unwrap().area(), 6.0 * PI, 1e-4);
}

#[test]
fn a_smooth_path_turns_evenly_at_its_points() {
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.through(&[v2(1.0, 2.0), v2(3.0, 1.0)]).unwrap();
    let [first, second] = p.curves() else {
        panic!("two points take two curves");
    };
    assert_eq!(first.to_point(), v2(1.0, 2.0));
    assert!((first.heading(1.0) - second.heading(0.0)).len() < 1e-9);
    let again = p.through(&[v2(3.0, 1.0)]).map(|_| ());
    assert_eq!(refused(again), Some(ShapeErrorKind::Degenerate));
    let nowhere = p.through(&[v2(f64::NAN, 0.0)]).map(|_| ());
    assert_eq!(refused(nowhere), Some(ShapeErrorKind::OutOfReach));
}
