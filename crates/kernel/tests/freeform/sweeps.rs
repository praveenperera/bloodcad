//! Skins of outlines that follow a path, against the solids of the same sweeps

use std::f64::consts::PI;

use feruscad_kernel::{
    Direction, FreeSurface, FreeformErrorKind, Hand, Loop, ORIGIN, Profile, ShapeErrorKind,
    SizeStop, Solid, SurfaceSweepError, SurfaceSweepOptions, SweepChange, SweepError, SweepFrame,
    SweepGuides, SweepSize, SweepStop, SweepTwist, Tolerance, TurnOptions, WallSide, Wire, sweep,
    sweep_between, trig::sin_cos_degrees, v2, v3,
};

use super::{assert_near, assert_sound};

fn circle(radius: f64) -> Loop {
    Loop::circle(radius).unwrap()
}

fn ellipse(rx: f64, ry: f64) -> Loop {
    Loop::ellipse(rx, ry).unwrap()
}

fn filled(outline: &Loop) -> Profile {
    Profile::new(outline.clone()).unwrap()
}

fn stops(outlines: &[(Loop, f64)]) -> Vec<SweepStop> {
    let stop = |(outline, at): &(Loop, f64)| SweepStop {
        profile: filled(outline),
        at: *at,
    };
    outlines.iter().map(stop).collect()
}

fn plain() -> SurfaceSweepOptions {
    SurfaceSweepOptions::default()
}

fn ring(radius: f64) -> Wire {
    Wire::circle(radius, TurnOptions::default()).unwrap()
}

fn skin(outline: &Loop, path: &Wire, options: &SurfaceSweepOptions) -> FreeSurface {
    FreeSurface::sweep(outline, path, options).unwrap()
}

#[track_caller]
fn solid_of(s: &FreeSurface) -> Solid {
    let made = s.filled(Tolerance::STANDARD).unwrap();
    assert_sound(&made);
    made
}

/// Why an outline gives no skin along a path
#[track_caller]
fn refused(outline: &Loop, path: &Wire, options: &SurfaceSweepOptions) -> SurfaceSweepError {
    FreeSurface::sweep(outline, path, options).unwrap_err()
}

/// How far a surface is from the nearest place of a solid, at most
fn gap_from(s: &FreeSurface, part: &Solid) -> f64 {
    let mut most = 0f64;
    for j in 0..=17 {
        for i in 0..23 {
            let spot = s.spot(f64::from(i) / 23.0, f64::from(j) / 17.0).unwrap();
            most = most.max((part.nearest(spot.at).unwrap() - spot.at).len());
        }
    }
    most
}

#[test]
fn the_skin_of_a_bent_pipe_keeps_its_distance_from_the_path() {
    let corners = [ORIGIN, v3(0.0, 0.0, 30.0), v3(40.0, 0.0, 30.0)];
    let path = Wire::bent(&corners, 12.0).unwrap();
    let pipe = skin(&circle(4.0), &path, &plain());
    let bar = sweep(&filled(&circle(4.0)), &path, &plain().solid()).unwrap();
    assert!(gap_from(&pipe, &bar) < 0.02);
    // a wall whose middle is as long as the path
    let wall = pipe
        .with_thickness(1.0, WallSide::Back, Tolerance::STANDARD)
        .unwrap();
    assert_sound(&wall);
    let length = path.length();
    assert_near(wall.volume(), PI * (16.0 - 9.0) * length, 0.06 * length);
}

#[test]
fn the_skin_of_a_sweep_turns_and_grows_as_the_sweep_does() {
    let path = Wire::bezier(&[
        ORIGIN,
        v3(0.0, 0.0, 30.0),
        v3(25.0, 10.0, 30.0),
        v3(30.0, 30.0, 60.0),
    ])
    .unwrap();
    let options = SurfaceSweepOptions {
        twist: SweepTwist::Total(90.0),
        size: SweepSize::To(1.4),
        ..plain()
    };
    let outline = ellipse(8.0, 5.0);
    let part = sweep(&filled(&outline), &path, &options.solid()).unwrap();
    let skin = skin(&outline, &path, &options);
    assert!(gap_from(&skin, &part) < 0.03);
    assert_near(
        solid_of(&skin).volume(),
        part.volume(),
        0.003 * part.volume(),
    );
}

