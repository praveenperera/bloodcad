use std::f64::consts::{PI, TAU};

use feruscad_kernel::trig::{atan, cos, hypot};
use feruscad_kernel::{
    Affine2, BoxPosition, Budget, DetailErrorKind, Direction, Drawing, Font, Grip, GripEnd,
    GripOptions, GripPattern, HeightMap, Loop, Nozzle, PrintedFace, Profile, ReliefPrint, Skin,
    Solid, TextOptions, TextureOptions, TextureSpan, Tolerance, V2, block, v2, v3,
};

use super::made::{bar, pointed, standing, upright};
use crate::support::assert_near;

const PLAIN: Tolerance = Tolerance::STANDARD;
const USUAL: Nozzle = Nozzle::STANDARD;

/// Whether the strokes and the gaps of a drawing hold
fn holds(n: Nozzle, d: &Drawing) -> (bool, bool) {
    let l = n.legibility(d).unwrap();
    (l.strokes_hold, l.gaps_hold)
}

fn plain(x: f64, y: f64) -> Drawing {
    bar(x, y).into()
}

/// A rectangle by its corners
fn patch(low: V2, high: V2) -> Drawing {
    let middle = (low + high) * 0.5;
    plain(high.x - low.x, high.y - low.y)
        .moved(Affine2::shift(middle.x, middle.y))
        .unwrap()
}

fn disk_with_hole(outer: f64, inner: f64) -> Drawing {
    let holes = vec![Loop::circle(inner).unwrap()];
    Profile::with_holes(Loop::circle(outer).unwrap(), holes)
        .unwrap()
        .into()
}

#[test]
fn strokes_and_gaps_hold_from_the_width_of_the_line_on() {
    for (width, is_wide) in [(0.4, false), (0.5, true), (2.0, true)] {
        let stroke = plain(width, 5.0);
        assert_eq!(holds(USUAL, &stroke), (is_wide, true), "{width}");
        let found = USUAL.legibility(&stroke).unwrap().widths.thinnest_stroke;
        assert_near(found.width, width, 1e-3);
        // two blocks with a gap of that width
        let block = plain(3.0, 5.0);
        let other = block.moved(Affine2::shift(3.0 + width, 0.0)).unwrap();
        let pair = block.join(&other).unwrap();
        assert_eq!(holds(USUAL, &pair), (true, is_wide), "{width}");
        let w = USUAL.legibility(&pair).unwrap().widths;
        assert_near(w.widest_stroke.width, 3.0, 0.01);
        assert_near(w.narrowest_gap.unwrap().width, width, 1e-3);
    }
    // a line fits into 0.47 mm, but a slicer needs more to print it
    assert_eq!(holds(USUAL, &plain(0.47, 5.0)), (false, true));
    assert_near(USUAL.least_stroke(), 0.5, 1e-9);
    assert_near(USUAL.least_stroke_on_bed(), 0.55, 1e-9);
    // a finer nozzle draws the thin bar too
    let fine = Nozzle::new(0.25, 0.1).unwrap();
    assert!(holds(fine, &plain(0.35, 5.0)).0);
    // round shapes count as well as straight ones: a ring of 0.3 mm around a hole
    assert!(!holds(USUAL, &disk_with_hole(3.0, 2.7)).0);
    assert_eq!(holds(USUAL, &disk_with_hole(3.0, 0.15)), (true, false));
}

#[test]
fn a_drawing_too_large_for_the_picture_and_a_line_that_is_none_are_refused() {
    let e = USUAL.legibility(&plain(400.0, 300.0)).unwrap_err();
    assert_eq!(e.kind, DetailErrorKind::TooFine);
    assert!(holds(USUAL, &plain(100.0, 80.0)).0);
    for (line, layer) in [
        (0.0, 0.1),
        (f64::NAN, 0.1),
        (0.4, 0.5),
        (0.4, f64::NAN),
        (6.0, 0.2),
    ] {
        let e = Nozzle::new(line, layer).unwrap_err();
        assert_eq!(e.kind, DetailErrorKind::BadNozzle, "{line} by {layer}");
    }
}

