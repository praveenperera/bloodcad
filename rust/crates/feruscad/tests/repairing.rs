//! What a model gets from broken and dense meshes

use feruscad::Basis;

use feruscad::{
    Answer, Area, Design, Direction, Exceptions, Fault, FaultCode, FaultPlace, Fewer, FileUnit,
    InnerFacing, Length, MeshFile, Part, Plane, Point3, Printer, Repair, Requirement, Result,
    Sampling, Solid, Subject, ThinParts, Verdict, Volume, degrees, mm, write_stl_text,
};

type Places = Vec<[[f64; 3]; 3]>;

fn places(s: &Solid) -> Places {
    let places = s.kernel().places();
    places.map(|t| t.map(|p| [p.x, p.y, p.z])).collect()
}

/// A file with these triangles
fn file(places: &[[[f64; 3]; 3]]) -> MeshFile {
    let facets = places.iter().map(|t| {
        let rows = t.map(|[x, y, z]| format!("vertex {x} {y} {z}\n"));
        format!(
            "facet normal 0 0 0\nouter loop\n{}endloop\nendfacet\n",
            rows.concat()
        )
    });
    let text = format!("solid part\n{}endsolid part\n", facets.collect::<String>());
    MeshFile::stl(text.as_bytes(), FileUnit::Millimeter).unwrap()
}

fn block(size: [f64; 3], center: [f64; 3]) -> Solid {
    let [x, y, z] = center.map(mm);
    Solid::block(mm(size[0]), mm(size[1]), mm(size[2]), (x, y, z)).unwrap()
}

/// Twenty millimeters to a side, on the ground
fn cube() -> Solid {
    block([20.0; 3], [0.0, 0.0, 10.0])
}

fn without_top(s: &Solid, top: f64) -> Places {
    let mut left = places(s);
    left.retain(|t| !t.iter().all(|p| p[2] == top));
    left
}

#[track_caller]
fn fault<T: std::fmt::Debug>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    assert!(!fault.hints.is_empty(), "{fault}");
    fault
}

#[test]
fn a_sound_mesh_stays_as_it_is_and_the_report_says_so() {
    let whole = file(&places(&cube()));
    assert!(whole.parts()[0].faults().is_clean());
    let made = whole.parts()[0].repaired(Repair::standard()).unwrap();
    assert!(made.report.is_unchanged());
    assert_eq!(made.report.to_string(), "nothing had to be repaired");
    assert!((made.solid.volume() - Volume::mm3(8000.0)).abs() < Volume::mm3(1e-6));
}

#[test]
fn a_missing_top_is_refused_until_the_model_allows_the_hole() {
    let open = file(&without_top(&cube(), 20.0));
    let part = &open.parts()[0];
    assert_eq!(part.faults().open_edges, 4);
    let refused = fault(part.solid(), FaultCode::OpenSurface);
    assert!(refused.hints[0].contains("`repaired`"), "{refused}");

    let wide = fault(part.repaired(Repair::standard()), FaultCode::OpenSurface);
    assert_eq!(wide.measured, Some(mm(10.0).into()));
    let width: Length = wide.required.unwrap().typed().unwrap();
    // rounded up, so that this width works as it is written
    assert_eq!(width, mm(28.2843));
    let Some(FaultPlace::Space(at)) = wide.place else {
        panic!("{wide}")
    };
    assert_eq!(at.z, mm(20.0));

    let made = part.repaired(Repair::standard().close_holes(width));
    let made = made.unwrap();
    assert!((made.solid.volume() - Volume::mm3(8000.0)).abs() < Volume::mm3(1e-6));
    let [hole] = made.report.holes[..] else {
        panic!("{}", made.report)
    };
    assert!((hole.area - Area::mm2(400.0)).abs() < Area::mm2(1e-6));
    assert_eq!(hole.volume_doubt, Volume::ZERO);
    assert_eq!(
        made.report.to_string(),
        "a hole of 28.284mm near (0mm, 0mm, 20mm) was closed, which leaves 0mm3 open"
    );
}

