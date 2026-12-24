//! Differences between two surfaces

use bloodcad_compare::{Asked, Held, Limit, Value, Verdict, What};

use crate::made::{Shape, block, close, compared, folder, plate, stl, wrong};

/// Compares two parts that are alone in their folders
fn of(a: &Shape, b: &Shape, asked: &Asked) -> bloodcad_compare::Comparison {
    let (a, b) = (
        folder(&[("part.stl", stl(a))]),
        folder(&[("part.stl", stl(b))]),
    );
    compared(a.path(), b.path(), asked)
}

/// The difference that was measured for one property
fn apart(c: &bloodcad_compare::Comparison, what: What) -> f64 {
    let found = c.findings().find(|f| f.what == what);
    let apart = found.and_then(|f| f.apart).expect("it was measured");
    apart.by
}

#[test]
fn the_same_part_agrees() {
    let part = plate([5.0, 5.0], 8.0, 3.0);
    let same = of(&part, &part, &close());
    assert_eq!(wrong(&same), []);
    // the parts, sound, solids, hollows, tunnels, two ways, bounds, center, volume and area
    assert_eq!(
        same.verdict(),
        Verdict::Agree {
            holds: 11,
            not_judged: 1
        }
    );

    // the same surface from other triangles agrees too, and that is measured and not assumed
    let mut other = part.clone();
    other.rotate_left(3);
    let turned = of(&part, &other, &close());
    assert_eq!(wrong(&turned), []);
    let there = turned
        .findings()
        .find(|f| f.what == What::SurfaceThere)
        .expect("it is asked");
    let places = there.apart.and_then(|a| a.places).expect("it was measured");
    assert!(places > 5000, "{places} places on 1900 mm2, 0.5 mm apart");
}

#[test]
fn a_hole_that_moved_shows_in_surface_and_center() {
    let (a, b) = (plate([5.0, 5.0], 8.0, 3.0), plate([5.05, 5.0], 8.0, 3.0));
    let c = of(&a, &b, &close());
    assert_eq!(
        wrong(&c),
        [What::SurfaceThere, What::SurfaceBack, What::Center]
    );
    // the hole has 192 of what were 2400 mm3, and what is left moves the other way
    let by = apart(&c, What::Center);
    assert!((by - 0.05 * 192.0 / 2208.0).abs() < 1e-6, "{by} mm");
    for way in [What::SurfaceThere, What::SurfaceBack] {
        let by = apart(&c, way);
        assert!((by - 0.05).abs() < 1e-6, "{way:?} is {by}");
    }
    let wide = Asked {
        surface: Limit::Most(0.0501),
        center: Limit::Most(0.0044),
        ..close()
    };
    assert_eq!(wrong(&of(&a, &b, &wide)), []);
}

#[test]
fn a_wider_hole_shows_in_volume_and_area() {
    let c = of(
        &plate([5.0, 5.0], 8.0, 3.0),
        &plate([5.0, 5.0], 8.1, 3.0),
        &close(),
    );
    assert_eq!(
        wrong(&c),
        [
            What::SurfaceThere,
            What::SurfaceBack,
            What::Center,
            What::Volume,
            What::Area
        ]
    );
    // 3 x (8.1^2 - 8^2) of 3 x (800 - 64) mm3
    let by = apart(&c, What::Volume);
    assert!((by - 100.0 * 1.61 / 736.0).abs() < 1e-4, "{by} %");
    // the old walls are 0.1 mm off the new ones, and the new corner is as far off the old one along both axes
    for (way, want) in [
        (What::SurfaceThere, 0.1),
        (What::SurfaceBack, 0.02_f64.sqrt()),
    ] {
        let by = apart(&c, way);
        assert!((by - want).abs() < 1e-5, "{way:?} is {by} mm");
    }
}