#[test]
fn the_skin_of_a_sweep_between_two_rails_touches_both() {
    let path = Wire::line(ORIGIN, v3(0.0, 0.0, 40.0)).unwrap();
    // rails at x = 6 to 14 and x = -6 to -1 move the outline to one side while it grows
    let rail = |from: f64, to: f64| {
        let places = [(from, 0.0), (from, 15.0), (to, 25.0), (to, 40.0)];
        Wire::bezier(&places.map(|(x, z)| v3(x, 0.0, z))).unwrap()
    };
    let (right, left) = (rail(6.0, 14.0), rail(-6.0, -1.0));
    let options = SurfaceSweepOptions {
        up: Direction::Y,
        size: SweepSize::Guides(SweepGuides {
            right: Some(right.clone()),
            left: Some(left.clone()),
            ..SweepGuides::default()
        }),
        tolerance: Tolerance::new(0.003, 3.0).unwrap(),
        ..plain()
    };
    // an outline that stays, and one that changes on its way
    for end in [ellipse(6.0, 4.0), circle(6.0)] {
        let stops = stops(&[(ellipse(6.0, 4.0), 0.0), (end, 1.0)]);
        let part = solid_of(&FreeSurface::sweep_between(&stops, &path, &options).unwrap());
        for rail in [&right, &left] {
            for i in 1..8 {
                let at = rail.curves()[0].at(f64::from(i) / 8.0);
                assert!((part.nearest(at).unwrap() - at).len() < 0.02);
            }
        }
        // both join the outlines in their own way between the stops
        let other = sweep_between(&stops, &path, SweepChange::SMOOTH, &options.solid()).unwrap();
        assert_near(part.volume(), other.volume(), 0.006 * part.volume());
    }
}

#[test]
fn the_skin_of_a_closed_sweep_is_a_ring_without_ends() {
    let part = solid_of(&skin(&circle(5.0), &ring(18.0), &plain()));
    assert_eq!(part.euler(), 0);
    assert_near(part.volume(), 2.0 * PI * PI * 18.0 * 25.0, 20.0);
    // half a turn puts an ellipse back onto itself, but its rows arrive on the other side
    let turned = SurfaceSweepOptions {
        twist: SweepTwist::Total(180.0),
        ..plain()
    };
    assert_eq!(
        refused(&ellipse(5.0, 3.0), &ring(18.0), &turned),
        SurfaceSweepError::Sweep(SweepError::Mismatch)
    );
}

#[test]
fn the_skin_of_a_sweep_changes_from_stop_to_stop() {
    let path = Wire::arc_through(ORIGIN, v3(10.0, 0.0, 24.0), v3(34.0, 0.0, 34.0)).unwrap();
    let changing = stops(&[
        (circle(9.0), 0.0),
        (ellipse(6.0, 8.0), 0.4),
        (circle(5.0), 1.0),
    ]);
    let options = |bulge: f64| SurfaceSweepOptions { bulge, ..plain() };
    let change = SweepChange::Smooth { bulge: 0.5 };
    let part = sweep_between(&changing, &path, change, &plain().solid()).unwrap();
    let skin = FreeSurface::sweep_between(&changing, &path, &options(0.5)).unwrap();
    assert!(gap_from(&skin, &part) < 0.03);

    // where the walls swing past their outlines, the place is one on the path and not on the
    // straight way that is tried first
    let refused = FreeSurface::sweep_between(&changing, &path, &options(0.0)).unwrap_err();
    let SurfaceSweepError::Surface(refused) = refused else {
        panic!("{refused}");
    };
    assert!(matches!(refused.kind, FreeformErrorKind::Bulges { by } if by > 0.0 && by < 0.5));
    let at = refused.place.unwrap();
    let off = (0..=1000).map(|i| (path.at(f64::from(i) / 1000.0).unwrap() - at).len());
    assert!(off.fold(f64::INFINITY, f64::min) < 0.05);

    let around = stops(&[(circle(3.0), 0.0), (circle(4.0), 1.0)]);
    assert_eq!(
        FreeSurface::sweep_between(&around, &ring(30.0), &plain()).unwrap_err(),
        SurfaceSweepError::Sweep(SweepError::Mismatch)
    );
    // stops that do not rise from 0 to 1
    let line = Wire::line(ORIGIN, v3(0.0, 0.0, 40.0)).unwrap();
    for at in [[0.1, 1.0], [0.0, 0.9], [1.0, 0.0]] {
        let wrong = stops(&[(circle(3.0), at[0]), (circle(4.0), at[1])]);
        assert_eq!(
            FreeSurface::sweep_between(&wrong, &line, &plain()).unwrap_err(),
            SurfaceSweepError::Sweep(SweepError::Mismatch)
        );
    }

    // two equal circles before a smaller one swell past their radius, and rounding from turning
    // the second circle onto the first must not look like a tight twist
    let collar = stops(&[(circle(9.0), 0.0), (circle(9.0), 0.4), (circle(4.0), 1.0)]);
    let err = FreeSurface::sweep_between(&collar, &line, &plain()).unwrap_err();
    assert!(matches!(
        err,
        SurfaceSweepError::Surface(e) if matches!(e.kind, FreeformErrorKind::Bulges { by } if by > 0.1 && by < 2.0)
    ));
    let skin = FreeSurface::sweep_between(&collar, &line, &options(2.0)).unwrap();
    let solid = sweep_between(
        &collar,
        &line,
        SweepChange::Smooth { bulge: 2.0 },
        &plain().solid(),
    )
    .unwrap();
    assert_near(
        solid_of(&skin).volume(),
        solid.volume(),
        0.005 * solid.volume(),
    );
}