#[test]
fn a_repair_that_has_to_guess_says_how_much_and_goes_on_only_when_allowed() {
    // a ball without its cap could have been flat there
    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN).unwrap();
    let mut left = places(&ball);
    left.retain(|t| t.iter().any(|p| p[2] < 5.0));
    let open = file(&left);
    let part = &open.parts()[0];
    let wide = Repair::standard().close_holes(mm(30.0));
    let guess = fault(part.repaired(wide), FaultCode::Undecided);
    assert_eq!(guess.measured.unwrap().value, 0.01);
    let share = guess.required.unwrap().value;
    assert!((0.05..0.3).contains(&share), "{share}");
    assert!(guess.place.is_some());

    let made = part.repaired(wide.allow_doubt(share)).unwrap();
    let missing = ball.volume() - made.solid.volume();
    assert!(missing > Volume::mm3(100.0) && missing < made.report.volume_doubt * 1.5);

    // a cut leaves a flat face and no guess
    let below = Plane::facing((mm(0.0), mm(0.0), mm(4.0)), -Direction::Z).unwrap();
    let flat = part.repaired(Repair::standard().cut_at(below)).unwrap();
    assert_eq!(flat.report.volume_doubt, Volume::ZERO);
    assert_eq!(flat.solid.bounds().high().z, mm(4.0));
    let area = std::f64::consts::PI * 84.0;
    assert!((flat.report.cut.unwrap().in_mm2() - area).abs() < 1.0);
    let missed = Plane::facing((mm(0.0), mm(0.0), mm(20.0)), -Direction::Z).unwrap();
    let missed = part.repaired(Repair::standard().cut_at(missed));
    fault(missed, FaultCode::Missed);
}

#[test]
fn cracks_dust_and_turned_triangles_go_away_with_a_line_for_each() {
    let mut all = places(&cube());
    all[0].swap(0, 1);
    all[3][0][0] += 0.0005;
    all.push(all[5]);
    all.extend(places(&block([0.1; 3], [30.0, 0.0, 0.0])));
    let loose = file(&all);
    let part = &loose.parts()[0];
    let keeps = part.repaired(Repair::standard()).unwrap();
    assert_eq!(keeps.solid.surface_count(), 2);
    let made = part
        .repaired(Repair::standard().drop_pieces(Volume::mm3(0.01)))
        .unwrap();
    assert_eq!(made.solid.surface_count(), 1);
    assert_eq!(
        made.report.to_string(),
        "1 point moved onto another one, 0.0005mm away\n\
         1 triangle without area or that came twice is gone\n\
         1 triangle was turned over\n\
         a piece of 12 triangles near (30mm, 0mm, 0mm) with 0.001mm3 was left out"
    );
    let numb = Repair::standard().weld(mm(2.0));
    fault(part.repaired(numb), FaultCode::OutOfRange);
}

#[test]
fn a_surface_that_no_repair_can_save_is_a_fault_with_its_place() {
    // a slab with a pocket, and over the pocket half of a cavity, which closes the slab as well as
    // the pocket does, but inside out
    let slab = block([10.0, 10.0, 5.0], [0.0, 0.0, -2.5]);
    let slab = slab.cut(&block([4.0, 4.0, 2.0], [0.0; 3])).unwrap();
    let mut all = places(&slab);
    let mut cap = places(&block([4.0, 4.0, 3.0], [0.0, 0.0, 1.5]));
    cap.retain(|t| !t.iter().all(|p| p[2] == 0.0));
    all.extend(cap.iter().map(|&[a, b, c]| [a, c, b]));
    let made = file(&all).parts()[0].repaired(Repair::standard());
    let fault_there = fault(made, FaultCode::OpenSurface);
    assert!(fault_there.hints[0].contains("voxel_repaired"));
    let Some(FaultPlace::Space(at)) = fault_there.place else {
        panic!("{fault_there}")
    };
    assert_eq!((at.x.abs(), at.y.abs(), at.z), (mm(2.0), mm(2.0), mm(0.0)));
    // cells do not ask which surface belongs to which
    let cells = Sampling::cell(mm(0.25)).unwrap();
    let anew = file(&all).parts()[0].voxel_repaired(cells, ThinParts::Refuse);
    let anew = anew.unwrap();
    assert!(anew.volume() > Volume::mm3(400.0) && anew.grid_error() > mm(0.0));
    let coarse = Sampling::cell(mm(3.0)).unwrap();
    // a fin between two layers of samples
    let mut finned = places(&cube());
    finned.extend(places(&block([0.6, 20.0, 10.0], [4.5, 0.0, 24.0])));
    let thin = file(&finned).parts()[0].voxel_repaired(coarse, ThinParts::Refuse);
    assert_eq!(fault(thin, FaultCode::TooThin).subject, "STL file");

    // nothing but a sheet
    let sheet = file(&places(&cube())[..1]);
    let none = sheet.parts()[0].repaired(Repair::standard().close_holes(mm(100.0)));
    fault(none, FaultCode::NothingLeft);
}

