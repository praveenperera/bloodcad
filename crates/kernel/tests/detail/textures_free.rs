//! Textures on free surfaces: what fits, what is refused, and how fine the cells get

use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    BoxPosition, ControlOptions, DetailError,
    DetailErrorKind::{
        self, BadDepth, CannotClose, Creased, OffFace, OverlapsItself, Skin as OnSkin, TooDeep,
    },
    FreeSkin, FreeSurface, FreeformErrorKind, GuidedLoftOptions, LineEnds, LoftCourse, LoftOptions,
    Loop, ORIGIN, OverhangAngle, Plane, PlaneName, Profile, RectanglePosition, Section,
    SkinErrorKind, Solid, SurfaceOptions, Texture, TextureEnd, TextureOptions, TextureScale,
    TextureSpan::{Around, Width},
    Tolerance, V3, WallSide, block, loft_shaped,
    trig::{atan2, sin_cos_degrees},
    v2, v3,
};

use super::made::{assert_one_body, assert_sound, standing, upright};
use super::textures::{PLAIN, even};
use super::textures_around::bumps;
use crate::support::assert_near;

const RINGS: SurfaceOptions = SurfaceOptions {
    rows: LineEnds::Ring,
    columns: LineEnds::Open,
};

fn sized(o: TextureOptions, relief: f64, cell: f64) -> TextureOptions {
    TextureOptions { relief, cell, ..o }
}

fn wall(surface: &FreeSurface, thickness: f64) -> Solid {
    surface
        .with_thickness(thickness, WallSide::Back, PLAIN)
        .unwrap()
}

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

/// Why a texture is refused, and where
#[track_caller]
fn fault(made: Result<Texture, DetailError>) -> (DetailErrorKind, V3) {
    let e = made.expect_err("a refusal");
    (
        e.kind,
        e.spot().unwrap_or_else(|| panic!("{e} has no place")),
    )
}

/// A lampshade whose rings turn from round to a clover
fn shade() -> FreeSurface {
    FreeSurface::along(5, 24, RINGS, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (wave, _) = sin_cos_degrees(360.0 * 3.0 * u);
        let radius = 25.0 - 8.0 * v * v + 2.0 * wave * (1.0 - v);
        v3(radius * c, radius * s, 40.0 * v)
    })
    .unwrap()
}

#[test]
fn a_texture_on_a_drum_is_the_same_as_on_a_cylinder() {
    let surface = FreeSurface::along(4, 48, RINGS, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        v3(12.0 * c, 12.0 * s, 20.0 * v)
    })
    .unwrap();
    let free = surface.filled(PLAIN).unwrap();
    let on = surface.whole_skin(0.0).unwrap();
    assert_near(on.size().x, TAU * 12.0, 0.01);
    let o = sized(TextureOptions::new(Around(6), 16.0), 0.8, 0.5);
    let t = free
        .engraved_free_texture(&bumps(2), &on, o, PLAIN)
        .unwrap();
    let drum = upright(12.0, 20.0);
    let round = standing(&drum, v3(-12.0, 0.0, 10.0));
    let same = drum.engraved_texture(&bumps(2), &round, o, PLAIN).unwrap();
    let TextureScale::Free {
        least,
        largest,
        skew,
    } = t.scale
    else {
        panic!("{:?}", t.scale)
    };
    for share in [least, largest] {
        assert_near(share.x, 1.0, 1e-3);
        assert_near(share.y, 1.0, 1e-6);
    }
    assert!(skew < 0.01, "{skew}");
    assert_near(t.cell.x, same.cell.x, 1e-3);
    assert_near(t.margin, same.margin, 0.01);
    assert_near(
        free.volume() - t.solid.volume(),
        drum.volume() - same.solid.volume(),
        0.006 * TAU * 12.0 * 16.0,
    );
}

