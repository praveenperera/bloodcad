//! The widths of strokes, gaps and holes

use feruscad_kernel::{
    Affine2, Drawing, DrawingWidths, Loop, Profile, Tolerance, WidthAt, trig, v2,
};

use super::super::{assert_near, circle, disc, plate, plate_at, polygon};

/// As close as a scan shows it
fn fine() -> Tolerance {
    Tolerance::new(0.001, 0.1f64.to_degrees()).unwrap()
}

/// A rectangle by its corners
fn spanned(low: (f64, f64), high: (f64, f64)) -> Drawing {
    let (x, y) = ((low.0 + high.0) * 0.5, (low.1 + high.1) * 0.5);
    plate_at(x, y, high.0 - low.0, high.1 - low.1)
}

fn widths(d: &Drawing) -> DrawingWidths {
    d.widths(Tolerance::STANDARD).unwrap()
}

fn below(d: &Drawing, width: f64) -> Option<WidthAt> {
    d.stroke_below(width, Tolerance::STANDARD).unwrap()
}

fn moved(d: &Drawing, x: f64, y: f64) -> Drawing {
    d.moved(Affine2::shift(x, y)).unwrap()
}

#[test]
fn strokes_below_a_width_are_those_that_all_widths_have() {
    let whole = plate(30.0, 20.0);
    let mut grid = whole.clone();
    // walls of 0.7 mm between holes, and one of 0.4
    for i in 0..5 {
        let aside = if i == 4 { 0.3 } else { 0.0 };
        let hole = plate_at(-8.0 + 2.7 * f64::from(i) - aside, 0.0, 2.0, 10.0);
        grid = grid.cut(&hole).unwrap();
    }
    let bit = grid
        .join(&polygon(&[(20.0, 0.0), (20.6, 0.0), (20.3, 0.5)]))
        .unwrap();
    let smallest = widths(&bit).thinnest_stroke.width;
    for (d, thinnest) in [(&whole, 20.0), (&grid, 0.4), (&bit, smallest)] {
        assert_near(widths(d).thinnest_stroke.width, thinnest, 1e-3);
        assert_eq!((below(d, thinnest - 2e-3), below(d, 0.0)), (None, None));
        for limit in [thinnest + 0.05, 100.0] {
            assert_near(below(d, limit).unwrap().width, thinnest, 1e-3);
        }
    }
    // the triangle beside the plate has the smallest circle
    let w = below(&bit, 0.5).unwrap();
    assert!(w.width < 0.4 && w.at.x > 20.0);
    // and does not hide the thin wall, when only that is looked for
    let only =
        |counts: fn(WidthAt) -> bool| bit.stroke_where(0.5, counts, Tolerance::STANDARD).unwrap();
    assert_near(only(|s| s.at.x < 15.0).unwrap().width, 0.4, 1e-3);
    assert_eq!(only(|s| s.at.y > 10.0), None);
    // of two long tapers, whose largest circles are known to 0.2 mm only, the thinner one counts
    let tapers = polygon(&[(0.0, 0.0), (1000.0, -0.15), (1000.0, 0.15)])
        .join(&polygon(&[(2000.0, 0.0), (3000.0, -0.24), (3000.0, 0.24)]))
        .unwrap();
    for w in [
        widths(&tapers).thinnest_stroke,
        below(&tapers, 0.5).unwrap(),
    ] {
        assert_near(w.width, 0.3, 1e-3);
        assert!(w.at.x < 1000.0);
    }
    // many points hold little more than the bands around them, so the largest circle is not taken
    // for granted
    let holes: Vec<Loop> = (0..81)
        .map(|i| Affine2::shift(f64::from(i / 9) - 4.0, f64::from(i % 9) - 4.0))
        .map(|to| circle(0.05).moved(to).unwrap())
        .collect();
    let edge = plate(9.0, 9.0).loops().next().unwrap().clone();
    let sieve = Drawing::from(Profile::with_holes(edge, holes).unwrap());
    let found = below(&sieve, 1.2).unwrap().width;
    assert_near(found, widths(&sieve).thinnest_stroke.width, 1e-3);
}

