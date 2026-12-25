//! What a model hears when it puts grips and textures on a part

use std::f64::consts::{PI, TAU};

use bloodcad::{
    Direction, Fault, FaultCode, FaultPlace, Font, FreeSurface, Grip, GripEnd, GripPattern,
    HeightMap, Length, LineEnds, OpenEnds, Point3, Quantity, Result, Skin, Solid, SurfaceOptions,
    TextOptions, Texture, TextureSpan, WallSide, degrees, mm,
};
use bloodcad_trig::{cos, sin};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn knob() -> Solid {
    Solid::cylinder(mm(15.0), mm(20.0), Point3::ORIGIN).unwrap()
}

fn front(part: &Solid) -> Skin {
    part.skin_at(at(0.0, -15.0, 10.0), Direction::Z).unwrap()
}

fn level(height: f64) -> HeightMap {
    HeightMap::from_formula(2, 2, |_, _| height).unwrap()
}

#[track_caller]
fn fault<T: std::fmt::Debug>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    assert!(!fault.hints.is_empty(), "{fault}");
    fault
}

/// The length that would have worked instead of the one that was asked for
#[track_caller]
fn what_works(fault: &Fault, asked: f64) -> Length {
    let found: Length = fault.measured.unwrap().typed().unwrap();
    assert!((found - mm(asked)).abs() < mm(1e-9), "{fault}");
    fault.required.unwrap().typed().unwrap()
}

#[test]
fn a_knob_gets_a_grip_with_whole_grooves() {
    let part = knob();
    let on = front(&part);
    let grip = Grip {
        pattern: GripPattern::Straight,
        ..Grip::new(mm(16.0))
    };
    let made = part.gripped(&on, grip).unwrap();
    // 94.25 mm around make 47 grooves of 2 mm
    assert_eq!(made.grooves, 47);
    assert!((made.pitch - mm(TAU * 15.0 / 47.0)).abs() < mm(1e-9));
    assert!(made.widest_pitch == made.pitch && made.crest < mm(0.05));
    assert!(made.solid.volume() < part.volume());
    // nothing stands out, and the ends of the knob stay as they were
    assert_eq!(made.solid.bounds(), part.bounds());

    let open = grip.ending(GripEnd::Open, GripEnd::Open);
    let through = part
        .gripped(
            &on,
            Grip {
                length: mm(22.0),
                ..open
            },
        )
        .unwrap();
    assert!(through.solid.volume() < made.solid.volume());
}

#[test]
fn a_grip_that_does_not_fit_hears_the_size_that_does() {
    let part = knob();
    let on = front(&part);
    let grip = |change: fn(&mut Grip)| {
        let mut grip = Grip::new(mm(16.0));
        change(&mut grip);
        part.gripped(&on, grip)
    };
    let wide = fault(grip(|g| g.pitch = mm(20.0)), FaultCode::BadPitch);
    let most = what_works(&wide, 20.0);
    assert_eq!(most, mm(17.13));
    let widest = Grip {
        pitch: most,
        ..Grip::new(mm(16.0))
    };
    assert_eq!(part.gripped(&on, widest).unwrap().grooves, 6);

    // a band of 1.5 mm has no room for two ends of 1 mm
    let short = fault(grip(|g| g.length = mm(1.5)), FaultCode::BadBand);
    assert_eq!(what_works(&short, 1.5), mm(2.0));
    let long = fault(grip(|g| g.length = mm(24.0)), FaultCode::OffFace);
    assert!(long.hints[0].contains("leave its end open"), "{long}");
    let steep = |g: &mut Grip| g.pattern = GripPattern::Diamond(degrees(88.0));
    fault(grip(steep), FaultCode::OutOfRange);
    fault(grip(|g| g.pitch = mm(0.0)), FaultCode::BadPitch);

    // facets of the knob hide the first 0.01 mm
    let shallow = fault(grip(|g| g.depth = mm(0.005)), FaultCode::BadSize);
    let least = what_works(&shallow, 0.005);
    assert!(least > mm(0.01) && least < mm(0.05), "{least}");
    let shown = Grip {
        depth: least,
        ..Grip::new(mm(16.0))
    };
    assert!(part.gripped(&on, shown).is_ok());

    let plate = Solid::block(mm(20.0), mm(20.0), mm(5.0), Point3::ORIGIN).unwrap();
    let top = plate.skin_at(at(0.0, 0.0, 2.5), Direction::Y);
    let flat = plate.gripped(&top.unwrap(), Grip::new(mm(10.0)));
    fault(flat, FaultCode::CannotClose);
}