#[test]
fn a_texture_over_a_whole_ball_of_rings_closes_at_both_tips() {
    let ball = FreeSurface::along(13, 24, RINGS, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (up, out) = sin_cos_degrees(180.0 * v - 90.0);
        v3(15.0 * out * c, 15.0 * out * s, 15.0 * up)
    })
    .unwrap();
    let part = ball.filled(PLAIN).unwrap();
    let on = ball.whole_skin(0.0).unwrap();
    assert_near(on.size().y, PI * 15.0, 0.01);
    assert_near(on.size().x, TAU * 15.0, 0.01);
    let o = sized(TextureOptions::new(Around(12), on.size().y), 0.6, 0.6);
    let t = part.raised_free_texture(&bumps(8), &on, o, PLAIN).unwrap();
    assert_one_body(&t.solid, &part);
    assert_eq!(t.solid.euler(), 2);
    assert!(t.least_cell().x < 1e-9);
    // a piece of a map has no width at a tip
    let piece = TextureOptions::new(Width(10.0), on.size().y);
    let (why, at) = fault(part.raised_free_texture(&bumps(1), &on, piece, PLAIN));
    assert_eq!(why, OnSkin(SkinErrorKind::NoDirection));
    assert_near(at.distance_to(v3(0.0, 0.0, -15.0)), 0.0, 1e-6);
}

#[test]
fn a_texture_that_folds_in_a_valley_is_refused_with_the_place() {
    // a sheet with a valley of radius 2 along the middle
    let sheet = FreeSurface::along(40, 2, SurfaceOptions::default(), |u, v| {
        let x = 40.0 * v - 20.0;
        v3(20.0 * u, x, 4.0 - 4.0 / (1.0 + x * x / 16.0))
    });
    let sheet = sheet.unwrap();
    let part = sheet.down_to(level(-4.0), PLAIN).unwrap();
    let on = sheet.whole_skin(0.0).unwrap();
    let raise = |on: &FreeSkin, tall: f64, relief: f64| {
        let o = sized(TextureOptions::new(Width(16.0), tall), relief, 0.6);
        part.raised_free_texture(&bumps(1), on, o, PLAIN)
    };
    assert!(raise(&on, 30.0, 1.0).unwrap().solid.volume() > part.volume());
    let (why, at) = fault(raise(&on, 30.0, 2.5));
    assert_eq!(why, TooDeep);
    assert!(at.y.abs() < 1.5 && at.z.abs() < 0.6, "{at:?}");
    // away from the valley the same relief fits
    let beside = sheet.skin_at(0.5, 0.15, 0.0).unwrap();
    assert!(raise(&beside, 7.0, 2.5).unwrap().solid.volume() > part.volume());
}

#[test]
fn textures_that_do_not_fit_a_ring_are_refused_with_the_reason() {
    let shade = shade();
    let part = wall(&shade, 3.0);
    let on = shade.whole_skin(0.0).unwrap();
    let small = sized(TextureOptions::new(Width(12.0), 10.0), 0.5, 0.8);
    let raise = |s: &Solid, on: &FreeSkin, o: TextureOptions| {
        fault(s.raised_free_texture(&bumps(1), on, o, PLAIN))
    };
    let no_face = OnSkin(SkinErrorKind::OffSurface);
    let block_of = |size: V3, at: BoxPosition| block(size, at).unwrap();
    let elsewhere = block_of(v3(5.0, 5.0, 5.0), BoxPosition::Corner(ORIGIN));
    assert_eq!(raise(&elsewhere, &on, small).0, no_face);
    // half of the way through the wall there is no face
    let inside = shade.whole_skin(-1.5).unwrap();
    assert_eq!(raise(&part, &inside, small).0, no_face);
    let (why, end) = raise(
        &part,
        &on,
        TextureOptions {
            height: 60.0,
            ..small
        },
    );
    assert_eq!(why, OffFace);
    assert_near(end.z, 0.0, 1e-6);
    let long = TextureOptions {
        span: Width(400.0),
        ..small
    };
    assert_eq!(raise(&part, &on, long).0, OverlapsItself);
    // the part ends below the texture
    let low = block_of(
        v3(80.0, 80.0, 24.0),
        BoxPosition::Corner(v3(-40.0, -40.0, 0.0)),
    );
    let low = part.intersect(&low).unwrap();
    let (why, above) = raise(
        &low,
        &on,
        TextureOptions {
            height: 30.0,
            ..small
        },
    );
    assert_eq!(why, OffFace);
    assert!(above.z > 24.0, "{above:?}");
    // open ends do not let it through the wall
    let through = TextureOptions {
        low: TextureEnd::Open,
        high: TextureEnd::Open,
        ..sized(TextureOptions::new(Around(4), on.size().y), 3.4, 1.0)
    };
    let made = part.engraved_free_texture(&bumps(1), &on, through, PLAIN);
    assert_eq!(fault(made).0, OffFace);
}

