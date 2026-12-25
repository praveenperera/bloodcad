//! What a view shows, and where

use std::f64::consts::PI;

use feruscad_kernel::V3;

use crate::paint::{INK, brightness, part_color, shaded};
use crate::test_support::{
    Heap, at, ball, block, circle, corners_of, drawn, hollow, is_near, is_paper, is_red, is_yellow,
};
use crate::words::round_length;
use crate::{Bed, Cut, Look, NARROWEST, Overlap, Part, Picture, Sheet, SheetError, View, stacked};

#[test]
fn a_box_covers_its_size_times_the_scale_in_every_straight_view() {
    let (low, high) = (at(-20.0, -15.0, 0.0), at(20.0, 15.0, 10.0));
    let d = drawn(&block(low, high), &[View::Front, View::Right, View::Top]);
    for (pane, wide, tall) in [(0, 40.0, 10.0), (1, 30.0, 10.0), (2, 40.0, 30.0)] {
        let scale = d.panes[pane].scale();
        assert!(is_near(scale, d.panes[0].scale(), 1e-12));
        // the outline sticks out by about half its width on each side
        let (w, h) = (wide * scale + 1.6, tall * scale + 1.6);
        let covered = d.covered(pane, low, high) as f64;
        assert!(is_near(covered, w * h, 1.5 * (w + h)));
        // known distances in mm come back as distances in pixels
        let [[x0, y0], [x1, y1]] = [low, high].map(|p| d.panes[pane].pixel_of(p));
        assert!(is_near((x1 - x0).abs(), wide * scale, 1e-6));
        assert!(is_near((y1 - y0).abs(), tall * scale, 1e-6));
    }
    assert_eq!(d.problems, Vec::<String>::new());
}

#[test]
fn a_ball_covers_a_circle() {
    let d = drawn(&ball(10.0, 128), &[View::Front]);
    let radius = 10.0 * d.panes[0].scale() + 0.8;
    let covered = d.covered(0, at(-10.0, 0.0, -10.0), at(10.0, 0.0, 10.0)) as f64;
    assert!(is_near(covered / (PI * radius * radius), 1.0, 0.006));
}

#[test]
fn the_nearer_part_hides_the_farther_one_from_either_side() {
    let before = block(at(0.0, 0.0, 0.0), at(10.0, 2.0, 10.0)).part("before");
    let behind = block(at(5.0, 8.0, 0.0), at(15.0, 10.0, 10.0)).part("behind");
    // the order of the list must not matter
    for (parts, one, two) in [
        (vec![before.clone(), behind.clone()], 0, 1),
        (vec![behind, before], 1, 0),
    ] {
        let sheet = Sheet::new("order", parts).with_views(vec![View::Front, View::Back]);
        let d = sheet.draw().unwrap();
        let bright = brightness(at(0.0, 0.0, 1.0));
        let place = at(7.5, 0.0, 5.0);
        assert_eq!(d.color_at(0, place), shaded(part_color(one), bright));
        assert_eq!(d.color_at(1, place), shaded(part_color(two), bright));
    }
}

#[test]
fn a_hole_shows_what_is_behind_it_and_a_pocket_does_not() {
    let mut h = Heap::default();
    let hole = corners_of(-4.0, -4.0, 4.0, 4.0);
    h.prism(&corners_of(-10.0, -10.0, 10.0, 10.0), &hole, 0.0, 6.0);
    // the same frame with a floor
    let hole = corners_of(26.0, -4.0, 34.0, 4.0);
    h.prism(&corners_of(20.0, -10.0, 40.0, 10.0), &hole, 2.0, 6.0);
    let floor = block(at(20.0, -10.0, 0.0), at(40.0, 10.0, 2.0)).part("floor");
    let sheet = Sheet::new("holes", vec![h.part("frames"), floor]);
    let sheet = sheet.with_views(vec![View::Top, View::Bottom]);
    let d = sheet.draw().unwrap();
    assert!(is_paper(d.color_at(0, at(0.7, 0.7, 0.0))));
    assert!(is_paper(d.color_at(1, at(0.7, 0.7, 0.0))));
    let floor = d.color_at(0, at(30.0, 0.0, 0.0));
    assert!(floor.green > floor.blue);
    assert!(!is_paper(d.color_at(0, at(7.0, 0.0, 0.0))));
    // the floor of the pocket is darker beside its walls
    assert!(d.color_at(0, at(26.4, 0.0, 0.0)).green < floor.green);
    assert!(d.overlaps.is_empty() && d.problems.is_empty());
}

