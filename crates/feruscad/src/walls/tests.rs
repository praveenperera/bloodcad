use std::fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use serde_json::Value;
use tempfile::TempDir;

use super::*;
use crate::budget::Budget;
use crate::report::{Basis, Subject, Verdict};
use crate::{
    Area, Design, Direction, Exceptions, Loop, Part, Plane, PrintedPiece, Printer, Relief, Seam,
    Solid, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// Between two corners
fn span(low: [f64; 3], high: [f64; 3]) -> Solid {
    let middle = [0, 1, 2].map(|i| (low[i] + high[i]) / 2.0);
    let [x, y, z] = [0, 1, 2].map(|i| mm(high[i] - low[i]));
    Solid::block(x, y, z, at(middle[0], middle[1], middle[2])).unwrap()
}

/// Runs out to nothing along the z axis
fn wedge() -> Solid {
    let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 5.0)].map(|(x, y)| (mm(x), mm(y)).into());
    Loop::polygon(&corners).unwrap().extrude(mm(10.0)).unwrap()
}

fn walls_of(solid: &Solid) -> Walls {
    Walls::of_within(solid.kernel(), WALL_TIME).unwrap_or_else(Walls::not_known)
}

fn measured(walls: &Walls) -> Thinnest {
    match walls {
        Walls::Measured(found) => *found,
        Walls::NotKnown(why) => panic!("{why}"),
    }
}

fn printed(part: Part) -> Vec<PrintedPiece> {
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.pieces().to_vec(),
        Err(refused) => refused.pieces().to_vec(),
    }
}

#[test]
fn the_thinnest_wall_is_named_and_also_a_sharp_edge() {
    let plate = span([38.8, 0.0, 0.0], [40.0, 20.0, 10.0]);
    let both = wedge().join(&plate).unwrap();
    let tile = span([0.0; 3], [10.0, 10.0, 0.4]);
    for (solid, text, has_edge) in [
        (&both, "thinnest wall 1.2 mm at (39.4, ", true),
        (&wedge(), "thinnest wall 10 mm at (", true),
        (&tile, "thinnest wall 0.4 mm at (", false),
    ] {
        let walls = walls_of(solid);
        let told = walls.to_string();
        assert!(told.starts_with(text), "{told}");
        assert_eq!(
            told.contains(", a sharp edge at (0, 0, "),
            has_edge,
            "{told}"
        );
        assert_eq!(measured(&walls).sharp_edge.is_some(), has_edge);
    }
    // half way through the tile
    let wall = measured(&walls_of(&tile)).wall.unwrap();
    assert!((wall.at.z.in_mm() - 0.2).abs() < 1e-9, "{wall:?}");
}

#[test]
fn the_wall_summary_measures_a_thin_roof_and_an_off_center_wall() {
    check_hollow_ball(at(0.0, 0.0, 4.2), 4.2, false);
    check_hollow_ball(at(3.0, 0.0, 3.0), 18.0_f64.sqrt(), true);
}

fn check_hollow_ball(hollow: Point3, offset: f64, warns: bool) {
    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN).unwrap();
    let ball = ball.cut(&Solid::sphere(mm(5.6), hollow).unwrap()).unwrap();
    let wanted = 10.0 - 5.6 - offset;
    let part = Part::new("ball", &ball)
        .unwrap()
        .with_least_contact(Area::ZERO)
        .unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let (report, pieces) = match design.verify(&Exceptions::none()) {
        Ok(own) => (own.report().clone(), own.pieces().to_vec()),
        Err(own) => (own.report.clone(), own.pieces().to_vec()),
    };
    let width = report
        .answers
        .iter()
        .find(|a| a.subject == Subject::BodyWidth);
    let width = width.unwrap();
    assert_eq!(
        (width.verdict, width.is_warning),
        (Verdict::Holds(Basis::Sampled), warns),
        "{width}"
    );
    let wall = measured(pieces[0].walls()).wall.unwrap();
    // facets of both balls are off by up to 0.01 mm
    assert!(
        (wall.size.in_mm() - wanted).abs() < 0.03,
        "{wall:?} for {wanted}"
    );
}

#[test]
fn a_solid_without_two_faces_across_from_each_other_has_no_wall() {
    let corners = [
        at(0.0, 0.0, 0.0),
        at(10.0, 0.0, 0.0),
        at(0.0, 10.0, 0.0),
        at(0.0, 0.0, 10.0),
    ];
    let corner = Solid::hull_of_points(&corners).unwrap();
    let walls = walls_of(&corner);
    assert_eq!(
        measured(&walls),
        Thinnest {
            wall: None,
            sharp_edge: None
        }
    );
    assert_eq!(walls.to_string(), "no two faces that make a wall");
}