#[test]
fn a_filled_hole_and_a_hollow_are_counted() {
    let whole = block([0.0; 3], [40.0, 20.0, 3.0]);
    let any = Asked {
        surface: Limit::Any,
        bounds: Limit::Any,
        center: Limit::Any,
        volume: Limit::Any,
        area: Limit::Any,
        ..close()
    };
    let c = of(&plate([5.0, 5.0], 8.0, 3.0), &whole, &any);
    assert_eq!(wrong(&c), [What::Tunnels]);
    // the middle of the filled hole is 4 mm from the walls, and the places that are measured lie 0.5 mm apart
    let by = apart(&c, What::SurfaceBack);
    assert!(by > 3.7 && by <= 4.0, "{by} mm");

    let mut hollow = whole.clone();
    hollow.extend(
        block([10.0, 10.0, 1.0], [1.0; 3])
            .into_iter()
            .map(|[a, b, c]| [a, c, b]),
    );
    assert_eq!(wrong(&of(&whole, &hollow, &any)), [What::Hollows]);
    let mut two = whole.clone();
    two.extend(block([50.0, 0.0, 0.0], [1.0; 3]));
    assert_eq!(wrong(&of(&whole, &two, &any)), [What::Solids]);
    // the new body changes the box, which is told although nobody asked
    assert_eq!(apart(&of(&whole, &two, &any), What::Bounds), 11.0);
}

#[test]
fn a_part_that_was_moved_or_made_higher_leaves_its_box() {
    let a = block([0.0; 3], [40.0, 20.0, 3.0]);
    let c = of(&a, &block([0.0, 0.0, 0.002], [40.0, 20.0, 3.0]), &close());
    assert_eq!(wrong(&c), [What::Bounds, What::Center]);
    let by = apart(&c, What::Bounds);
    assert!((by - 0.002).abs() < 1e-6, "{by} mm");
}

#[test]
fn a_damaged_surface_never_agrees() {
    let good = plate([5.0, 5.0], 8.0, 3.0);
    let mut open = good.clone();
    open.pop();
    let mut turned = good.clone();
    turned[4].swap(0, 1);
    for bad in [&open, &turned] {
        for c in [
            of(&good, bad, &close()),
            of(bad, &good, &close()),
            of(bad, bad, &close()),
        ] {
            let wrong = wrong(&c);
            assert!(wrong.contains(&What::Sound), "{wrong:?}");
            // the sum of an open surface is no volume, so it neither holds nor fails
            let volume = c
                .findings()
                .find(|f| f.what == What::Volume)
                .expect("it is asked");
            assert!(matches!(volume.held, Held::Undecided(_)), "{volume}");
        }
    }
}

#[test]
fn what_cannot_be_measured_is_undecided() {
    let (a, b) = (
        block([0.0; 3], [400.0; 3]),
        block([0.0; 3], [400.0, 400.0, 400.0005]),
    );
    let fine = Asked {
        spacing: "0.001".parse().expect("it is above 0"),
        ..close()
    };
    let c = of(&a, &b, &fine);
    assert_eq!(wrong(&c), [What::SurfaceThere, What::SurfaceBack]);
    assert!(
        c.findings()
            .filter(|f| f.what == What::SurfaceThere)
            .all(|f| matches!(&f.held, Held::Undecided(why) if why.contains("0.001 mm")))
    );
    let asked_not = Asked {
        surface: Limit::Any,
        ..fine
    };
    assert_eq!(wrong(&of(&a, &b, &asked_not)), []);
}

#[test]
fn bodies_belong_together_by_name() {
    let (a, b) = (block([0.0; 3], [1.0; 3]), block([0.0; 3], [2.0; 3]));
    let one = folder(&[("a.stl", stl(&a)), ("b.stl", stl(&b))]);
    let less = folder(&[("a.stl", stl(&a))]);
    let other = folder(&[("a.stl", stl(&a)), ("c.stl", stl(&b))]);
    let c = compared(one.path(), less.path(), &close());
    assert_eq!(wrong(&c), [What::There]);
    let missing = |c: &bloodcad_compare::Comparison| -> Vec<String> {
        crate::made::failing(c)
            .iter()
            .filter(|(_, f)| {
                f.sides
                    .as_ref()
                    .is_some_and(|s| s.contains(&Value::Missing))
            })
            .map(|(about, _)| about.to_string())
            .collect()
    };
    assert_eq!(missing(&c), ["b"]);
    assert_eq!(missing(&compared(less.path(), one.path(), &close())), ["b"]);
    // as many parts, but not the same ones
    assert_eq!(
        missing(&compared(one.path(), other.path(), &close())),
        ["b", "c"]
    );
}