#[test]
fn textures_that_do_not_fit_a_sheet_are_refused_with_the_reason() {
    let sheet = FreeSurface::along(3, 3, SurfaceOptions::default(), |u, v| {
        v3(20.0 * u, 20.0 * v, 0.0)
    })
    .unwrap();
    let slab = wall(&sheet, 3.0);
    let on = sheet.whole_skin(0.0).unwrap();
    let small = sized(TextureOptions::new(Width(10.0), 10.0), 0.5, 0.8);
    let raise = |o: TextureOptions| fault(slab.raised_free_texture(&bumps(1), &on, o, PLAIN));
    let around = TextureOptions {
        span: Around(1),
        ..small
    };
    let (why, at) = raise(around);
    assert_eq!(why, CannotClose);
    assert_near(at.distance_to(v3(10.0, 10.0, 0.0)), 0.0, 1e-6);
    let wide = TextureOptions {
        span: Width(30.0),
        ..small
    };
    let (why, at) = raise(wide);
    assert_eq!(why, OffFace);
    assert_near(at.distance_to(v3(0.0, 10.0, 0.0)), 0.0, 1e-6);
    let engrave = |relief: f64| {
        let o = TextureOptions { relief, ..small };
        slab.engraved_free_texture(&bumps(1), &on, o, PLAIN)
    };
    assert_eq!(fault(engrave(3.5)).0, OffFace);
    assert_eq!(engrave(0.01).unwrap_err().kind, BadDepth);
    let e = sheet.skin_at(1.5, 0.5, 0.0).unwrap_err();
    assert_eq!(e.kind, FreeformErrorKind::BadSize);
}

#[test]
fn a_texture_does_not_go_over_a_sharp_edge() {
    let square = |size: f64, z: f64| {
        Loop::rectangle(size, size, RectanglePosition::default())
            .unwrap()
            .on(level(z))
    };
    let tower = FreeSurface::loft(
        &[square(20.0, 0.0), square(16.0, 20.0)],
        &GuidedLoftOptions::default(),
    )
    .unwrap();
    let part = tower.filled(PLAIN).unwrap();
    let put = |on: &FreeSkin, o: TextureOptions| {
        part.raised_free_texture(&bumps(1), on, sized(o, 0.5, 0.8), PLAIN)
    };
    let whole = tower.whole_skin(0.0).unwrap();
    let (why, at) = fault(put(&whole, TextureOptions::new(Around(4), 12.0)));
    assert_eq!(why, Creased);
    assert_near(at.x.abs(), at.y.abs(), 0.9);
    // one of its sides has none
    let side = tower.skin_at(0.125, 0.5, 0.0).unwrap();
    let t = put(&side, TextureOptions::new(Width(12.0), 12.0)).unwrap();
    assert_one_body(&t.solid, &part);
}