#[test]
fn a_grip_deeper_than_its_wall_hears_the_deepest_that_is_not() {
    let part = knob();
    let bore = Solid::cylinder(mm(14.0), mm(30.0), at(0.0, 0.0, -5.0)).unwrap();
    let sleeve = part.cut(&bore).unwrap();
    let on = front(&sleeve);
    let deep = Grip {
        depth: mm(1.2),
        ..Grip::new(mm(16.0))
    };
    let through = fault(sleeve.gripped(&on, deep), FaultCode::ThroughWall);
    let most = what_works(&through, 1.2);
    assert!(most > mm(0.9) && most < mm(1.0), "{most}");
    assert!(
        sleeve
            .gripped(
                &on,
                Grip {
                    depth: most,
                    ..deep
                }
            )
            .is_ok()
    );
}

#[test]
fn a_texture_covers_a_vase_and_a_label_of_dots_runs_out() {
    let part = knob();
    let waves = HeightMap::from_formula(32, 2, |x, _| {
        // straight up and down again
        1.0 - (2.0 * x - 1.0).abs()
    })
    .unwrap();
    assert_eq!((waves.columns(), waves.rows()), (32, 2));
    let whole = part
        .whole_skin_at(at(0.0, -15.0, 3.0), Direction::Z)
        .unwrap();
    assert!((whole.length - mm(20.0)).abs() < mm(1e-9));
    let flutes = Texture::new(TextureSpan::Around(12), whole.length);
    let made = part
        .engraved_texture(&waves, &whole.skin, flutes, OpenEnds::Both)
        .unwrap();
    // half of the relief on average, over all of the side
    let taken = (part.volume() - made.solid.volume()).in_mm3();
    let wanted = TAU * 15.0 * 20.0 * 0.3;
    assert!((taken - wanted).abs() < 0.08 * wanted, "{taken} {wanted}");
    assert!(made.cell.x <= mm(0.4) && made.least_cell == made.cell);
    assert!(made.triangles > 24 && made.overhang.in_degrees().abs() < 1e-6);

    let patch = Texture {
        fade: mm(2.0),
        ..Texture::new(TextureSpan::Width(mm(10.0)), mm(10.0))
    };
    let raised = part
        .raised_texture(&level(1.0), &front(&part), patch)
        .unwrap();
    let high = raised.solid.bounds().low().y;
    assert!((high + mm(15.6)).abs() < mm(0.01), "{high}");
    assert!(raised.margin > mm(0.01) && raised.margin < mm(0.1));
}