#[test]
fn a_see_through_part_shows_the_part_inside_it() {
    let core = block(at(-3.0, -3.0, -3.0), at(3.0, 3.0, 3.0)).part("core");
    let shell = hollow().part("shell");
    let front = |parts| {
        let sheet = Sheet::new("a", parts).with_views(vec![View::Front]);
        sheet.draw().unwrap()
    };
    let hidden = front(vec![shell.clone(), core.clone()]);
    let shown = front(vec![shell.with_look(Look::SeeThrough), core]);
    let (inside, beside) = (at(0.4, 0.0, 0.4), at(12.4, 0.0, 6.4));
    assert_eq!(hidden.color_at(0, inside), hidden.color_at(0, beside));
    // the core is green behind the blue shell
    let seen = shown.color_at(0, inside);
    assert!(seen.green > seen.blue && seen != shown.color_at(0, beside));
    assert!(shown.overlaps.is_empty());
}

fn overlap(a: &Part, b: &Part) -> Option<Overlap> {
    Overlap::between(a, b).unwrap()
}

#[test]
fn parts_that_share_space_are_found_and_parts_that_touch_are_not() {
    let base = block(at(0.0, 0.0, 0.0), at(20.0, 20.0, 10.0)).part("base");
    let sunk = block(at(5.0, 5.0, 9.0), at(15.0, 15.0, 19.0)).part("sunk");
    let resting = block(at(5.0, 5.0, 10.0), at(15.0, 15.0, 19.0)).part("resting");
    let beside = block(at(20.0, 0.0, 0.0), at(30.0, 20.0, 10.0)).part("beside");
    let within = block(at(8.0, 8.0, 4.0), at(12.0, 12.0, 6.0)).part("within");
    let o = overlap(&base, &sunk).unwrap();
    assert!(is_near(o.volume, 100.0, 4.0) && is_near(o.middle.z, 9.5, 0.02));
    assert!(is_near(o.size.z, 1.0, 0.05) && is_near(o.size.x, 10.0, 0.1));
    assert!(overlap(&base, &resting).is_none() && overlap(&base, &beside).is_none());
    assert!(is_near(overlap(&base, &within).unwrap().volume, 32.0, 1.5));
    let views = vec![View::Front, View::Cut(Cut::y(10.0))];
    let d = Sheet::new("sunk", vec![base, sunk])
        .with_views(views)
        .draw()
        .unwrap();
    let [problem] = &d.problems[..] else {
        panic!("{:?}", d.problems)
    };
    assert!(problem.starts_with("collision 1: base and sunk share about "));
    assert!(is_red(d.color_at(0, at(12.0, 0.0, 9.5))));
    assert!(!is_red(d.color_at(0, at(2.0, 0.0, 9.5))));
    assert!(is_red(d.color_at(1, at(10.0, 10.0, 9.5))));
}

#[test]
fn a_pin_that_is_a_tenth_too_thick_collides_with_its_hole() {
    let prism = |outline: &[[f64; 2]], hole: &[[f64; 2]], low, high| {
        let mut h = Heap::default();
        h.prism(outline, hole, low, high);
        h.part("part")
    };
    let plate = prism(&circle(10.0, 64), &circle(2.5, 64), 0.0, 5.0);
    let o = overlap(&plate, &prism(&circle(2.6, 64), &[], -2.0, 7.0)).unwrap();
    // the area between two circles, over the height of the plate
    assert!(is_near(o.volume, 5.0 * PI * (2.6 * 2.6 - 2.5 * 2.5), 2.0));
    assert!(is_near(o.size.z, 5.0, 0.1));
    assert!(overlap(&plate, &prism(&circle(2.5, 64), &[], -2.0, 7.0)).is_none());
}

#[test]
fn a_close_view_of_a_large_collision_marks_all_of_it() {
    let cube = block(at(0.0, 0.0, 0.0), at(100.0, 100.0, 100.0));
    let sheet = Sheet::new("same", vec![cube.part("a"), cube.part("b")]);
    let sheet = sheet
        .with_views(vec![View::Top])
        .zoomed(at(50.0, 50.0, 50.0), 1.0);
    let d = sheet.draw().unwrap();
    assert_eq!(d.overlaps.len(), 1);
    for (x, y) in [(49.6, 49.6), (50.3, 50.2), (49.7, 50.4)] {
        assert!(is_red(d.color_at(0, at(x, y, 100.0))));
    }
}