#[test]
fn a_texture_covers_a_surface_whose_rows_and_columns_are_uneven() {
    let sheet = FreeSurface::along(6, 6, SurfaceOptions::default(), |u, v| {
        v3(20.0 * (u + u * u), 40.0 * (v + u * v * v), 0.0)
    })
    .unwrap();
    let part = wall(&sheet, 3.0);
    let on = sheet.whole_skin(0.0).unwrap();
    let area = 800.0 * 19.0 / 6.0;
    let size = on.size() - v2(0.03, 0.03);
    let o = sized(TextureOptions::new(Width(size.x), size.y), 0.6, 1.0);
    let t = part.raised_free_texture(&even(0.5), &on, o, PLAIN).unwrap();
    assert_sound(&t.solid);
    assert_near(
        t.solid.volume() - part.volume(),
        area * (0.3 + 0.5 * t.margin),
        2.0,
    );
    let o = TextureOptions {
        low: TextureEnd::Open,
        high: TextureEnd::Open,
        ..sized(
            TextureOptions::new(Width(on.size().x), on.size().y),
            0.6,
            1.0,
        )
    };
    let deep = part
        .engraved_free_texture(&even(0.5), &on, o, PLAIN)
        .unwrap();
    assert_sound(&deep.solid);
    assert_near(
        part.volume() - deep.solid.volume(),
        area * (0.3 + 0.5 * deep.margin),
        2.0,
    );
}

#[test]
fn large_triangles_of_a_flat_map_keep_to_a_curved_edge() {
    let sheet = FreeSurface::along(6, 6, SurfaceOptions::default(), |u, v| {
        v3(40.0 * u, 40.0 * v + 4.0 * u * (1.0 - u), 0.0)
    })
    .unwrap();
    let on = sheet.whole_skin(0.0).unwrap();
    let part = wall(&sheet, 3.0);
    let o = TextureOptions::new(Width(on.size().x - 0.03), 39.97);
    let t = part
        .raised_free_texture(&even(0.5), &on, sized(o, 0.6, 1.0), PLAIN)
        .unwrap();
    assert_sound(&t.solid);
    assert_near(
        t.solid.volume() - part.volume(),
        1600.0 * (0.3 + 0.5 * t.margin),
        1.5,
    );
}

#[test]
fn a_texture_goes_on_a_shaped_loft_whose_outlines_match_its_surface() {
    let rings = [
        (Loop::circle(12.0).unwrap(), 0.0),
        (Loop::ellipse(16.0, 11.0).unwrap(), 12.0),
        (Loop::circle(9.0).unwrap(), 26.0),
    ];
    let sections = rings
        .clone()
        .map(|(l, z)| Section::at_height(Profile::new(l).unwrap(), z));
    let smooth = LoftOptions {
        course: LoftCourse::Smooth { bulge: 2.0 },
        ..LoftOptions::default()
    };
    let part = loft_shaped(&sections, &smooth).unwrap();
    let wires = rings.map(|(l, z)| l.on(level(z)));
    let surface = FreeSurface::loft(
        &wires,
        &GuidedLoftOptions {
            bulge: 2.0,
            ..GuidedLoftOptions::default()
        },
    )
    .unwrap();
    let on = surface.whole_skin(0.0).unwrap();
    let o = sized(TextureOptions::new(Around(5), 18.0), 0.6, 0.7);
    let t = part.raised_free_texture(&bumps(1), &on, o, PLAIN).unwrap();
    assert_one_body(&t.solid, &part);
    assert!(t.margin < 0.1, "{}", t.margin);
    assert!(t.solid.volume() > part.volume());
}

#[test]
fn one_tight_bend_does_not_cost_triangles_all_over() {
    let rings = [(50.0, 0.0), (53.0, 20.0), (56.0, 40.0)].map(|(w, z)| {
        Loop::rounded_rectangle(w, w - 10.0, 5.0, RectanglePosition::default())
            .unwrap()
            .on(level(z))
    });
    let wall = FreeSurface::loft(&rings, &GuidedLoftOptions::default()).unwrap();
    let on = wall.whole_skin(0.0).unwrap();
    let part = wall.filled(PLAIN).unwrap();
    let tall = on.size().y - 4.0;
    let o = TextureOptions {
        relief: 1.0,
        ..TextureOptions::new(Around(1), tall)
    };
    let t = part
        .engraved_free_texture(&even(0.0), &on, o, PLAIN)
        .unwrap();
    assert_sound(&t.solid);
    let cells = on.size().x * tall / (t.cell.x * t.cell.y);
    let triangles = t.triangles as f64;
    assert!(
        triangles > 100.0 && triangles < 0.3 * cells,
        "{triangles} for {cells}"
    );
}