#[test]
fn strokes_gaps_and_holes_are_measured_where_they_are_narrowest() {
    // a frame with walls of 2, 3, 1.2 and 4 mm, and a bar 0.7 mm above it
    let frame = spanned((0.0, 0.0), (20.0, 12.0))
        .cut(&spanned((2.0, 1.2), (16.0, 9.0)))
        .unwrap();
    let w = widths(&frame.join(&spanned((0.0, 12.7), (20.0, 16.0))).unwrap());
    assert_near(w.thinnest_stroke.width, 1.2, 1e-6);
    assert_near(w.thinnest_stroke.at.y, 0.6, 1e-6);
    let gap = w.narrowest_gap.unwrap();
    assert_near(gap.width, 0.7, 1e-6);
    assert_near(gap.at.y, 12.35, 1e-6);
    let opening = w.smallest_opening.unwrap();
    assert_near(opening.width, 7.8, 0.01);
    assert_near(opening.at.y, 5.1, 0.01);
    // the corner between the walls of 3 and 4 mm holds more than each of them. Its circle touches
    // both outer edges and the corner of the hole
    let r = 7.0 - 24f64.sqrt();
    assert_near(w.widest_stroke.width, 2.0 * r, 0.02);
}

#[test]
fn round_strokes_tapers_notches_and_blobs_have_a_width() {
    let ring = disc(5.0, 0.0, 0.0).cut(&disc(4.0, 0.3, 0.0)).unwrap();
    let r = ring.widths(fine()).unwrap();
    assert_near(r.thinnest_stroke.width, 0.7, 2e-3);
    assert_near(r.thinnest_stroke.at.x, 4.65, 0.01);
    assert_near(r.widest_stroke.width, 1.3, 0.02);
    assert_near(r.smallest_opening.unwrap().width, 8.0, 0.02);
    // a bar from 1 mm to 1.5 mm over 20 mm, with straight ends. Its circle also touches the narrow
    // end
    let bar = widths(&polygon(&[
        (0.0, -0.5),
        (20.0, -0.75),
        (20.0, 0.75),
        (0.0, 0.5),
    ]));
    let slope = trig::atan2(0.25, 20.0);
    let c = 0.5 * trig::cos(slope) / (1.0 - trig::sin(slope));
    assert_near(bar.thinnest_stroke.width, 2.0 * c, 2e-3);
    assert_near(bar.widest_stroke.width, 1.5, 0.02);
    assert_eq!((bar.narrowest_gap, bar.smallest_opening), (None, None));
    // two notches of 90 degrees leave a neck of 0.8 mm between their tips
    let neck = widths(&polygon(&[
        (-5.0, -3.0),
        (-2.6, -3.0),
        (0.0, -0.4),
        (2.6, -3.0),
        (5.0, -3.0),
        (5.0, 3.0),
        (2.6, 3.0),
        (0.0, 0.4),
        (-2.6, 3.0),
        (-5.0, 3.0),
    ]));
    assert_near(neck.thinnest_stroke.width, 0.8, 1e-6);
    assert_near(neck.thinnest_stroke.at.len(), 0.0, 1e-6);
    assert_eq!(neck.narrowest_gap, None);
    // no edges of a triangle face each other, so its largest circle counts
    let t = widths(&polygon(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)]));
    assert_near(t.thinnest_stroke.width, 2.0, 0.01);
    assert_eq!(t.thinnest_stroke.width, t.widest_stroke.width);
}

#[test]
fn a_taper_is_as_narrow_as_at_its_end_whatever_else_is_measured() {
    for (half, slope) in [(5.5, 0.05), (10.5, 0.1), (12.5, 0.12)] {
        let taper = polygon(&[(0.0, -0.5), (100.0, -half), (100.0, half), (0.0, 0.5)]);
        // the circle that touches both sides and the narrow end
        let angle = trig::atan2(slope, 1.0);
        let right = trig::cos(angle) / (1.0 - trig::sin(angle));
        let alone = widths(&taper).thinnest_stroke;
        let beside = widths(&taper.join(&disc(0.7, -10.0, -10.0)).unwrap()).thinnest_stroke;
        assert_near(alone.width, right, 3e-3);
        assert_near(alone.at.x, 0.5 * right, 3e-3);
        assert_near(beside.width, alone.width, 1e-6);
    }
}