#[test]
fn small_parts_far_from_the_origin_are_drawn_and_cut_like_any_others() {
    let cube = |x: f64| block(at(x, 0.0, 0.0), at(x + 1.0, 1.0, 1.0));
    let far = vec![cube(900_000.0).part("a"), cube(900_003.0).part("b")];
    let d = Sheet::new("far", far.clone()).draw().unwrap();
    assert!(is_yellow(d.color_at(5, at(900_000.52, 0.5, 0.52))));
    assert!(is_paper(d.color_at(5, at(900_002.0, 0.5, 0.5))));
    assert!(d.problems.is_empty());
    let across = Sheet::new("far", far).with_views(vec![View::Cut(Cut::x(900_000.5))]);
    let d = across.draw().unwrap();
    assert!(is_yellow(d.color_at(0, at(900_000.5, 0.52, 0.52))));
}

#[test]
fn a_zoom_shows_a_small_place_at_a_large_scale() {
    // a pit of 0.4 mm in a plate of 100 mm
    let mut h = Heap::default();
    let pit = corners_of(20.0, 10.0, 20.4, 10.4);
    h.prism(&corners_of(-50.0, -50.0, 50.0, 50.0), &pit, 0.0, 5.0);
    let sheet = Sheet::new("plate", vec![h.part("plate")]);
    let sheet = sheet.with_views(vec![View::Top, View::Cut(Cut::y(10.2))]);
    let d = sheet
        .clone()
        .zoomed(at(20.2, 10.2, 2.5), 2.0)
        .draw()
        .unwrap();
    assert!(d.panes[0].scale() > 100.0);
    assert!(sheet.draw().unwrap().panes[0].scale() < 10.0);
    assert_eq!(d.covered(0, at(20.1, 10.1, 5.0), at(20.3, 10.3, 5.0)), 0);
    assert!(!is_paper(d.color_at(0, at(20.6, 10.2, 5.0))));
    assert!(is_yellow(d.color_at(1, at(20.7, 10.2, 2.5))));
    assert!(!is_yellow(d.color_at(1, at(20.2, 10.2, 2.5))));
    // a thousandth of the way across the plate is the least that such a view shows
    let least = at(100.0, 100.0, 5.0).len() / 1000.0;
    let refused = sheet.zoomed(at(0.0, 0.0, 0.0), 0.01).draw().unwrap_err();
    assert_eq!(refused, SheetError::BadZoom { least });
}

#[test]
fn a_zoom_is_as_wide_as_its_numbers_and_its_way_to_the_parts_need() {
    let far = -999_999.0;
    for (low, side, place, least, views) in [
        // so far from the parts that samples would have no numbers
        (0.0, 1e-5, at(1e6, 0.0, 0.0), 1000.0, 6),
        (0.0, 1e-5, at(-1e6, 0.0, 0.0), 1000.0, 6),
        // so narrow that places so far away have no numbers in it. The part is thinner than the
        // steps between the numbers of a file, so there is no cut either
        (far, 1e-9, at(far, far, far), 1e-6, 5),
    ] {
        let low = at(low, low, low);
        let part = block(low, low + at(side, side, side)).part("part");
        let sheet = Sheet::new("part", vec![part]).with_width(NARROWEST);
        let zoomed = |size: f64| sheet.clone().zoomed(place, size).draw();
        let refused = zoomed(0.9 * least).unwrap_err();
        let SheetError::BadZoom { least: named } = refused else {
            panic!("{refused}");
        };
        assert!((named - least).abs() < 1e-6 * least);
        let d = zoomed(1.0001 * least).unwrap();
        assert_eq!(d.panes.len(), views);
        assert!(d.panes.iter().all(|p| p.scale() > 0.0));
    }
}

#[test]
fn the_scale_bar_is_as_long_as_it_says() {
    let d = drawn(
        &block(at(0.0, 0.0, 0.0), at(100.0, 70.0, 30.0)),
        &[View::Top],
    );
    let pane = &d.panes[0];
    let y = pane.top() + pane.height() - 5 * 2 - 1;
    let across = pane.left()..pane.left() + pane.width();
    let long = across
        .filter(|&x| d.picture.pixel(x, y) == Some(INK))
        .count();
    let wanted = round_length(pane.width() as f64 / 3.0 / pane.scale() / 2.5);
    assert_eq!(wanted, 20.0);
    assert!(is_near(long as f64, wanted * pane.scale(), 1.0));
}

