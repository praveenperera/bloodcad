//! A refusal that names a limit names one that works when somebody types it as it is written

use feruscad::{
    Bar, Direction, Fault, FaultCode, FileUnit, FrameOptions, FreeSurface, Gear, GearHand,
    GearOptions, GuidedLoft, Implicit, LatticeSurface, MeshFile, Move, Plane, PlanetaryOptions,
    PlanetarySetOptions, Point3, Quantity, Repair, Result, Sampling, Solid, StepDriveOptions,
    SurfaceOptions, ToothLean, Undercut, WallSide, Wire, degrees, faces, mm,
};

mod limits {
    mod swept;
}

/// Numbers with all their digits, the same ones on each run
struct Dice(u64);

impl Dice {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        low + (high - low) * (mixed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn count(&mut self, low: usize, high: usize) -> usize {
        self.between(low as f64, high as f64 + 1.0) as usize
    }

    fn direction(&mut self) -> Direction {
        let way = [(); 3].map(|()| self.between(-1.0, 1.0));
        Direction::toward(at(way[0], way[1], way[2])).unwrap()
    }

    fn turn(&mut self) -> Move {
        let turn = Move::turn(degrees(self.between(0.0, 360.0)), self.direction());
        turn.then(Move::shift(at(self.between(-50.0, 50.0), 7.3, -11.9)))
    }
}

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// The number that a person reads at the start of a text
fn read(text: &str) -> f64 {
    let is_digit = |c: char| c.is_ascii_digit() || ".-".contains(c);
    let end = text.find(|c| !is_digit(c)).unwrap_or(text.len());
    let digits = text[..end].trim_end_matches('.');
    // nobody types more than this
    let places = digits.split_once('.').map_or(0, |(_, places)| places.len());
    assert!(places <= 8, "{text}");
    digits.parse().unwrap_or_else(|_| panic!("{text}"))
}

/// The number behind the first of these words in a text
fn read_after(text: &str, words: &str) -> f64 {
    let (_, rest) = text.split_once(words).unwrap_or_else(|| panic!("{text}"));
    read(rest)
}

fn required(f: &Fault) -> f64 {
    let required: Quantity = f.required.unwrap_or_else(|| panic!("{f}"));
    let number = read(&required.to_string());
    // a program that takes the value itself gets the same
    assert_eq!(number, required.value, "{f}");
    number
}

fn refused<T>(made: Result<T>, code: FaultCode) -> Option<Fault> {
    let fault = made.err()?;
    (fault.code == code).then_some(fault)
}

#[test]
fn as_much_of_a_bar_goes_away_as_the_refusal_says() {
    let mut dice = Dice(1);
    for i in 0..200 {
        // a foot, and a bar on it that is straight up to its end
        let long = dice.between(5.0, 120.0);
        let foot = Solid::block(mm(30.0), mm(30.0), mm(8.0), Point3::ORIGIN).unwrap();
        let wide = dice.between(3.0, 20.0);
        let bar = Solid::block(mm(wide), mm(wide), mm(long), at(0.0, 0.0, long / 2.0)).unwrap();
        let turned = dice.turn();
        let part = foot.join(&bar).unwrap().moved(turned).unwrap();
        let top = Plane::facing(at(0.0, 0.0, long), Direction::Z).unwrap();
        let top = top.moved(turned).unwrap();
        let end = part.find_face(&faces().on_plane(top)).unwrap();
        let fault = part.stretched_at(&end, mm(-long)).unwrap_err();
        let told = read_after(&fault.reason, "only ");
        assert_eq!(-told, required(&fault), "{fault}");
        assert!((told - (long - 4.0)).abs() < 2e-4, "{i}: {fault}");
        let made = part.stretched_at(&end, mm(-told));
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
    }
}

/// A bar from x = 0, with slots across it and holes through it that stay within its ends
fn random_bar(dice: &mut Dice) -> (Solid, [f64; 3]) {
    let size = [
        dice.between(5.0, 200.0),
        dice.between(3.0, 60.0),
        dice.between(1.0, 40.0),
    ];
    let [l, w, h] = size;
    let block = |x: [f64; 2], wide: f64, z: [f64; 2]| {
        let middle = at((x[0] + x[1]) / 2.0, 0.0, (z[0] + z[1]) / 2.0);
        Solid::block(mm(x[1] - x[0]), mm(wide), mm(z[1] - z[0]), middle).unwrap()
    };
    let mut bar = block([0.0, l], w, [0.0, h]);
    for _ in 0..dice.count(1, 3) {
        let tool = if dice.between(0.0, 1.0) < 0.5 {
            let radius = dice.between(0.05, 0.3) * w.min(l);
            let x = dice.between(radius + 0.05, l - radius - 0.05);
            let place = at(x, dice.between(-0.6, 0.6) * w, -h);
            Solid::cylinder(mm(radius), mm(3.0 * h), place).unwrap()
        } else {
            let from = dice.between(0.05, 0.9) * l;
            let to = dice.between(from + 0.01 * l, 0.97 * l);
            block([from, to], 2.0 * w, [dice.between(0.1, 0.9) * h, 2.0 * h])
        };
        bar = bar.cut(&tool).unwrap();
    }
    (bar, size)
}

#[test]
fn what_is_left_of_a_bar_with_holes_and_slots_is_exact_at_the_named_limit() {
    let mut dice = Dice(4);
    let mut shortened = 0;
    for i in 0..120 {
        let (bar, [l, w, h]) = random_bar(&mut dice);
        let top = Plane::facing(at(l, 0.0, 0.0), Direction::X).unwrap();
        let turned = dice.turn();
        for turned in [None, Some(turned)] {
            let moved = turned.map(|turn| (bar.moved(turn).unwrap(), top.moved(turn).unwrap()));
            let (part, top) = moved.unwrap_or_else(|| (bar.clone(), top));
            let Ok(end) = part.find_face(&faces().on_plane(top)) else {
                continue;
            };
            let asked = part.stretched_at(&end, mm(-0.99 * l));
            let Err(fault) = asked else {
                continue;
            };
            assert_eq!(fault.code, FaultCode::NotStraight);
            if fault.required.is_none() {
                continue;
            }
            let told = -required(&fault);
            let made = part.stretched_at(&end, mm(-told));
            let made = made.unwrap_or_else(|e| panic!("{i}: {fault}\n{e}"));
            // the same as a cut there, which has no seam
            let rest = Solid::block(
                mm(l),
                mm(2.0 * w),
                mm(3.0 * h),
                at(l / 2.0 - told, 0.0, 0.0),
            );
            let cut = bar.common(&rest.unwrap()).unwrap();
            let off = (made.volume().in_mm3() - cut.volume().in_mm3()) / cut.area().in_mm2();
            assert!(off.abs() < 1e-6, "{i}: {off:e} mm all over");
            shortened += 1;
        }
    }
    assert!(shortened > 150, "{shortened}");
}

#[test]
fn balls_of_a_frame_as_large_as_the_refusal_says_cover_all_bars() {
    let mut dice = Dice(2);
    for i in 0..60 {
        let mut place = || {
            let mut x = || dice.between(-40.0, 40.0);
            at(x(), x(), x())
        };
        let points = [(); 4].map(|()| place());
        // every point has another thickest bar
        let bars: Vec<Bar> = (0..3)
            .map(|k| {
                let radius = mm(dice.between(0.5, 2.5));
                Bar::new(points[k], points[k + 1], radius)
            })
            .collect();
        let with = |ball: f64| {
            let how = FrameOptions {
                ball: Some(mm(ball)),
                ..FrameOptions::default()
            };
            Solid::frame(&bars, &how)
        };
        let fault = refused(with(0.4), FaultCode::SmallBall).unwrap();
        let made = with(required(&fault));
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
    }
}

#[test]
fn a_wall_along_a_bend_may_be_as_thick_as_the_refusal_says() {
    let mut dice = Dice(3);
    for i in 0..60 {
        // a quarter of a tube, whose inner side bends the tightest
        let radius = dice.between(2.0, 30.0);
        let rows: Vec<Vec<Point3>> = (0..9)
            .map(|k| {
                let angle = degrees(90.0 * f64::from(k) / 8.0);
                let (x, z) = (radius * angle.cos(), radius * angle.sin());
                [0.0, 5.0, 10.0].map(|y| at(x, y, z)).to_vec()
            })
            .collect();
        let sheet = FreeSurface::through(&rows, SurfaceOptions::default()).unwrap();
        let wall = |thick: f64, side| sheet.with_thickness(mm(thick), side);
        for side in [WallSide::Front, WallSide::Back, WallSide::Middle] {
            let Some(fault) = refused(wall(2.5 * radius, side), FaultCode::BendTooTight) else {
                continue;
            };
            let told = read_after(&fault.reason, "which may be ");
            for thick in [told, required(&fault)] {
                let made = refused(wall(thick, side), FaultCode::BendTooTight);
                assert!(made.is_none(), "{i}: {fault}\n{}", made.unwrap());
            }
        }
        let is_bent = [WallSide::Front, WallSide::Back]
            .into_iter()
            .any(|side| refused(wall(2.5 * radius, side), FaultCode::BendTooTight).is_some());
        assert!(is_bent, "{i}: {radius}");
    }
}

#[test]
fn a_loft_may_bulge_as_far_as_the_refusal_says() {
    let mut dice = Dice(4);
    for i in 0..20 {
        let ring = |radius: f64, z: f64| {
            let round: Vec<Point3> = (0..16)
                .map(|k| {
                    let angle = degrees(360.0 * f64::from(k) / 16.0);
                    at(radius * angle.cos(), radius * angle.sin(), z)
                })
                .collect();
            Wire::ring_through(&round).unwrap()
        };
        let wide = dice.between(8.0, 20.0);
        let outlines = [
            ring(wide, 0.0),
            ring(wide, dice.between(15.0, 25.0)),
            ring(wide / 2.0, 35.0),
        ];
        let with = |bulge: f64| {
            let how = GuidedLoft {
                bulge: mm(bulge),
                ..GuidedLoft::default()
            };
            FreeSurface::loft(&outlines, &how)
        };
        let fault = refused(with(0.01), FaultCode::Bulges).unwrap();
        let made = with(read_after(&fault.reason, "the loft goes "));
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
    }
}

#[test]
fn a_gear_works_with_the_sizes_that_its_refusals_name() {
    let mut dice = Dice(5);
    let mut seen = [0; 3];
    for i in 0..150 {
        let module = dice.between(0.5, 4.0);
        let size = GearOptions {
            pressure_angle: degrees(dice.between(18.0, 25.0)),
            ..GearOptions::new(dice.count(8, 14), mm(module), mm(dice.between(0.0, 0.1)))
        };
        let made = |o: &GearOptions, bore| Gear::external(o, mm(4.0), bore);
        if let Some(fault) = refused(made(&size, None), FaultCode::Undercut) {
            seen[0] += 1;
            let shift = read_after(&fault.hints[0], "a shift of ");
            assert_eq!(shift, required(&fault));
            let shifted = GearOptions { shift, ..size };
            let made = refused(made(&shifted, None), FaultCode::Undercut);
            assert!(made.is_none(), "{i}: {fault}\n{}", made.unwrap());
        }
        let size = GearOptions {
            teeth: dice.count(20, 40),
            ..size
        };
        let Ok(plain) = made(&size, None) else {
            continue;
        };
        let bored = |bore: f64| made(&size, Some(mm(bore)));
        let root = plain.root_diameter().in_mm();
        if let Some(fault) = refused(bored(root - 0.5), FaultCode::ThinRim)
            && root > 5.0
        {
            seen[1] += 1;
            let made = bored(read_after(&fault.hints[0], "leaves enough is "));
            assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
        }
        // full teeth of a ring reach into the feet of the gear inside
        let ring = |tip_cut: f64| {
            let around = GearOptions {
                teeth: size.teeth + 25,
                tip_cut,
                ..size
            };
            Gear::ring(&around, mm(4.0), mm(3.0)).unwrap()
        };
        if let Some(fault) = refused(plain.mesh(&ring(0.0)), FaultCode::TeethCollide) {
            seen[2] += 1;
            let made = refused(plain.mesh(&ring(required(&fault))), FaultCode::TeethCollide);
            assert!(made.is_none(), "{i}: {fault}\n{}", made.unwrap());
        }
    }
    assert!(seen.iter().all(|n| *n > 30), "{seen:?}");
}

#[test]
fn a_planetary_set_works_with_the_clearance_that_its_refusal_names() {
    let mut dice = Dice(6);
    let mut seen = 0;
    for i in 0..12 {
        let lean = ToothLean::Herringbone {
            by: degrees(dice.between(20.0, 35.0)),
            hand: GearHand::Right,
        };
        let module = mm(dice.between(1.2, 2.0));
        let gears = PlanetaryOptions {
            lean,
            undercut: Undercut::Allowed,
            ..PlanetaryOptions::new([12, 12], 3, module, mm(8.0), mm(3.0))
        };
        let with = |clearance: f64| {
            let mut set = PlanetarySetOptions::new(gears, mm(0.3));
            set.root_clearance = Some(clearance);
            set.make()
        };
        let mut clearance = 0.05;
        // the second refusal, if there is one, comes from the corners of the tips
        for _ in 0..3 {
            let Some(fault) = refused(with(clearance), FaultCode::TeethCollide) else {
                break;
            };
            seen += 1;
            let told = read_after(&fault.hints[0], "`root_clearance` of ");
            assert!(told > clearance, "{i}: {fault}");
            clearance = told;
        }
        let made = with(clearance);
        assert!(made.is_ok(), "{i}: {}", made.unwrap_err());
    }
    assert!(seen >= 12, "{seen}");
}

#[test]
fn a_step_drive_takes_the_sizes_that_its_refusals_name() {
    let mut dice = Dice(7);
    let mut seen = 0;
    for i in 0..300 {
        let mut drive = StepDriveOptions {
            wall: mm(dice.between(0.5, 3.0)),
            thickness: mm(dice.between(0.6, 8.0)),
            crank_bore: Some(mm(dice.between(1.0, 40.0))),
            wheel_bore: Some(mm(dice.between(0.5, 40.0))),
            ..StepDriveOptions::new(
                dice.count(3, 12),
                mm(dice.between(20.0, 60.0)),
                mm(dice.between(0.5, 14.0)),
                mm(dice.between(0.02, 0.5)),
            )
        };
        // each answer changes the size that it names, until the drive is made or has no room at all
        for _ in 0..12 {
            let Some(fault) = refused(drive.make(), FaultCode::OutOfRange) else {
                break;
            };
            let told = mm(required(&fault));
            let name = fault.reason.trim_start_matches("the ");
            let own = [
                ("pin ", &mut drive.pin),
                ("clearance ", &mut drive.pin_gap),
                ("gap ", &mut drive.gap),
                ("wall ", &mut drive.wall),
                ("thickness ", &mut drive.thickness),
                ("crank bore ", drive.crank_bore.as_mut().unwrap()),
                ("wheel bore ", drive.wheel_bore.as_mut().unwrap()),
            ];
            let own = own.into_iter().find(|(own, _)| name.starts_with(own));
            let Some((_, size)) = own else {
                break;
            };
            // a limit that has been taken over is not refused again for the same reason
            assert_ne!(*size, told, "{i}: {fault}");
            seen += 1;
            *size = told;
            if told <= mm(0.0) {
                break;
            }
        }
    }
    assert!(seen > 300, "{seen}");
}

#[test]
fn a_lattice_has_walls_as_thin_as_the_refusal_says() {
    let mut dice = Dice(8);
    let block = Solid::block(mm(12.0), mm(12.0), mm(12.0), Point3::ORIGIN).unwrap();
    for i in 0..12 {
        let cell = Sampling::cell(mm(dice.between(0.35, 0.6))).unwrap();
        let with = |wall: f64| {
            let gyroid = Implicit::lattice(LatticeSurface::Gyroid, mm(8.0), mm(wall))?;
            block.latticed(&gyroid, cell)
        };
        let fault = refused(with(0.3), FaultCode::TooThin).unwrap();
        let made = with(required(&fault));
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
    }
}

/// A file with those triangles of a solid that have a corner where this is true
fn file(solid: &Solid, turn: Move, stays: impl Fn([f64; 3]) -> bool) -> MeshFile {
    let turned = solid.moved(turn).unwrap();
    let places = solid.kernel().places().zip(turned.kernel().places());
    let left = places.filter(|(t, _)| t.iter().any(|p| stays([p.x, p.y, p.z])));
    let facets = left.map(|(_, t)| {
        let rows = t
            .map(|p| format!("vertex {} {} {}\n", p.x, p.y, p.z))
            .concat();
        format!("facet normal 0 0 0\nouter loop\n{rows}endloop\nendfacet\n")
    });
    let text = format!("solid part\n{}endsolid part\n", facets.collect::<String>());
    MeshFile::stl(text.as_bytes(), FileUnit::Millimeter).unwrap()
}

#[test]
fn a_repair_closes_holes_as_wide_as_the_refusal_says() {
    let mut dice = Dice(9);
    for i in 0..60 {
        // two blocks side by side, both without their top
        let [x, y, z] = [(); 3].map(|()| dice.between(15.0, 60.0));
        let one = Solid::block(mm(x), mm(y), mm(z), Point3::ORIGIN).unwrap();
        let far = at(100.0, 0.0, 0.0);
        let more = dice.between(0.7, 1.3);
        let other = Solid::block(mm(more * x), mm(more * y), mm(z), far).unwrap();
        let both = one.join(&other).unwrap();
        let open = file(&both, dice.turn(), |p| p[2] < z / 2.0 - 1e-6);
        let part = &open.parts()[0];
        assert_eq!(part.faults().open_edges, 8);
        let fault = refused(part.repaired(Repair::standard()), FaultCode::OpenSurface).unwrap();
        // both holes are too wide, and the width that is named closes both
        let wide = Repair::standard().close_holes(mm(required(&fault)));
        let made = part.repaired(wide.allow_doubt(1.0));
        assert_eq!(made.unwrap().report.holes.len(), 2, "{i}: {fault}");
    }
}

#[test]
fn a_repair_guesses_as_much_as_the_refusal_says() {
    let mut dice = Dice(10);
    let mut seen = 0;
    for i in 0..60 {
        // a ball without its cap could have been flat there
        let radius = dice.between(8.0, 20.0);
        let cut = radius * dice.between(0.2, 0.8);
        let ball = Solid::sphere(mm(radius), Point3::ORIGIN).unwrap();
        let open = file(&ball, Move::shift(Point3::ORIGIN), |p| p[2] < cut);
        let part = &open.parts()[0];
        let wide = Repair::standard().close_holes(mm(50.0));
        let Some(fault) = refused(part.repaired(wide), FaultCode::Undecided) else {
            continue;
        };
        let made = part.repaired(wide.allow_doubt(required(&fault)));
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
        seen += 1;
    }
    assert!(seen > 30, "{seen}");
}