#[test]
fn a_texture_that_does_not_fit_hears_why() {
    let part = knob();
    let on = front(&part);
    let raise = |texture: Texture| part.raised_texture(&level(1.0), &on, texture);
    let patch = |width: f64, height: f64| Texture::new(TextureSpan::Width(mm(width)), mm(height));
    let long = fault(raise(patch(95.0, 5.0)), FaultCode::OverlapsItself);
    let most = what_works(&long, 95.0);
    assert!(most > mm(94.2) && most < mm(94.25), "{most}");
    assert!(raise(patch(most.in_mm(), 5.0)).is_ok());
    let high = fault(raise(patch(5.0, 25.0)), FaultCode::OffFace);
    assert_eq!(high.required, None);
    fault(raise(patch(0.0, 5.0)), FaultCode::BadSize);
    let around = |copies: usize| Texture::new(TextureSpan::Around(copies), mm(5.0));
    fault(raise(around(0)), FaultCode::BadSize);

    let few = Texture {
        most_triangles: 10,
        ..around(4)
    };
    let fine = fault(raise(few), FaultCode::TooFine);
    assert_eq!(fine.required, Some(Quantity::number(10.0)));
    let needed = fine.measured.unwrap().value;
    let enough = Texture {
        most_triangles: needed as usize,
        ..few
    };
    assert_eq!(raise(enough).unwrap().triangles as f64, needed);

    // an open end has to pass the end of the part
    let short = part.engraved_texture(&level(0.0), &on, around(1), OpenEnds::High);
    fault(short, FaultCode::OffFace);

    // two rings of 1 mm meet in a wall of 1.5 mm
    let bore = Solid::cylinder(mm(13.5), mm(30.0), at(0.0, 0.0, -5.0)).unwrap();
    let sleeve = part.cut(&bore).unwrap();
    let deep = Texture {
        relief: mm(2.0),
        ..around(1)
    };
    let cut = |t| sleeve.engraved_texture(&level(0.0), &front(&sleeve), t, OpenEnds::None);
    let through = fault(cut(deep), FaultCode::ThroughWall);
    let most = what_works(&through, 2.0);
    assert!(most > mm(1.4) && most < mm(1.5), "{most}");
    assert!(
        cut(Texture {
            relief: most,
            ..deep
        })
        .is_ok()
    );

    let plate = Solid::block(mm(20.0), mm(20.0), mm(5.0), Point3::ORIGIN).unwrap();
    let flat = plate.whole_skin_at(at(0.0, 0.0, 2.5), Direction::Y);
    fault(flat, FaultCode::CannotClose);
    let off = part.whole_skin_at(at(0.0, -17.0, 5.0), Direction::Z);
    fault(off, FaultCode::NotFound);
}

#[test]
fn a_map_is_a_full_grid_of_numbers_from_0_to_1() {
    let bad = [
        (vec![vec![0.0, 1.0]], FaultCode::BadCount),
        (vec![vec![0.0, 1.0], vec![0.5]], FaultCode::BadCount),
        (vec![vec![0.0, 2.0], vec![0.5, 0.5]], FaultCode::OutOfRange),
    ];
    for (rows, code) in bad {
        fault(HeightMap::new(&rows), code);
    }
    let even = HeightMap::stretched(&[[7.0, 7.0], [7.0, 7.0]]);
    fault(even, FaultCode::OutOfRange);
    let photo = HeightMap::stretched(&[[0.0, 255.0], [51.0, 0.0]]).unwrap();
    assert_eq!(photo, HeightMap::new(&[[0.0, 1.0], [0.2, 0.0]]).unwrap());
}

#[test]
fn a_name_stays_level_around_a_cone() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fonts/inter/Inter-Bold-subset.ttf"
    );
    let font = Font::parse(&std::fs::read(path).unwrap()).unwrap();
    let cap = Solid::cone(mm(18.0), mm(12.0), mm(14.0), Point3::ORIGIN).unwrap();
    let on = cap.skin_at(at(0.0, -15.0, 7.0), Direction::Z).unwrap();
    let options = TextOptions {
        bend: on.bend(),
        ..TextOptions::default()
    };
    assert!(options.bend.unwrap() < mm(-38.0));
    let name = font.draw_with("AAAAAA", mm(6.0), &options).unwrap();
    let marked = cap.raised(&name, &on, mm(0.6)).unwrap();
    // the line under the letters follows the edge of the cap
    let bend = on.bend().unwrap().in_mm();
    for x in [
        name.bounds().low().x.in_mm(),
        name.bounds().high().x.in_mm(),
    ] {
        let up = -bend - (bend * bend - x * x).sqrt();
        let foot = on.place((mm(x), mm(up)), mm(0.0));
        assert!((foot.z - mm(7.0)).abs() < mm(1e-9), "{foot}");
    }
    assert!(marked.volume() > cap.volume() && marked.surface_count() == 1);
    assert_eq!(front(&knob()).bend(), None);
}

/// A sheet of 30 by 20 mm that is raised in the middle like a roof with a round ridge
fn ridge(high: f64) -> FreeSurface {
    FreeSurface::along(3, 9, SurfaceOptions::default(), |along, up| {
        let z = high * sin(PI * along);
        at(30.0 * along, 20.0 * up, z)
    })
    .unwrap()
}