#[test]
fn rows_of_pictures_become_one_and_a_brief_sheet_has_the_two_corners_and_the_cut() {
    let part = ball(3.0, 24).part("ball");
    let picture = |view, width| {
        let sheet = Sheet::new("ball", vec![part.clone()]).with_views(vec![view]);
        sheet.with_width(width).draw().unwrap().picture
    };
    let (one, two) = (picture(View::Corner, 1000), picture(View::Top, NARROWEST));
    let all = stacked(&[vec![one.clone()], vec![two.clone(), two.clone()]]).unwrap();
    assert_eq!(all.width(), 2 * NARROWEST);
    assert_eq!(all.height(), one.height() + two.height());
    for (x, y) in [(5, 5), (500, 300), (999, one.height() - 1)] {
        assert_eq!(all.pixel(x, y), one.pixel(x, y));
    }
    for (x, y) in [(5, 5), (450, 300), (899, two.height() - 1)] {
        let below = one.height() + y;
        assert!(two.pixel(x, y).is_some());
        assert_eq!(all.pixel(x, below), two.pixel(x, y));
        assert_eq!(all.pixel(NARROWEST + x, below), two.pixel(x, y));
    }
    assert!(stacked(&[]).is_none() && stacked(&[vec![]]).is_none());
    // more pixels than a picture has at most
    let (flat, thin) = (
        Picture::blank(10_000, 1, INK),
        Picture::blank(1, 10_000, INK),
    );
    assert!(stacked(&[vec![flat, thin]]).is_none());
    let usual = Sheet::new("ball", vec![part]);
    let whole = usual.draw().unwrap().picture;
    let brief = usual.brief().draw().unwrap().picture;
    assert_eq!(brief.width(), whole.width());
    assert!(brief.height() * 3 < whole.height() * 2);
}

#[test]
fn views_sizes_and_cuts_that_give_no_picture_are_refused() {
    let part = block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0)).part("cube");
    let sheet = Sheet::new("cube", vec![part]);
    let refused = |s: Sheet| s.draw().unwrap_err();
    let views = |views: Vec<View>| refused(sheet.clone().with_views(views));
    assert_eq!(refused(Sheet::new("none", vec![])), SheetError::NoParts);
    assert_eq!(views(vec![]), SheetError::NoViews);
    assert_eq!(views(vec![View::Top; 13]), SheetError::TooManyViews);
    for width in [899, 3001, usize::MAX] {
        assert_eq!(
            refused(sheet.clone().with_width(width)),
            SheetError::BadWidth
        );
    }
    for cut in [Cut::x(10.0), Cut::x(-3.0)] {
        assert_eq!(views(vec![View::Cut(cut)]), SheetError::CutMisses(cut));
    }
    for x in [f64::NAN, f64::INFINITY, 1.1e6] {
        let sheet = sheet.clone().with_point(at(x, 0.0, 0.0));
        assert_eq!(refused(sheet), SheetError::BadPoint);
    }
    let none = at(0.0, 0.0, 0.0);
    assert_eq!(Cut::plane(none, none), Err(SheetError::NoDirection));
    for long in [1e200, f64::INFINITY, f64::NAN] {
        let refused = Cut::plane(none, at(long, 0.0, 0.0));
        assert_eq!(refused, Err(SheetError::NoDirection));
    }
    let odd = V3 {
        x: f64::NAN,
        ..none
    };
    assert_eq!(
        Cut::plane(odd, at(1.0, 0.0, 0.0)),
        Err(SheetError::NoDirection)
    );
    for (width, depth) in [(0.0, 10.0), (10.0, -1.0), (f64::NAN, 10.0), (10.0, 1.1e6)] {
        assert_eq!(Bed::new(width, depth), Err(SheetError::BadBed));
    }
}

#[test]
fn a_heading_that_leaves_no_room_is_refused_before_anything_is_drawn() {
    let part = block(at(0.0, 0.0, 0.0), at(10.0, 10.0, 10.0)).part("cube");
    // each entry takes a line of its own, and 60 of them are named
    let words = "word ".repeat(100_000);
    let mut sheet = Sheet::new("cube", vec![part]);
    for _ in 0..20 {
        sheet = sheet.with_note(at(0.0, 0.0, 0.0), "a", &words);
    }
    assert_eq!(sheet.draw().unwrap_err(), SheetError::TooLarge);
}