#[test]
fn a_search_that_ends_says_that_nothing_is_known() {
    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN).unwrap();
    let part = Part::new("ball", &ball)
        .unwrap()
        .with_least_contact(Area::ZERO)
        .unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let dir = TempDir::new().unwrap();
    let budget = Budget::new().time(Duration::from_secs(30));
    let (verified, _export) = budget
        .run(|| {
            let verified = design.verify(&Exceptions::none()).unwrap();
            // verify does not search walls eagerly, so walls_within runs now; an early wall
            // search returns NotKnown without tripping the outer budget
            let walls = verified.pieces()[0].walls_within(Duration::ZERO);
            assert!(matches!(walls, Walls::NotKnown(_)), "{walls:?}");
            let export = verified.export(dir.path())?;
            Ok((verified, export))
        })
        .expect("an early wall search must not refuse a verified design or its export");
    let why = "the search ended before it knew: the time of the budget is over";
    let walls = verified.pieces()[0].walls();
    assert_eq!(walls, &Walls::NotKnown(why.into()));
    assert_eq!(
        walls.to_string(),
        format!("thinnest wall not known, as {why}")
    );
    let text = fs::read_to_string(dir.path().join("report.json")).unwrap();
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        report["parts"][0]["walls"],
        serde_json::json!({
            "evidence": "none",
            "is_known": false,
            "reason": why,
            "thinnest": null,
            "sharp_edge_at_mm": null,
        })
    );
}

#[test]
fn an_outer_budget_stop_is_prompt_and_does_not_poison_walls() {
    let tile = span([0.0; 3], [10.0, 10.0, 2.0]);
    let part = Part::new("tile", &tile).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let verified = design.verify(&Exceptions::none()).unwrap();

    // an already-set stop flag stops walls() immediately without poisoning the piece
    let stop = Arc::new(AtomicBool::new(true));
    let started = Instant::now();
    let stopped = Budget::new().stop_with(Arc::clone(&stop)).run(|| {
        assert_eq!(
            Walls::of_within(tile.kernel(), WALL_TIME),
            Err(Limit::Stopped)
        );
        let walls = verified.pieces()[0].walls();
        assert_eq!(
            walls,
            &Walls::NotKnown("the search ended before it knew: the run was asked to stop".into())
        );
        Ok(())
    });
    assert!(stopped.is_err());
    assert!(started.elapsed() < Duration::from_secs(1));

    // exporting under an already-tripped outer budget aborts cleanly without writing report.json
    let cancelled_dir = TempDir::new().unwrap();
    let started = Instant::now();
    let cancelled_export = Budget::new()
        .stop_with(stop)
        .run(|| verified.export(cancelled_dir.path()));
    assert_eq!(
        cancelled_export.unwrap_err().code,
        crate::fault::FaultCode::OverBudget
    );
    assert!(!cancelled_dir.path().join("report.json").exists());
    assert!(started.elapsed() < Duration::from_secs(1));

    // a shorter outer time limit also stops promptly and leaves the piece unpoisoned
    let started = Instant::now();
    let timed_out = Budget::new().time(Duration::ZERO).run(|| {
        assert_eq!(Walls::of_within(tile.kernel(), WALL_TIME), Err(Limit::Time));
        let walls = verified.pieces()[0].walls();
        assert_eq!(
            walls,
            &Walls::NotKnown(
                "the search ended before it knew: the time of the budget is over".into()
            )
        );
        Ok(())
    });
    assert!(timed_out.is_err());
    assert!(started.elapsed() < Duration::from_secs(1));

    // afterwards, with no tripped outer budget, walls() and export() measure normally
    let wall = measured(verified.pieces()[0].walls()).wall.unwrap();
    assert!((wall.size.in_mm() - 2.0).abs() < 1e-9);
    let dir = TempDir::new().unwrap();
    verified.export(dir.path()).unwrap();
    let report: Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("report.json")).unwrap()).unwrap();
    assert_eq!(report["parts"][0]["walls"]["is_known"], true);
}

#[test]
fn the_step_of_a_relief_is_no_wall() {
    // the first layer is 0.6 mm wide, and the wall above it 1.2 mm
    let wall = span([0.0; 3], [1.2, 20.0, 10.0]);
    let part = Part::new("wall", &wall).unwrap();
    let relieved = part.with_relief(Relief::By(mm(0.3))).unwrap();
    let (plain, relieved) = (printed(part), printed(relieved));
    assert_eq!((plain[0].relief, relieved[0].relief), (None, Some(mm(0.3))));
    assert_eq!(plain[0].walls(), relieved[0].walls());
    assert!((measured(plain[0].walls()).wall.unwrap().size.in_mm() - 1.2).abs() < 1e-9);
    let told = relieved[0].to_string();
    let words = ", first layer 0.3 mm narrower on each side, without the narrower first layer, \
                 thinnest wall 1.2 mm at (";
    assert!(told.contains(words), "{told}");
}

#[test]
fn each_piece_of_a_split_part_has_walls_of_its_own() {
    let thick = span([-20.0, 0.0, 0.0], [0.0, 10.0, 5.0]);
    let thin = span([-1.0, 0.0, 0.0], [20.0, 10.0, 2.0]);
    let bar = thick.join(&thin).unwrap();
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let seams = vec![Seam::new(cut, crate::Joint::Flat).unwrap()];
    let found: Vec<_> = printed(Part::split("bar", &bar, seams).unwrap())
        .iter()
        .map(|p| {
            let wall = measured(p.walls()).wall.unwrap().size.in_mm();
            (p.name.to_string(), (wall * 1e6).round() / 1e6)
        })
        .collect();
    assert_eq!(found, [("bar-1".into(), 5.0), ("bar-2".into(), 2.0)]);
}