#[test]
fn a_shade_of_no_simple_shape_takes_a_texture_on_both_sides() {
    let rings = SurfaceOptions {
        rows: LineEnds::Ring,
        columns: LineEnds::Open,
    };
    let shade = FreeSurface::along(5, 24, rings, |along, up| {
        let turn = TAU * along;
        let radius = 25.0 - 8.0 * up * up + 2.0 * sin(3.0 * turn) * (1.0 - up);
        at(radius * cos(turn), radius * sin(turn), 40.0 * up)
    })
    .unwrap();
    let wall = shade.with_thickness(mm(2.0), WallSide::Back).unwrap();
    let on = shade.whole_skin(Length::ZERO).unwrap();
    let high = on.size().y;
    assert!(high > mm(40.0) && high < mm(41.5), "{high}");
    let round = on.size().x;
    assert!(round > mm(TAU * 23.0) && round < mm(TAU * 26.0), "{round}");

    let waves = HeightMap::from_formula(24, 2, |x, _| 0.5 - 0.5 * cos(TAU * x)).unwrap();
    let flutes = Texture::new(TextureSpan::Around(20), high - mm(0.1));
    let outside = wall.raised_free_texture(&waves, &on, flutes).unwrap();
    assert!(outside.least_cell.x < outside.cell.x && outside.largest_cell.x > outside.cell.x);
    assert!(outside.skew > degrees(1.0) && outside.skew < degrees(45.0));
    // the map is half full on average, and the outside has a little more area than the middle of the
    // wall
    let mean = (outside.margin.in_mm() + 0.6) / 2.0;
    let area = (outside.solid.volume() - wall.volume()).in_mm3() / mean;
    let middle = wall.volume().in_mm3() / 2.0;
    assert!(area > middle && area < 1.08 * middle, "{area} for {middle}");

    // the inside lies behind the surface by the wall
    let within = shade.whole_skin(mm(-2.0)).unwrap();
    assert!(within.size().x < on.size().x);
    let small = Texture::new(TextureSpan::Width(mm(12.0)), mm(12.0));
    let inside = wall
        .engraved_free_texture(&level(0.0), &within, small, OpenEnds::None)
        .unwrap();
    let lost = (wall.volume() - inside.solid.volume()).in_mm3();
    assert!((lost - 144.0 * 0.6).abs() < 5.0, "{lost}");
}

#[test]
fn a_texture_that_does_not_fit_a_free_surface_hears_why() {
    let sheet = ridge(4.0);
    let part = sheet.with_thickness(mm(2.0), WallSide::Back).unwrap();
    let on = sheet.skin_at(0.5, 0.5, Length::ZERO).unwrap();
    assert!((on.spot().distance_to(at(15.0, 10.0, 4.0))) < mm(1e-6));
    let raise = |texture: Texture| part.raised_free_texture(&level(1.0), &on, texture);
    let patch = |width: f64, height: f64| Texture::new(TextureSpan::Width(mm(width)), mm(height));
    fault(raise(patch(10.0, 21.0)), FaultCode::OffFace);
    fault(raise(patch(40.0, 10.0)), FaultCode::OffFace);
    let around = Texture::new(TextureSpan::Around(3), mm(5.0));
    let open = fault(raise(around), FaultCode::CannotClose);
    assert!(open.hints[0].contains("rows"), "{open}");

    // the wall ends before the cut does, and the fault knows how deep it may go
    let deep = Texture {
        relief: mm(3.0),
        ..patch(10.0, 10.0)
    };
    let cut = |t| part.engraved_free_texture(&level(0.0), &on, t, OpenEnds::None);
    let most = what_works(&fault(cut(deep), FaultCode::ThroughWall), 3.0);
    assert!(most > mm(1.9) && most < mm(2.0), "{most}");
    let fits = Texture {
        relief: most,
        ..deep
    };
    assert!(cut(fits).is_ok());

    // the face of the wall is not 1 mm in front of the surface
    let above = sheet.skin_at(0.5, 0.5, mm(1.0)).unwrap();
    let lost = part.raised_free_texture(&level(1.0), &above, patch(5.0, 5.0));
    fault(lost, FaultCode::NotFound);
    let beyond = sheet.skin_at(1.5, 0.5, Length::ZERO).unwrap_err();
    assert_eq!(beyond.code, FaultCode::BadSize);
}