#[test]
fn a_dense_ball_loses_triangles_and_the_checks_know_what_that_costs() {
    let ball = Solid::sphere(mm(10.0), (mm(0.0), mm(0.0), mm(10.0))).unwrap();
    let light = ball.with_fewer_triangles(Fewer::within(mm(0.1))).unwrap();
    assert_eq!(
        light.solid.triangle_count() + light.removed,
        ball.triangle_count()
    );
    assert!(light.removed > ball.triangle_count() / 2);
    assert!(light.farthest > mm(0.02) && light.farthest <= mm(0.1));
    assert_eq!(light.solid.grid_error(), light.farthest);

    let verdict = |s: &Solid, side: f64| {
        let part = Part::new("ball", s).unwrap();
        let room = Requirement::fits_in(&part, (mm(side), mm(side), mm(side))).unwrap();
        let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![room]);
        let answers = match design.unwrap().verify(&Exceptions::none()) {
            Ok(verified) => verified.report().answers.clone(),
            Err(refused) => refused.report.answers,
        };
        let size = answers.into_iter().find(|a| a.subject == Subject::Size);
        size.unwrap()
    };
    assert_eq!(
        verdict(&ball, 20.01).verdict,
        Verdict::Holds(Basis::Bounded)
    );
    let Answer {
        verdict: unsure,
        assumptions,
        ..
    } = verdict(&light.solid, 20.01);
    assert_eq!(unsure, Verdict::NotClear);
    assert!(
        assumptions[0].contains("fewer triangles"),
        "{assumptions:?}"
    );
    assert_eq!(
        verdict(&light.solid, 20.3).verdict,
        Verdict::Holds(Basis::Bounded)
    );
}

#[test]
fn flat_faces_stay_exact_while_a_round_one_loses_triangles() {
    let post = Solid::cylinder(mm(10.0), mm(20.0), Point3::ORIGIN).unwrap();
    let light = post.with_fewer_triangles(Fewer::within(mm(0.2))).unwrap();
    assert!(light.removed > 0);
    let solid = light.solid.kernel();
    for (t, &face) in solid.triangles().zip(solid.face_numbers()) {
        let is_end = solid.triangle(t).iter().all(|p| p.z == 0.0)
            || solid.triangle(t).iter().all(|p| p.z == 20.0);
        let error = if is_end { 0.0 } else { light.farthest.in_mm() };
        assert_eq!(solid.grid_error(face), error);
    }
}

#[test]
fn wrong_limits_for_fewer_triangles_are_faults_with_the_nearest_right_one() {
    let cube = cube();
    let low = cube.with_fewer_triangles(Fewer::within(mm(0.0)));
    let low = fault(low, FaultCode::OutOfRange);
    assert_eq!(low.required, Some(mm(0.0001).into()));
    let high = cube.with_fewer_triangles(Fewer::within(mm(30.0)));
    let high = fault(high, FaultCode::OutOfRange);
    assert_eq!(high.required, Some(mm(10.0).into()));
    let flat = cube.with_fewer_triangles(Fewer::within(mm(0.1)).keep_edges(degrees(0.0)));
    assert_eq!(flat.unwrap_err().code, FaultCode::BadAngle);
}

