//! Rulers, headings and what they say about problems

use crate::font::text_width;
use crate::part::Part;
use crate::scene::{Marked, Scene, Spot, Zoom};
use crate::sheet::heading::Heading;
use crate::sheet::layout::Table;
use crate::test_support::{at, block};
use crate::{Bed, Sheet, View};

fn table(wide: usize, high: usize) -> Table {
    Table {
        columns: 1,
        gap: 0,
        wide,
        high,
        size: 2,
    }
}

#[test]
fn numbers_of_a_ruler_keep_apart() {
    let parts = [block(at(-120.55, 0.0, 0.0), at(120.55, 1000.0, 20.0)).part("part")];
    let place = at(100.0, 500.0, 0.0);
    for (width, zoom) in [
        (480, None),
        (900, None),
        (480, Some(Zoom { place, size: 1.5 })),
    ] {
        let scene = Scene::new(&parts, None, &[], zoom).unwrap();
        let frame = &table(width, 420).lay_out(&[View::Top], &scene)[0];
        let [mut shown, _] = frame.all_numbers(scene.part_bounds).unwrap();
        shown.retain(|n| n.shown);
        assert!(shown.len() >= 2);
        for (i, a) in shown.iter().enumerate() {
            for b in &shown[..i] {
                let wide = (text_width(&a.text, 2) + text_width(&b.text, 2)) as f64 / 2.0;
                assert!((a.spot - b.spot).abs() > wide, "{} and {}", a.text, b.text);
            }
        }
    }
}

#[test]
fn the_ends_of_a_part_that_fills_its_view_have_their_numbers() {
    let tall = [block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 87.3)).part("tall")];
    let wide = [block(at(0.0, 0.0, 0.0), at(187.3, 10.0, 10.0)).part("wide")];
    for (parts, ruler) in [(tall, 1), (wide, 0)] {
        let scene = Scene::new(&parts, None, &[], None).unwrap();
        for high in [420, 421, 700] {
            let frame = &table(900, high).lay_out(&[View::Front], &scene)[0];
            let numbers = &frame.all_numbers(scene.part_bounds).unwrap()[ruler];
            let ends: Vec<&str> = numbers
                .iter()
                .filter(|n| n.end && n.shown)
                .map(|n| n.text.as_str())
                .collect();
            assert_eq!(ends, ["0", ["187.3", "87.3"][ruler]]);
        }
    }
}

fn heading(parts: &[Part], spots: &[Spot], problems: &[String], width: usize) -> Heading {
    let scene = Scene::new(parts, None, spots, None).unwrap();
    Heading::new(&scene, &[View::Top], problems, width, 2)
}

#[test]
fn a_place_that_was_asked_for_stays_in_the_heading_beside_many_features() {
    let mut spots: Vec<Spot> = (0..70)
        .map(|i| Spot {
            at: at(0.0, 0.0, 0.0),
            name: format!("#{i}"),
            words: "hole".to_owned(),
            marked: Marked::Found,
        })
        .collect();
    spots.push(Spot {
        at: at(1.0, 1.0, 4.0),
        name: "P1".to_owned(),
        words: "(1, 1, 4)".to_owned(),
        marked: Marked::Asked,
    });
    let part = block(at(0.0, 0.0, 0.0), at(2.0, 2.0, 2.0)).part("part");
    let heading = heading(&[part], &spots, &[], 1500);
    let has = |text: &str| heading.texts().any(|t| t == text);
    assert!(has("P1: (1, 1, 4)") && has("#58: hole") && !has("#59: hole"));
    assert!(has("and 11 more marks"));
}

#[test]
fn text_in_the_heading_is_broken_and_long_lists_are_counted() {
    let part = || block(at(0.0, 0.0, 0.0), at(2.0, 2.0, 2.0)).part("part");
    let line = "collision 1: frame-left and frame-right share about 12.5 mm3 in a box of 1 x 2 x 3 \
                mm around -60.65, -54.2, 100.67";
    let long = heading(&[part()], &[], &[line.to_owned()], 900);
    assert_eq!(long.bars.len(), 2);
    assert_eq!(long.bars.join(" "), format!("PROBLEM: {line}"));
    assert!(long.bars.iter().all(|l| 8 * 2 + text_width(l, 2) <= 900));
    let many = heading(&[part()], &[], &vec!["x".to_owned(); 20], 1500);
    assert_eq!(many.bars.len(), 9);
    assert_eq!(many.bars[8], "and 12 more problems");

    // a grid of 5 x 5 cavities
    let mut h = block(at(0.0, 0.0, 0.0), at(50.0, 50.0, 10.0));
    for i in 0..25 {
        let low = at(
            10.0 * f64::from(i / 5) + 2.0,
            10.0 * f64::from(i % 5) + 2.0,
            2.0,
        );
        h = h.with_cavity(low, low + at(6.0, 6.0, 6.0));
    }
    let sponge = h.part("sponge");
    assert_eq!(sponge.cavities().len(), 25);
    let heading = heading(&[sponge], &[], &[], 1500);
    let named = heading.texts().filter(|t| t.starts_with("sealed cavity"));
    assert_eq!(named.count(), 8);
    let mut texts = heading.texts();
    assert!(texts.any(|t| t == "17 smaller sealed cavities in sponge"));
}

/// What a sheet with a bed of 100 x 100 mm says about these parts
fn problems_on_bed(parts: Vec<Part>) -> Vec<String> {
    let bed = Bed::new(100.0, 100.0).unwrap();
    let sheet = Sheet::new("plate", parts).with_views(vec![View::Front]);
    sheet.on_bed(bed).draw().unwrap().problems
}

#[test]
fn a_part_that_is_not_on_the_bed_is_named() {
    let none: [&str; 0] = [];
    let cube = |low: f64| block(at(0.0, 0.0, low), at(10.0, 10.0, low + 10.0)).part("cube");
    assert_eq!(problems_on_bed(vec![cube(0.0)]), none);
    let floats = ["cube floats 30 mm above the bed"];
    assert_eq!(problems_on_bed(vec![cube(30.0)]), floats);
    let sunk = ["cube reaches 2 mm below the bed"];
    assert_eq!(problems_on_bed(vec![cube(-2.0)]), sunk);
    // a body on top of another one of its part does not float, unless the whole part does
    let bodies = |low: f64| {
        let base = block(at(0.0, 0.0, low), at(10.0, 10.0, low + 4.0)).part("sign.base");
        let mark = block(at(2.0, 2.0, low + 4.0), at(6.0, 6.0, low + 5.0)).part("sign.mark");
        vec![mark.with_owner("sign"), base.with_owner("sign")]
    };
    assert_eq!(problems_on_bed(bodies(0.0)), none);
    assert_eq!(
        problems_on_bed(bodies(3.0)),
        ["sign floats 3 mm above the bed"]
    );
}

#[test]
fn parts_that_hang_over_the_bed_are_reported() {
    let part = block(at(45.0, 0.0, 0.0), at(65.0, 20.0, 20.0)).part("cube");
    assert_eq!(problems_on_bed(vec![part]), ["the parts run off the bed"]);
}