#[test]
fn the_depth_of_a_detail_counts_in_layers_on_top_and_in_lines_on_the_side() {
    for (depth, face, depth_shows, ledges_hold) in [
        (0.4, PrintedFace::Up, true, true),
        (0.3, PrintedFace::Up, false, true),
        (3.0, PrintedFace::Up, true, true),
        (0.225, PrintedFace::Upright, true, true),
        (0.2, PrintedFace::Upright, false, true),
        (0.9, PrintedFace::Upright, true, true),
        (1.0, PrintedFace::Upright, true, false),
    ] {
        let wanted = ReliefPrint {
            depth_shows,
            ledges_hold,
        };
        assert_eq!(USUAL.relief(depth, face), wanted, "{depth} {face:?}");
    }
}

fn gripped(part: &Solid, on: &Skin, options: GripOptions) -> Grip {
    part.gripped(on, options, PLAIN).unwrap()
}

/// Straight grooves that pass both ends of the part
fn open(length: f64) -> GripOptions {
    GripOptions {
        pattern: GripPattern::Straight,
        low: GripEnd::Open,
        high: GripEnd::Open,
        ..GripOptions::new(length)
    }
}

#[test]
fn a_grip_loses_the_tips_that_a_round_line_cannot_fill() {
    let part = upright(18.0, 30.0);
    let on = standing(&part, v3(0.0, -18.0, 15.0));
    let printed = |options| USUAL.grip(gripped(&part, &on, options).narrowest());
    let common = gripped(&part, &on, GripOptions::new(20.0));
    let p = USUAL.grip(common.narrowest());
    // a wedge 1.98 mm wide and 0.57 deep, with sides 1.144 times as long as half of its width
    let full = 0.6 - common.crest;
    let half = 0.5 * common.pitch;
    let wanted = full - 0.45 * (hypot(half, full) / half - 1.0);
    assert_near(p.depth_left, wanted, 1e-9);
    assert!(p.holds);
    // 12 rows fill the band, so the pyramids and the ends rise by the depth over 1.67 mm
    assert_near(p.overhang, atan(full * 12.0 / 20.0).to_degrees(), 0.05);
    // too fine, too deep for the pitch, too steep for a print without support
    let finer = GripOptions {
        pitch: 0.7,
        depth: 0.4,
        ..GripOptions::new(20.0)
    };
    assert_eq!(printed(finer).depth_left, 0.0);
    let deeper = GripOptions {
        pitch: 1.0,
        depth: 1.2,
        ..GripOptions::new(20.0)
    };
    assert!(!printed(deeper).holds);
    let steep = printed(GripOptions {
        pattern: GripPattern::Diamond(60.0),
        depth: 0.8,
        ..GripOptions::new(20.0)
    });
    assert!(steep.overhang > 45.0 && !steep.holds);
    // straight grooves only lean at their ends
    let straight = printed(open(34.0));
    assert_eq!(straight.overhang, 0.0);
    assert!(straight.holds);
    // on a cone the narrow end decides
    let taper = pointed(18.0, 9.0, 30.0, PLAIN);
    let options = GripOptions {
        pattern: GripPattern::Straight,
        ..GripOptions::new(20.0)
    };
    let g = gripped(&taper, &standing(&taper, v3(0.0, -13.5, 15.0)), options);
    let narrow = 13.5 - 10.0 * 9.0 / hypot(30.0, 9.0);
    assert_near(g.narrowest().pitch, g.pitch * narrow / 13.5, 1e-9);
}