#[test]
fn a_sweep_around_a_sharp_corner_has_no_smooth_skin() {
    let corners = [ORIGIN, v3(0.0, 0.0, 20.0), v3(20.0, 0.0, 20.0)];
    let path = Wire::lines(&corners).unwrap();
    assert_eq!(
        refused(&circle(3.0), &path, &plain()),
        SurfaceSweepError::Sweep(SweepError::BadPath)
    );
}

#[test]
fn the_skin_of_a_sweep_has_every_size_and_turn_that_was_asked_for() {
    let path = Wire::line(ORIGIN, v3(0.0, 0.0, 100.0)).unwrap();
    // a collar of 4 mm, which lies between all even places
    let collar = [
        (0.0, 1.0),
        (0.04, 1.0),
        (0.06, 1.5),
        (0.08, 1.0),
        (1.0, 1.0),
    ];
    let sizes = collar.map(|(at, x)| SizeStop { at, x, y: x });
    let options = SurfaceSweepOptions {
        size: SweepSize::Stops(sizes.to_vec()),
        ..plain()
    };
    let part = solid_of(&skin(&circle(5.0), &path, &options));
    for i in 1..=99 {
        let z = f64::from(i) / 10.0 + 0.001;
        // it stands still at every stop, so it rises and falls like 3t² - 2t³
        let t = (1.0 - (z - 6.0).abs() / 2.0).max(0.0);
        let radius = 5.0 * (1.0 + 0.5 * t * t * (3.0 - 2.0 * t));
        assert!(part.contains(v3(radius - 0.02, 0.0, z)), "{z}");
        assert!(!part.contains(v3(radius + 0.02, 0.0, z)), "{z}");
    }
    // eight whole turns
    let options = SurfaceSweepOptions {
        twist: SweepTwist::Total(2880.0),
        ..plain()
    };
    let screw = skin(&ellipse(8.0, 3.0), &path, &options);
    for i in 0..=64 {
        let (s, c) = sin_cos_degrees(45.0 * f64::from(i));
        let up = f64::from(i) / 64.0;
        let wanted = v3(8.0 * c, 8.0 * s, 100.0 * up);
        let gap = (screw.spot(0.0, up).unwrap().at - wanted).len();
        assert!(gap < 0.01, "{gap} at {up}");
    }
}

#[test]
fn the_skin_of_a_sweep_follows_the_bend_of_its_path() {
    // along a screw line the bend points to the axis
    let options = SurfaceSweepOptions {
        frame: SweepFrame::Bending,
        ..plain()
    };
    let helix = Wire::helix(14.0, 28.0, 20.0, Hand::Right, TurnOptions::default()).unwrap();
    let skin = skin(&ellipse(4.0, 2.0), &helix, &options);
    for i in 0..=40 {
        let share = f64::from(i) / 40.0;
        let (s, c) = sin_cos_degrees(720.0 * share);
        let wanted = v3(16.0 * c, 16.0 * s, 28.0 * share);
        assert!((skin.spot(0.0, share).unwrap().at - wanted).len() < 0.005);
    }
    // the outline would have to jump where a straight part goes over into a bend, unless it looks
    // there already
    let corners = [ORIGIN, v3(30.0, 0.0, 0.0), v3(30.0, 30.0, 0.0)];
    let bent = Wire::bent(&corners, 8.0).unwrap();
    let sideways = SurfaceSweepOptions {
        up: Direction::Y,
        ..options.clone()
    };
    assert_eq!(
        refused(&ellipse(4.0, 2.0), &bent, &sideways),
        SurfaceSweepError::Sweep(SweepError::BadPath)
    );
    assert!(FreeSurface::sweep(&ellipse(4.0, 2.0), &bent, &options).is_ok());
}

