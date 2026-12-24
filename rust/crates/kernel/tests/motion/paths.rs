use bloodcad_kernel::{Affine, Motion, PartPath, v3};

use super::super::*;

#[test]
fn a_path_finds_the_same_gaps_as_an_even_turn() {
    let key = centered(20.0, 20.0, 4.0);
    let post = around(v3(0.0, 15.5, 0.0), 2.0, 2.0, 4.0);
    // the speed changes on the way, and the places do not
    let path = PartPath::new(0.0, 200.0, key.bounds(), |v| Affine::turn_z(v * v / 200.0)).unwrap();
    let even = |post: &Solid| against(0.0, 200.0, ("key", &key, &[SPIN]), ("post", post));
    let uneven = |post: &Solid| {
        Motion::new(0.0, 200.0)
            .and_then(|m| m.with_path("key", key.clone(), path.clone()))
            .and_then(|m| m.with_part("post", post.clone(), &[]))
            .unwrap()
    };
    let one = closest(&even(&post), 0.002).gap;
    assert!(one > 0.3, "{one}");
    assert_near(closest(&uneven(&post), 0.002).gap, one, 0.006);
    // both reach a post that is nearer, at the same angle
    let nearer = shifted(&post, v3(0.0, -0.5, 0.0));
    let (first, second) = (hit(&even(&nearer)).value, hit(&uneven(&nearer)).value);
    assert_near(first, second * second / 200.0, 0.05);
}

#[test]
fn a_path_stays_at_its_ends() {
    let size = centered(4.0, 4.0, 4.0).bounds();
    let path = PartPath::new(2.0, -3.0, size, |v| {
        Affine::turn_z(10.0 * v).then(Affine::shift(v3(v * v, 0.0, 0.0)))
    })
    .unwrap();
    let at = |v: f64| path.placement_at(v).point(v3(1.0, 0.0, 0.0));
    for (value, turn, x) in [(2.0, 20.0, 4.0), (-3.0, -30.0, 9.0), (0.0, 0.0, 0.0)] {
        let wanted = Affine::turn_z(turn).point(v3(1.0, 0.0, 0.0)) + v3(x, 0.0, 0.0);
        let off = (at(value) - wanted).len();
        assert!(off < 0.004, "{off} mm off at {value}");
    }
    assert_eq!((at(5.0), at(-9.0)), (at(2.0), at(-3.0)));
}