#[test]
fn a_grip_whose_flanks_lean_too_much_does_not_hold() {
    let part = upright(18.0, 30.0);
    let on = standing(&part, v3(0.0, -18.0, 15.0));
    let diagonal = |length, end| GripOptions {
        pattern: GripPattern::Diagonal(30.0),
        depth: 1.0,
        low: end,
        high: end,
        ..GripOptions::new(length)
    };
    // the grooves lean by 30 degrees and rise over 1 mm at the ends, and both add up
    let ends = gripped(&part, &on, diagonal(20.0, GripEnd::RunOut(1.0)));
    assert!(!USUAL.grip(ends.narrowest()).holds);
    // beyond the part an end does not count
    let past = gripped(&part, &on, diagonal(40.0, GripEnd::Open));
    assert!(USUAL.grip(past.narrowest()).holds);
}

#[test]
fn every_stroke_and_every_gap_is_judged_on_its_own() {
    let at = |a: (f64, f64), b: (f64, f64)| patch(v2(a.0, a.1), v2(b.0, b.1));
    let join = |a: &Drawing, b: &Drawing| a.join(b).unwrap();
    let cut = |a: &Drawing, b: &Drawing| a.cut(b).unwrap();
    let block = at((0.0, 0.0), (5.0, 5.0));
    let dot = at((20.0, 0.0), (20.3, 0.3));
    let pair = join(&block, &at((8.0, 0.0), (13.0, 5.0)));
    // a bridge breaks while a dot gets lost, so the number of areas stays the same
    let bridged = join(&pair, &at((4.0, 2.0), (9.0, 2.25)));
    let whole = at((0.0, 0.0), (8.0, 8.0));
    // a tail thinner than the cells of the picture
    let tailed = join(&block, &at((4.0, 2.01), (12.0, 2.02)));
    let slit = |x: f64| cut(&whole, &at((4.0, 4.0), (x, 9.0)));
    let two_holes = cut(
        &cut(&whole, &at((1.0, 1.0), (3.9, 7.0))),
        &at((4.1, 1.0), (7.0, 7.0)),
    );
    let cases = [
        ("a pair", pair.clone(), (true, true)),
        ("a bridge", bridged.clone(), (false, true)),
        ("a bridge and a dot", join(&bridged, &dot), (false, true)),
        ("a dot", join(&block, &dot), (false, true)),
        (
            "a tail",
            join(&block, &at((4.0, 2.0), (12.0, 2.25))),
            (false, true),
        ),
        ("a hair", tailed.clone(), (false, true)),
        ("a slit", slit(4.25), (true, false)),
        (
            "a crack",
            cut(&whole, &at((4.01, 4.0), (4.02, 9.0))),
            (true, false),
        ),
        (
            "a hair beside another block",
            join(&tailed, &at((6.0, 2.52), (12.0, 5.0))),
            (false, true),
        ),
        (
            "a hair beside its own block",
            join(&tailed, &at((4.0, 2.52), (12.0, 5.0))),
            (false, true),
        ),
        ("a wide slit", slit(4.5), (true, true)),
        ("a wall between two holes", two_holes, (false, true)),
    ];
    for (name, d, wanted) in cases {
        assert_eq!(holds(USUAL, &d), wanted, "{name}");
    }
}

#[test]
fn bold_capitals_hold_from_9_mm_on_and_small_letters_from_11_mm() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fonts/inter/Inter-Bold-subset.ttf"
    );
    let font = Font::parse(std::fs::read(path).unwrap()).unwrap();
    let read = |text: &str, size: f64| {
        let options = TextOptions {
            size,
            ..TextOptions::default()
        };
        holds(USUAL, &font.draw(text, &options).unwrap())
    };
    for size in [9.0, 25.0] {
        for text in ["ABCDEFGHIJKLM", "NOPQRSTUVWXYZ", "0123456789"] {
            assert_eq!(read(text, size), (true, true), "{text} {size}");
        }
    }
    for (size, wanted) in [(9.0, (false, true)), (11.0, (true, true))] {
        assert_eq!(read("abcdefghijklmnopqrstuvwxyz", size), wanted, "{size}");
    }
    // the thinnest stroke has 0.47 mm here, so a line fits into it, but a slicer needs more
    assert_eq!(read("FerusCAD", 8.0), (false, true));
    assert!(!read("FerusCAD", 3.0).0);
}