#[test]
fn a_blade_is_as_thin_as_before_its_point_and_a_slit_as_narrow() {
    // a handle that tapers from 3 mm to 1 mm, and a blade of 1 mm for 30 mm
    for point in [0.0, 0.5, 1.5, 3.0, 8.0] {
        let mut line = vec![(0.0, -1.5), (10.0, -1.5), (20.0, -0.5), (50.0, -0.5)];
        if point > 0.0 {
            line.push((50.0 + point, 0.0));
        }
        line.extend([(50.0, 0.5), (20.0, 0.5), (10.0, 1.5), (0.0, 1.5)]);
        let blade = polygon(&line);
        let w = widths(&blade).thinnest_stroke;
        assert!(w.width > 0.94 && w.width < 1.002 && w.at.x > 19.0, "{w:?}");
        let slit = spanned((-5.0, -8.0), (65.0, 8.0)).cut(&blade).unwrap();
        let gap = widths(&slit).narrowest_gap.unwrap().width;
        assert!(gap > 0.94 && gap < 1.002, "{gap}");
    }
    // points that close evenly have no width of their own, whatever their angle
    for half in [0.3, 1.0, 1.3] {
        let wedge = widths(&polygon(&[(0.0, -half), (20.0, 0.0), (0.0, half)]));
        assert_eq!(wedge.thinnest_stroke.width, wedge.widest_stroke.width);
        assert!(wedge.widest_stroke.width > 1.8 * half);
    }
}

#[test]
fn crescents_are_not_as_thin_as_their_points() {
    for shift in [0.1, 0.2, 0.3, 1.0, 3.0] {
        let moon = disc(5.0, 0.0, 0.0).cut(&disc(5.0, shift, 0.0)).unwrap();
        for tolerance in [Tolerance::STANDARD, fine()] {
            let w = moon.widths(tolerance).unwrap();
            assert_near(w.widest_stroke.width, shift, 0.02);
            assert!(w.thinnest_stroke.width > 0.7 * shift, "{w:?}");
        }
    }
}

#[test]
fn hair_thin_areas_and_thin_walls_of_large_ones_have_their_width() {
    let square = spanned((0.0, 0.0), (100.0, 100.0));
    for t in [0.002, 0.01, 0.025, 0.03, 0.06, 0.2] {
        // what is left of a square after a cut with one that lies a little beside it
        let w = widths(&square.cut(&spanned((t, t), (101.0, 101.0))).unwrap());
        assert_near(w.thinnest_stroke.width, t, 1e-4);
        assert!(w.widest_stroke.width >= 0.999 * t && w.narrowest_gap.is_none());
    }
    let frame = square.cut(&spanned((0.2, 0.2), (99.8, 99.8))).unwrap();
    let frame = widths(&frame);
    assert_near(frame.thinnest_stroke.width, 0.2, 1e-4);
    assert_near(frame.smallest_opening.unwrap().width, 99.6, 1e-3);
}

#[test]
fn a_gap_is_found_in_any_direction_and_at_any_distance() {
    let dot = disc(0.5, 0.0, 0.0);
    for (x, y) in [
        (14.0, 14.0),
        (12.0, 12.0),
        (15.0, 15.0),
        (1.3, 0.0),
        (0.0, 400.0),
        (-300.0, 200.0),
    ] {
        let w = widths(&dot.join(&moved(&dot, x, y)).unwrap());
        assert_near(w.narrowest_gap.unwrap().width, v2(x, y).len() - 1.0, 0.03);
    }
}

#[test]
fn a_bent_blade_keeps_its_width_up_to_its_point() {
    // a quarter of a ring, whose end is cut to a point over the last 1 to 4 mm
    for (radius, width) in [(5.0, 0.3), (12.0, 0.5), (12.0, 1.4)] {
        for point in [1.0, 4.0] {
            let outer = radius + width;
            let quarter = disc(outer, 0.0, 0.0)
                .cut(&disc(radius, 0.0, 0.0))
                .and_then(|ring| ring.common(&spanned((0.0, 0.0), (20.0, 20.0))))
                .unwrap();
            let tip = polygon(&[
                (radius - 1.0, -1.0),
                (outer + 1.0, -1.0),
                (outer + 1.0, point),
                (outer, point),
                (radius, 0.0),
            ]);
            let w = widths(&quarter.cut(&tip).unwrap()).thinnest_stroke;
            assert!(w.width > 0.9 * width && w.width < 1.05 * width, "{w:?}");
        }
    }
}