#[test]
fn a_texture_tells_of_the_lean_of_its_fade() {
    let drum = upright(15.0, 20.0);
    let on = standing(&drum, v3(0.0, -15.0, 10.0));
    let hanging = |s: &Solid, degrees: f64| s.overhang(OverhangAngle::new(degrees).unwrap());
    for (relief, fade, chord) in [(1.0, 1.0, 0.01), (1.0, 1.0, 0.05), (0.6, 0.8, 0.05)] {
        let o = TextureOptions {
            relief,
            fade,
            ..TextureOptions::new(Around(1), 12.0)
        };
        let tolerance = Tolerance::new(chord, 8.0).unwrap();
        let t = drum.raised_texture(&even(1.0), &on, o, tolerance).unwrap();
        // `overhang` counts from level, and joined triangles may lean a little more than their cells
        assert!(hanging(&t.solid, 89.0 - t.overhang) < 1e-6);
        assert!(hanging(&t.solid, 91.0 - t.overhang) > 50.0);
        // from the margin below the surface to the relief, over the length of the fade
        let wanted = atan2(relief + t.margin, fade).to_degrees();
        assert_near(t.overhang, wanted, 0.1);
    }
}

/// A sheet of 10 x 10 mm with some valleys side by side, each 0.028 mm deep in its middle over the
/// width of one alone
fn valleys(count: u32) -> FreeSurface {
    let mut knots = vec![0.0];
    for k in 0..=count {
        knots.extend([f64::from(k); 6]);
    }
    knots.push(f64::from(count));
    let last = 6 * count;
    let row = |y: f64| -> Vec<V3> {
        (0..=last)
            .map(|i| {
                let z = if i % 6 == 3 { -1.792 / 20.0 } else { 0.0 };
                v3(10.0 * f64::from(i) / f64::from(last), y, z)
            })
            .collect()
    };
    let options = ControlOptions {
        degree_along: 6,
        degree_up: 1,
        knots_along: Some(knots),
        ..ControlOptions::default()
    };
    FreeSurface::from_controls(&[row(0.0), row(10.0)], &options).unwrap()
}

#[test]
fn a_bend_between_the_corners_of_a_coarse_texture_is_not_stepped_over() {
    let sheet = valleys(1);
    let on = sheet.whole_skin(0.0).unwrap();
    let o = sized(TextureOptions::new(Width(on.size().x), 10.0), 0.6, 20.0);
    let t = wall(&sheet, 2.0)
        .raised_free_texture(&even(1.0), &on, o, PLAIN)
        .unwrap();
    assert_sound(&t.solid);
    // the sheet does not bend at all at its corners
    let top = t.solid.nearest(v3(5.0, 5.0, 2.0)).unwrap();
    assert_near(top.z, 0.572, 0.01);
    // every valley of a row bends with a radius of 1.49 mm, and all corners of the first net lie
    // between them
    let row = valleys(10);
    let on = row.whole_skin(0.0).unwrap();
    let part = wall(&row, 1.0);
    let o = TextureOptions::new(Width(on.size().x), 10.0);
    let raise = |relief: f64| {
        let o = sized(o, relief, on.size().x / 10.0);
        part.raised_free_texture(&even(1.0), &on, o, PLAIN)
    };
    let (why, at) = fault(raise(2.0));
    assert_eq!(why, TooDeep);
    assert_near(at.x - at.x.floor(), 0.5, 0.15);
    assert!(raise(1.2).unwrap().solid.volume() > part.volume() + 100.0);
}