/// Samples in the middle of the pixels, from the top left corner
fn map(columns: usize, rows: usize, height: impl Fn(f64, f64) -> f64) -> HeightMap {
    let share = |i: usize, n: usize| (i as f64 + 0.5) / n as f64;
    let rows: Vec<Vec<f64>> = (0..rows)
        .map(|r| {
            (0..columns)
                .map(|c| height(share(c, columns), share(r, rows)))
                .collect()
        })
        .collect();
    HeightMap::new(&rows).unwrap()
}

fn wave(turns: f64) -> f64 {
    0.5 + 0.5 * cos(turns * TAU)
}

#[test]
fn the_lean_of_a_cone_counts_as_overhang() {
    // gets wider towards the top by 45 degrees
    let funnel = pointed(8.0, 28.0, 20.0, PLAIN);
    let place = v3(0.0, -18.0, 10.0);
    let on = standing(&funnel, place);
    // the flanks of straight grooves lean a little less than the cone
    let straight = gripped(&funnel, &on, open(40.0)).overhang;
    assert!(straight > 40.0 && straight < 45.1, "{straight}");
    // a pattern leans out farther, and printed the other way around the cone leans inwards
    let up = gripped(&funnel, &on, GripOptions::new(14.0)).narrowest();
    let over = funnel.skin_at(place, Direction::Z.reversed()).unwrap();
    let down = gripped(&funnel, &over, GripOptions::new(14.0)).narrowest();
    assert!(up.overhang > 53.0 && !USUAL.grip(up).holds);
    assert_eq!(down.overhang, 0.0);
    assert!(USUAL.grip(down).holds);
    let bumps = map(8, 8, |x, y| 0.5 + 0.5 * cos(TAU * x) * cos(TAU * y));
    let options = TextureOptions::new(TextureSpan::Width(8.0), 8.0);
    let t = funnel.raised_texture(&bumps, &on, options, PLAIN).unwrap();
    assert!(t.overhang > 46.0);
    assert!(!USUAL.texture(&t.shape, PrintedFace::Upright).holds);
}

#[test]
fn a_nozzle_loses_waves_as_short_as_two_lines_and_keeps_long_ones() {
    // a pattern far finer than the line, whose period fits between the places on the rim of the
    // line
    let fine = map(320, 2, |x, _| wave(40.0 * x));
    let block = block(v3(10.0, 10.0, 5.0), BoxPosition::Center(v3(0.0, 0.0, 0.0))).unwrap();
    let top = block.skin_at(v3(0.0, 0.0, 2.5), Direction::Y).unwrap();
    let options = TextureOptions {
        cell: 0.004,
        ..TextureOptions::new(TextureSpan::Width(40.0 * 0.02857), 0.05)
    };
    let patch = block.raised_texture(&fine, &top, options, PLAIN).unwrap();
    let lost = USUAL.texture(&patch.shape, PrintedFace::Up);
    assert!(lost.detail_left < 0.05 && !lost.holds, "{lost:?}");
    // once around is 37.7 mm
    let part = upright(6.0, 20.0);
    let on = standing(&part, v3(0.0, -6.0, 10.0));
    let waves = map(24, 4, |x, _| wave(x));
    // of 0.54 mm, half a line has to be left
    for (copies, low, high) in [(47, 0.0, 0.2), (23, 0.6, 0.8), (6, 0.97, 1.0)] {
        let options = TextureOptions {
            cell: 0.1,
            ..TextureOptions::new(TextureSpan::Around(copies), 3.0)
        };
        let t = part.raised_texture(&waves, &on, options, PLAIN).unwrap();
        let p = USUAL.texture(&t.shape, PrintedFace::Upright);
        assert!((low..=high).contains(&p.detail_left), "{copies}: {p:?}");
        assert!((p.depth_left > 0.225) == (copies < 45), "{copies}: {p:?}");
        assert_eq!(
            (p.depth_shows, p.holds),
            (copies < 45, copies < 45),
            "{copies}"
        );
        assert_near(p.overhang, 0.0, 1e-6);
    }
}