#[test]
fn sizes_and_bulges_that_are_no_lengths_are_refused() {
    let path = Wire::line(ORIGIN, v3(0.0, 0.0, 40.0)).unwrap();
    for size in [0.0, -1.0, f64::NAN, 1e9] {
        let options = SurfaceSweepOptions {
            size: SweepSize::To(size),
            ..plain()
        };
        assert_eq!(
            refused(&circle(3.0), &path, &options),
            SurfaceSweepError::Sweep(SweepError::BadSize)
        );
    }
    for bulge in [-0.1, f64::NAN] {
        let options = SurfaceSweepOptions { bulge, ..plain() };
        assert_eq!(
            refused(&circle(3.0), &path, &options),
            SurfaceSweepError::Surface(FreeformErrorKind::BadSize.into())
        );
    }
}

#[test]
fn near_end_jumps_short_end_curves_and_tiny_corners_are_handled_honestly() {
    let path = Wire::line(ORIGIN, v3(0.0, 0.0, 100.0)).unwrap();
    // a jump right before the end is refused instead of silently dropping share = 1.0
    for stops in [
        vec![
            SizeStop {
                at: 0.0,
                x: 1.0,
                y: 1.0,
            },
            SizeStop {
                at: 0.99999995,
                x: 1.0,
                y: 1.0,
            },
            SizeStop {
                at: 1.0,
                x: 2.0,
                y: 2.0,
            },
        ],
        vec![
            SizeStop {
                at: 0.0,
                x: 1.0,
                y: 1.0,
            },
            SizeStop {
                at: 0.99999990,
                x: 1.0,
                y: 1.0,
            },
            SizeStop {
                at: 0.99999995,
                x: 2.0,
                y: 2.0,
            },
            SizeStop {
                at: 1.0,
                x: 1.0,
                y: 1.0,
            },
        ],
    ] {
        let even = SurfaceSweepOptions {
            size: SweepSize::EvenStops(stops.clone()),
            ..plain()
        };
        assert_eq!(
            refused(&circle(5.0), &path, &even),
            SurfaceSweepError::Sweep(SweepError::BadPath)
        );
        let smooth = SurfaceSweepOptions {
            size: SweepSize::Stops(stops),
            ..plain()
        };
        assert_eq!(
            refused(&circle(5.0), &path, &smooth),
            SurfaceSweepError::Sweep(SweepError::Shape(ShapeErrorKind::TooFine.into()))
        );
    }

    // a long smooth wire with a tiny valid curve at its start or end keeps its full length
    for pts in [
        [ORIGIN, v3(0.0, 0.0, 5e-5), v3(0.0, 0.0, 1000.0)],
        [ORIGIN, v3(0.0, 0.0, 1000.0 - 5e-5), v3(0.0, 0.0, 1000.0)],
    ] {
        let long = Wire::lines(&pts).unwrap();
        let made = skin(&circle(5.0), &long, &plain());
        assert_near(made.spot(0.0, 0.0).unwrap().at.z, 0.0, 1e-9);
        assert_near(made.spot(0.0, 1.0).unwrap().at.z, 1000.0, 1e-9);
    }

    // a sharp corner after a tiny valid segment on a long wire is still refused
    let kink = Wire::lines(&[
        ORIGIN,
        v3(0.0, 0.0, 500.0),
        v3(0.0, 0.0, 500.0 + 5e-5),
        v3(500.0, 0.0, 500.0 + 5e-5),
    ])
    .unwrap();
    assert_eq!(
        refused(&circle(5.0), &kink, &plain()),
        SurfaceSweepError::Sweep(SweepError::BadPath)
    );
}

#[test]
fn a_closed_sweep_of_an_off_center_outline_catches_seam_mismatch() {
    let path = ring(200.0);
    // poles[0] lies at the origin while the far edge sits 100 mm away
    let bar =
        Loop::polygon(&[v2(0.0, 0.0), v2(100.0, 0.0), v2(100.0, 10.0), v2(0.0, 10.0)]).unwrap();
    for options in [
        SurfaceSweepOptions {
            twist: SweepTwist::Total(0.1),
            ..plain()
        },
        SurfaceSweepOptions {
            size: SweepSize::To(1.0015),
            ..plain()
        },
    ] {
        assert_eq!(
            refused(&bar, &path, &options),
            SurfaceSweepError::Sweep(SweepError::Mismatch)
        );
    }
}