#[test]
fn simplified_takes_what_flat_faces_do_not_need_and_moves_nothing() {
    let cut = |t: [[f64; 3]; 3]| {
        let [a, b, c] = t;
        let middle = |p: [f64; 3], q: [f64; 3]| [0, 1, 2].map(|k| (p[k] + q[k]) / 2.0);
        let (d, e, f) = (middle(a, b), middle(b, c), middle(c, a));
        [[a, d, f], [d, b, e], [f, e, c], [d, e, f]]
    };
    let fine: Places = places(&cube()).into_iter().flat_map(cut).collect();
    let fine = file(&fine).solid().unwrap();
    assert_eq!(fine.triangle_count(), 48);
    let plain = fine.simplified().unwrap();
    assert_eq!(plain.triangle_count(), 12);
    assert_eq!(plain.bounds(), fine.bounds());
    assert_eq!(plain.grid_error(), Length::ZERO);
}

#[test]
fn a_written_and_broken_file_of_two_parts_is_repaired_part_by_part() {
    let two = [cube(), block([4.0; 3], [40.0, 0.0, 2.0])];
    let text = write_stl_text(&two, "two").unwrap();
    let whole = MeshFile::stl(text.as_bytes(), FileUnit::Millimeter).unwrap();
    assert_eq!(whole.parts()[0].solids().unwrap().len(), 2);
    let made = whole.parts()[0].repaired(Repair::standard()).unwrap();
    assert_eq!(made.solid.surface_count(), 2);
    assert_eq!(made.report.joined, 0);
}

#[test]
fn a_distance_that_is_no_number_gets_no_nearest_one() {
    let fault = cube()
        .with_fewer_triangles(Fewer::within(mm(f64::NAN)))
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::OutOfRange);
    assert_eq!(fault.required, None);
    assert!(!fault.to_string().contains("NaN mm works"), "{fault}");
    let far = cube()
        .with_fewer_triangles(Fewer::within(mm(20.0)))
        .unwrap_err();
    assert_eq!(far.required, Some(mm(10.0).into()));
}

#[test]
fn a_repair_tells_which_surfaces_inside_the_part_are_filled_or_unclear() {
    let hollow = places(&block([10.0; 3], [0.0, 0.0, 10.0]));
    let mended = |turned: usize, how: Repair| {
        let mut all = places(&cube());
        let lining = hollow.iter().enumerate();
        all.extend(lining.map(|(i, &[a, b, c])| if i < turned { [a, b, c] } else { [a, c, b] }));
        file(&all).parts()[0].repaired(how)
    };
    let clear = mended(2, Repair::standard()).unwrap();
    assert!((clear.solid.volume().in_mm3() - 7000.0).abs() < 1e-6);
    let filled = mended(12, Repair::standard().allow_doubt(0.2));
    assert_eq!(
        filled.unwrap().report.to_string(),
        "a surface around 1000mm3 near (0mm, 0mm, 10mm) faces outward, so it is filled as a body, and it \
         can be a hollow written inside out"
    );
    for turned in [6, 12] {
        let fault = mended(turned, Repair::standard()).unwrap_err();
        assert_eq!(fault.code, FaultCode::Undecided);
        assert!(fault.to_string().contains("allow_doubt"), "{fault}");
        let middle = Point3::new(mm(0.0), mm(0.0), mm(10.0));
        assert_eq!(fault.place, Some(FaultPlace::Space(middle)));
    }
    let guess = mended(5, Repair::standard().allow_doubt(1.0))
        .unwrap()
        .report;
    assert_eq!(guess.inner[0].facing, InnerFacing::Unclear);
    assert!((guess.volume_doubt.in_mm3() - 1000.0).abs() < 1e-6);
}