#[test]
fn waves_up_a_wall_print_as_far_as_their_slope_allows() {
    let part = upright(12.0, 20.0);
    let on = standing(&part, v3(0.0, -12.0, 10.0));
    let up = map(4, 96, |_, y| wave(4.0 * y));
    // 0.54 mm high and 1.5 mm long lean out by 49 degrees, and less when longer
    for (length, is_flat) in [(1.5, false), (3.0, true)] {
        let options = TextureOptions {
            cell: 0.1,
            ..TextureOptions::new(TextureSpan::Width(4.0), 4.0 * length)
        };
        let t = part.raised_texture(&up, &on, options, PLAIN).unwrap();
        let p = USUAL.texture(&t.shape, PrintedFace::Upright);
        let slope = atan(PI * (0.6 - t.margin) / length).to_degrees();
        assert_near(p.overhang, slope, 2.0);
        assert_eq!(p.holds, is_flat, "{length}");
        // on a face that looks up nothing leans out
        let flat = USUAL.texture(&t.shape, PrintedFace::Up);
        assert_eq!(flat.overhang, 0.0);
        // the line leaves 0.27 mm of the short waves, which is less than two layers
        assert_eq!(flat.depth_left, p.depth_left);
        assert_near(flat.depth_left, if is_flat { 0.49 } else { 0.27 }, 0.01);
        assert_eq!((flat.depth_shows, flat.holds), (is_flat, is_flat));
    }
}

#[test]
fn a_ridge_that_the_line_cannot_draw_adds_nothing_to_the_depth() {
    let plate = block(v3(20.0, 20.0, 5.0), BoxPosition::Center(v3(0.0, 0.0, 2.5))).unwrap();
    let on = plate.skin_at(v3(0.0, 0.0, 5.0), Direction::Y).unwrap();
    // two waves of 0.325 mm, which is less than two layers, and a ridge of 0.1 mm width on them
    let row: Vec<f64> = (0..120)
        .map(|c| 0.325 * (1.0 - cos(2.0 * TAU * f64::from(c) / 120.0)))
        .collect();
    let mut ridge = row.clone();
    ridge[30] = 1.0;
    let printed = |row: &[f64], relief: f64| {
        let map = HeightMap::new(&vec![row.to_vec(); 4]).unwrap();
        let options = TextureOptions {
            relief,
            cell: 0.1,
            ..TextureOptions::new(TextureSpan::Width(12.0), 4.0)
        };
        let t = plate.raised_texture(&map, &on, options, PLAIN).unwrap();
        USUAL.texture(&t.shape, PrintedFace::Up)
    };
    let with_ridge = printed(&ridge, 0.5);
    assert!(
        !with_ridge.depth_shows && !with_ridge.holds,
        "{with_ridge:?}"
    );
    // the same waves as high as the ridge show
    let high: Vec<f64> = row.iter().map(|h| h / 0.65).collect();
    assert!(printed(&high, 0.5).depth_shows);
    assert!(!printed(&high, 0.325).depth_shows);
}

#[test]
fn a_judge_of_drawings_stops_when_its_budget_is_used_up() {
    // the way to the picture of a rectangle is short, and the 21 million cells of this one are not
    let spent = Budget {
        time: Some(std::time::Duration::from_millis(20)),
        ..Budget::default()
    }
    .run(|| {
        // the work sees the limit by itself, and not only the budget around it
        let e = USUAL.legibility(&plain(250.0, 180.0)).unwrap_err();
        assert!(matches!(e.kind, DetailErrorKind::Shape(_)), "{e:?}");
        e.kind.to_string()
    });
    assert!(spent.is_err());
}