#[test]
fn a_crease_at_a_path_joint_is_refused_by_with_thickness() {
    let split = Wire::lines(&[ORIGIN, v3(0.0, 0.0, 20.0), v3(0.0, 0.0, 40.0)]).unwrap();
    let stops = [
        SizeStop {
            at: 0.0,
            x: 1.0,
            y: 1.0,
        },
        SizeStop {
            at: 0.5,
            x: 1.0,
            y: 1.0,
        },
        SizeStop {
            at: 1.0,
            x: 3.0,
            y: 3.0,
        },
    ];
    let options = SurfaceSweepOptions {
        size: SweepSize::EvenStops(stops.to_vec()),
        ..plain()
    };
    let flared = skin(&circle(10.0), &split, &options);
    assert_eq!(
        flared
            .with_thickness(2.0, WallSide::Front, Tolerance::STANDARD)
            .unwrap_err()
            .kind,
        FreeformErrorKind::Creased
    );

    // a smooth sweep across a path joint still builds a wall
    let bent = Wire::bent(&[ORIGIN, v3(30.0, 0.0, 0.0), v3(30.0, 30.0, 0.0)], 12.0).unwrap();
    let smooth = skin(&circle(4.0), &bent, &plain());
    assert!(
        smooth
            .with_thickness(1.0, WallSide::Front, Tolerance::STANDARD)
            .is_ok()
    );

    // smooth growth across a line-to-arc curvature jump still creases the inner bend
    let kinked = Wire::bent(&[ORIGIN, v3(0.0, 0.0, 40.0), v3(50.0, 0.0, 40.0)], 17.0).unwrap();
    let growing = SurfaceSweepOptions {
        size: SweepSize::To(3.5),
        ..plain()
    };
    let creased = skin(&circle(6.0), &kinked, &growing);
    assert_eq!(
        creased
            .with_thickness(1.6, WallSide::Back, Tolerance::STANDARD)
            .unwrap_err()
            .kind,
        FreeformErrorKind::Creased
    );

    // along a single smooth curve the same horn has no curvature jump and keeps its wall thickness
    let curve = Wire::bezier(&[
        ORIGIN,
        v3(0.0, 0.0, 30.0),
        v3(20.0, 0.0, 40.0),
        v3(50.0, 0.0, 40.0),
    ])
    .unwrap();
    let horn = skin(
        &circle(6.0),
        &curve,
        &SurfaceSweepOptions {
            size: SweepSize::EasedTo(3.0),
            ..plain()
        },
    );
    let wall = horn
        .with_thickness(1.6, WallSide::Back, Tolerance::STANDARD)
        .unwrap();
    assert_sound(&wall);
    // verify wall thickness along the bend: a point 1.55 mm inside the skin lies inside the wall
    for i in 1..10 {
        let spot = horn.spot(0.5, f64::from(i) / 10.0).unwrap();
        let inside = spot.at - spot.front.vector() * 1.55;
        let outside = spot.at - spot.front.vector() * 1.65;
        assert!(wall.contains(inside), "wall thinned at share {i}/10");
        assert!(!wall.contains(outside), "wall thickened at share {i}/10");
    }

    // a size stop just before a path joint does not demote the joint out of crease detection
    let near_joint = [
        SizeStop {
            at: 0.0,
            x: 1.0,
            y: 1.0,
        },
        SizeStop {
            at: 0.5 - 1e-9,
            x: 1.0,
            y: 1.0,
        },
        SizeStop {
            at: 1.0,
            x: 3.0,
            y: 3.0,
        },
    ];
    let near = skin(
        &circle(10.0),
        &split,
        &SurfaceSweepOptions {
            size: SweepSize::EvenStops(near_joint.to_vec()),
            ..plain()
        },
    );
    assert_eq!(
        near.with_thickness(2.0, WallSide::Front, Tolerance::STANDARD)
            .unwrap_err()
            .kind,
        FreeformErrorKind::Creased
    );
}

#[test]
fn upright_and_toward_frames_orient_a_curved_sweep_like_the_solid() {
    let path = Wire::bezier(&[
        ORIGIN,
        v3(20.0, 0.0, 5.0),
        v3(35.0, 15.0, 20.0),
        v3(50.0, 25.0, 35.0),
    ])
    .unwrap();
    let flat = ellipse(8.0, 3.0);
    let target = Wire::line(v3(0.0, 0.0, 120.0), v3(50.0, 25.0, 120.0)).unwrap();

    for frame in [
        SweepFrame::Upright(Direction::Z),
        SweepFrame::Toward(target),
    ] {
        let options = SurfaceSweepOptions {
            frame,
            up: Direction::Y,
            ..plain()
        };
        let part = sweep(&filled(&flat), &path, &options.solid()).unwrap();
        let made = skin(&flat, &path, &options);
        assert!(gap_from(&made, &part) < 0.03);
        let filled_skin = solid_of(&made);
        assert_near(filled_skin.volume(), part.volume(), 0.003 * part.volume());
    }
}