#[test]
fn a_texture_deeper_than_the_rim_of_a_funnel_names_the_depth_that_keeps_it() {
    // a hollow that opens towards the top leaves 0.6 mm there
    let funnel =
        |low: f64, high: f64| Solid::cone(mm(low), mm(high), mm(20.0), at(0.0, 0.0, 4.0)).unwrap();
    let part = Solid::cylinder(mm(12.0), mm(24.0), Point3::ORIGIN)
        .unwrap()
        .cut(&funnel(3.0, 11.4))
        .unwrap();
    let whole = part
        .whole_skin_at(at(0.0, -12.0, 12.0), Direction::Z)
        .unwrap();
    let cut = |relief: Length| {
        let texture = Texture {
            relief,
            ..Texture::new(TextureSpan::Around(1), whole.length)
        };
        part.engraved_texture(&level(0.0), &whole.skin, texture, OpenEnds::Both)
    };
    let through = fault(cut(mm(0.8)), FaultCode::ThroughWall);
    let most = what_works(&through, 0.8);
    assert!(most > mm(0.5) && most < mm(0.6), "{most}");
    let made = cut(most).unwrap();
    assert_eq!(made.solid.bounds().high().z, mm(24.0));
}

#[test]
fn an_open_grip_deeper_than_its_wall_hears_the_deepest_that_is_not() {
    let hole = Solid::cylinder(mm(14.5), mm(30.0), at(0.0, 0.0, -5.0)).unwrap();
    let sleeve = knob().cut(&hole).unwrap();
    let on = front(&sleeve);
    let grip = |depth: f64| Grip {
        depth: mm(depth),
        ..Grip::new(mm(22.0)).ending(GripEnd::Open, GripEnd::Open)
    };
    let through = fault(sleeve.gripped(&on, grip(0.8)), FaultCode::ThroughWall);
    let most = what_works(&through, 0.8);
    assert!(most > mm(0.4) && most < mm(0.5), "{through}");
    let made = sleeve.gripped(&on, grip(most.in_mm())).unwrap();
    assert_eq!(made.solid.surface_count(), sleeve.surface_count());
}

#[test]
fn an_open_grip_over_a_low_step_or_hole_names_it_instead_of_a_wall() {
    let base = Solid::cylinder(mm(10.0), mm(16.0), Point3::ORIGIN).unwrap();
    let neck = Solid::cylinder(mm(9.7), mm(20.0), Point3::ORIGIN).unwrap();
    let stepped = base.join(&neck).unwrap();
    let on = stepped.skin_at(at(0.0, -10.0, 5.0), Direction::Z).unwrap();
    let open = |depth: f64| Grip {
        pattern: GripPattern::Straight,
        depth: mm(depth),
        ..Grip::new(mm(32.0)).ending(GripEnd::Open, GripEnd::Open)
    };
    let blocked = fault(stepped.gripped(&on, open(0.8)), FaultCode::Blocked);
    assert!(blocked.reason.contains("step"), "{blocked}");
    assert!(!blocked.hints[0].contains("wall"), "{blocked}");
    assert!(matches!(
        blocked.place,
        Some(FaultPlace::Space(p)) if p.z > mm(16.0) && p.z < mm(20.0)
    ));
    let most = what_works(&blocked, 0.8);
    assert!(most > mm(0.25) && most <= mm(0.3), "{blocked}");
    assert!(stepped.gripped(&on, open(most.in_mm())).is_ok());

    // with both ends already open, a cross hole does not advise opening the ends
    let hole = Solid::block(mm(40.0), mm(4.0), mm(4.0), at(0.0, 0.0, 10.0)).unwrap();
    let bored = knob().cut(&hole).unwrap();
    let on = front(&bored);
    let over_hole = fault(bored.gripped(&on, open(0.8)), FaultCode::OffFace);
    assert!(over_hole.hints[0].contains("hole"), "{over_hole}");
    assert!(
        !over_hole.hints[0].contains("leave its end open"),
        "{over_hole}"
    );
}
