//! Faults planted in a sound part, one at a time
//!
//! A judge that has never caught anything proves nothing. Each fault has to be found by the check that is there for it,
//! while the part without it passes the same check

use feruscad_check::{Fault, Report};

use crate::asking::{cup, expect_right, lathe, shifted, told};
use crate::shapes::{P, Shape, all, block, inside_out, mesh, moved};

/// What a request says about the cup, with the tolerance that its hole needs
const REQUEST: &str = "within 0.02
bounds -10 -10 0 to 10 10 12
bodies 1
hole d 8 at 0 0 from 3 to 12 flat
wall min 2.9";

fn faults(shape: &[[P; 3]]) -> Vec<Fault> {
    let r: Report = mesh(shape).report();
    assert_eq!(r.is_clean(), r.faults().is_empty());
    r.faults()
}

/// The cup with something else instead of one of its triangles
fn with(i: usize, to: impl Fn([P; 3]) -> Shape) -> Shape {
    let mut out = cup();
    out.splice(i..=i, to(cup()[i]));
    out
}

/// The same cup with its hole somewhere else or wider
fn with_hole(to: impl Fn(P) -> P) -> Shape {
    moved(&cup(), |p| {
        if p[0].hypot(p[1]) < 4.5 && p[2] > 2.0 {
            to(p)
        } else {
            p
        }
    })
}

#[test]
fn the_part_without_a_fault_passes_every_check() {
    assert_eq!(faults(&cup()), []);
    expect_right(&[("cup", cup())], REQUEST);
}

#[test]
fn each_fault_of_a_surface_is_found_wherever_it_lies() {
    // every seventh triangle has its turn, on flat and round faces alike
    for i in (0..cup().len()).step_by(7) {
        let open = |shape: &Shape, count: u64| {
            assert!(
                faults(shape).contains(&Fault::Open(count)),
                "triangle {i}: {:?}",
                faults(shape)
            );
            let said = told(&[("cup", shape.clone())], REQUEST);
            assert!(said.contains("FAIL      cup: closed and clean"), "{said}");
        };
        open(&with(i, |[a, b, c]| vec![[b, a, c]]), 3);
        open(&with(i, |_| vec![]), 3);
        open(&with(i, |t| vec![t, t]), 6);
        // a tip that lies on the neighbor, higher by less than a file can tell
        let folded = with(i, |[a, b, c]| {
            let tip = [0, 1, 2].map(|k| 0.6 * a[k] + 0.6 * b[k] - 0.2 * c[k]);
            vec![[a, b, tip], [b, c, tip], [c, a, tip]]
        });
        let found = faults(&folded);
        assert!(
            found.iter().any(|f| matches!(f, Fault::Folded(_))),
            "triangle {i}: {found:?}"
        );
    }
}

#[test]
fn bodies_that_cross_or_leave_nothing_between_them_are_found() {
    let is_one = |shape: Shape, has: fn(&Fault) -> bool| {
        let found = faults(&shape);
        assert!(found.iter().any(has), "{found:?}");
    };
    // a rib that goes through the wall
    is_one(
        all(&[cup(), block([8.0, 1.0, 5.0], [6.0, -0.5, 4.0])]),
        |f| matches!(f, Fault::Crossing(_)),
    );
    // a hollow that takes away all between itself and the outside
    let skin = shifted(
        &inside_out(&lathe(&[(0.0, 0.0), (9.0, 0.0), (9.0, 1.0), (0.0, 1.0)])),
        [0.0; 3],
    );
    is_one(all(&[cup(), skin]), |f| matches!(f, Fault::Skin(_)));
    // the same hollow with a floor of 1 mm is sound
    let hollow = inside_out(&lathe(&[(0.0, 1.0), (9.0, 1.0), (9.0, 2.0), (0.0, 2.0)]));
    assert_eq!(faults(&all(&[cup(), hollow])), []);
}

#[test]
fn a_wall_that_closes_when_it_is_written_in_32_bits_is_a_fold() {
    // far from the origin a file tells places 0.00003 mm apart, and this blade is thinner
    let blade = |x: f64, thin: f64| {
        moved(&block([20.0, 10.0, thin], [x, 0.0, 300.0]), |[x, y, z]| {
            [x, y, z + 0.001 * x]
        })
    };
    let found = faults(&blade(200.0, 0.00002));
    assert!(
        found
            .iter()
            .any(|f| matches!(f, Fault::Folded(_) | Fault::Skin(_) | Fault::Flat(_))),
        "{found:?}"
    );
    assert_eq!(faults(&blade(200.0, 0.01)), []);
}

#[test]
fn a_hole_is_found_that_lies_or_measures_0_05_mm_off() {
    let holes: [(&str, Shape); 2] = [
        ("beside its place", with_hole(|[x, y, z]| [x + 0.05, y, z])),
        (
            "too wide",
            with_hole(|[x, y, z]| [x * 4.05 / 4.0, y * 4.05 / 4.0, z]),
        ),
    ];
    for (what, shape) in holes {
        // the surface itself is sound, so only a request or another file can tell
        assert_eq!(faults(&shape), [], "{what}");
        let said = told(&[("cup", shape.clone())], REQUEST);
        assert!(
            said.contains("FAIL    4 hole d 8") && said.ends_with("1 of 5 facts do not hold\n"),
            "{what}: {said}"
        );
        let (is, was) = (mesh(&shape), mesh(&cup()));
        let far = is
            .deviation(&was, 0.5)
            .unwrap()
            .largest
            .max(was.deviation(&is, 0.5).unwrap().largest);
        assert!((far - 0.05).abs() < 0.001, "{what}: {far}");
    }
}

#[test]
fn a_missing_body_and_a_shifted_part_are_found() {
    let lid = || {
        shifted(
            &lathe(&[(0.0, 0.0), (10.0, 0.0), (10.0, 2.0), (0.0, 2.0)]),
            [0.0, 0.0, 12.2],
        )
    };
    let two = |lid: Shape| [("cup", cup()), ("lid", lid)];
    let request = "part lid
bodies 1
bounds -10 -10 12.2 to 10 10 14.2
gap cup lid 0.2";
    expect_right(&two(lid()), request);
    for (by, count) in [
        ([0.0, 0.0, 0.15], 2),
        ([0.0, 0.0, -0.2], 2),
        ([0.15, 0.0, 0.0], 1),
    ] {
        let said = told(&two(shifted(&lid(), by)), request);
        assert!(
            said.ends_with(&format!("{count} of 5 facts do not hold\n")),
            "{by:?}: {said}"
        );
    }
    let said = told(&[("cup", cup())], request);
    assert!(said.contains("there is no part `lid`"), "{said}");

    // two bodies in one file, one of which is gone
    let both = mesh(&all(&[cup(), lid()]));
    let one = mesh(&cup());
    assert_eq!((both.report().parts, one.report().parts), (2, 1));
    // the way that is not looked at first is the one that tells
    assert!(one.deviation(&both, 0.5).unwrap().largest < 1e-9);
    assert!(both.deviation(&one, 0.5).unwrap().largest > 2.0);
    let said = told(&[("both", cup())], "bodies 2");
    assert!(said.ends_with("1 of 2 facts do not hold\n"), "{said}");
}
