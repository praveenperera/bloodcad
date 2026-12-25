//! Poses, parts, plates and projects

use feruscad_kernel::{Affine, RoundOptions, cylinder, v3};

use super::super::file::File;
use super::super::material::Material;
use super::{
    Bed, Body, FaultCode, Mesh, Part, PartId, Plate, Pose, Result, between, block, brick, code,
    color, id, moved, of_bodies, part, plate, pose, project, said,
};
use crate::filament::Color;

#[test]
fn poses_follow_the_3mf_order_and_only_turn_and_move() {
    let turned = pose(Affine::turn_z(90.0));
    assert_eq!(
        turned.numbers(),
        [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]
    );
    let both = turned.then(moved(10.0, 0.0, 5.0)).unwrap();
    assert_eq!(both.apply(v3(1.0, 2.0, 3.0)), v3(8.0, 1.0, 8.0));
    assert_eq!(Pose::new(both.numbers()).unwrap(), both);
    let up = pose(Affine::turn_x(90.0)).apply(v3(0.0, 1.0, 0.0));
    assert_eq!(up, v3(0.0, 0.0, 1.0));
    let side = pose(Affine::turn_y(90.0)).apply(v3(0.0, 0.0, 1.0));
    assert_eq!(side, v3(1.0, 0.0, 0.0));

    let changed = |place: usize, to: f64| {
        let mut numbers = Pose::STILL.numbers();
        numbers[place] = to;
        said(Pose::new(numbers))
    };
    // a mirror, a stretch and a shear
    for (place, to) in [(0, -1.0), (4, 1.001), (1, 0.01)] {
        assert_eq!(
            changed(place, to),
            "transform: it stretches, shears or mirrors, and may only turn and move"
        );
    }
    assert_eq!(
        changed(9, f64::NAN),
        "transform: it has a number that is not finite or too large"
    );
}

#[test]
fn parts_and_plates_that_cannot_print_are_refused() {
    let long = "a".repeat(65);
    let bad = [
        "",
        "Basket",
        "frame_left",
        "-a",
        "a-",
        "a--b",
        "1st",
        "a/b",
        "é",
        &long,
    ];
    for bad in bad {
        assert_eq!(code(PartId::new("part", bad)), FaultCode::BadName);
    }
    assert_eq!(PartId::new("part", "frame-2").unwrap().as_str(), "frame-2");

    let floating = between(v3(0.0, 0.0, 1.0), v3(1.0, 1.0, 2.0));
    assert_eq!(
        said(part("lid", floating, Pose::STILL)),
        "part \"lid\": its underside is at z = 1 mm in place of 0"
    );
    let tips = "part \"lid\": its print transform tips or lifts it off the bed";
    let cube = block(1.0, 1.0, 1.0);
    for tipped in [
        pose(Affine::turn_x(90.0)),
        pose(Affine::turn_y(180.0)),
        moved(0.0, 0.0, 2.0),
    ] {
        assert_eq!(said(part("lid", cube.clone(), tipped)), tips);
    }
    // a turn too small to see still lifts one side of a wide part
    let wide = block(10.0, 250.0, 1.0);
    assert_eq!(said(part("lid", wide, pose(Affine::turn_x(0.08)))), tips);

    assert_eq!(
        said(Plate::new("spare", Vec::new())),
        "plate \"spare\": it has no parts"
    );
    let one = || vec![part("lid", cube.clone(), Pose::STILL).unwrap()];
    for bad in ["", "a\nb", "a\0"] {
        assert_eq!(code(Plate::new(bad, one())), FaultCode::BadName);
    }
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(code(Bed::new(256.0, bad)), FaultCode::OutOfRange);
    }
    for bad in [
        "",
        "/a",
        "../a",
        "a/../b",
        "a//b",
        "a/",
        ".print-files.json",
        "a b",
        "a\\b",
    ] {
        assert_eq!(code(File::new(bad, Vec::new())), FaultCode::BadName);
    }
}

#[test]
fn projects_that_cannot_print_are_refused() {
    let bed = (100.0, 50.0);
    let lid = || part("lid", block(1.0, 1.0, 1.0), Pose::STILL).unwrap();
    assert_eq!(
        said(project("box", bed, Vec::new())),
        "project: it has no plates"
    );
    let twice = vec![plate("a", vec![lid()]), plate("b", vec![lid()])];
    assert_eq!(
        said(project("box", bed, twice)),
        "part \"lid\": the id is used twice"
    );
    // it fits only without the turn
    let long = part("lid", block(60.0, 10.0, 1.0), pose(Affine::turn_z(90.0)));
    let turned = vec![plate("a", vec![long.unwrap()])];
    assert_eq!(
        said(project("box", bed, turned)),
        "part \"lid\": it is 5 mm over the edge of the bed"
    );
    for taken in ["assembly", "plate-1"] {
        let made = project(taken, bed, vec![plate("a", vec![lid()])]);
        assert_eq!(code(made), FaultCode::BadName);
    }
    let post = |i: usize| part(&format!("p-{i}"), block(1.0, 1.0, 1.0), Pose::STILL).unwrap();
    let plates = |count: usize| (0..count).map(|i| plate("a", vec![post(i)])).collect();
    assert_eq!(project("box", bed, plates(36)).unwrap().plates().len(), 36);
    assert_eq!(code(project("box", bed, plates(37))), FaultCode::TooLarge);
}

/// A body that lies between two corners, in the filament of a slot
fn piece(name: &str, low: [f64; 3], high: [f64; 3], slot: u64) -> Body {
    let at = |[x, y, z]: [f64; 3]| v3(x, y, z);
    let material = Material::new(slot, None, None).unwrap();
    Body::new(id(name), between(at(low), at(high)), Some(material), None)
}

/// A plate of 40 x 20 x 5 mm with a bar on or in it
fn badge(low: f64, high: f64) -> Result<Part> {
    let bodies = vec![
        piece("base", [-20.0, -10.0, 0.0], [20.0, 10.0, 5.0], 1),
        piece("bar", [-15.0, -2.0, low], [15.0, 2.0, high], 2),
    ];
    of_bodies("badge", bodies, Pose::STILL, Pose::STILL)
}

#[test]
fn bodies_of_one_part_may_touch_and_are_refused_when_they_share_material() {
    // on top, a hair inside as files round it, and far below
    for (low, high) in [(5.0, 6.0), (5.000_000_1, 6.0), (4.99995, 6.0)] {
        assert_eq!(badge(low, high).unwrap().bodies().len(), 2);
    }
    // sunk in, flush with the top, wholly inside and through both sides
    for (low, high, volume) in [
        (4.0, 6.0, 120),
        (4.0, 5.0, 120),
        (1.0, 2.0, 120),
        (0.0, 5.0, 600),
    ] {
        assert_eq!(
            said(badge(low, high)),
            format!(
                "part \"badge\", body \"bar\": it shares {volume} mm3 with body \"base\". Cut one out of the other"
            )
        );
        assert_eq!(code(badge(low, high)), FaultCode::Overlap);
    }
    // the lowest body counts, whichever it is
    assert_eq!(
        said(badge(-1.0, 0.0)),
        "part \"badge\": its underside is at z = -1 mm in place of 0"
    );
    let still = Pose::STILL;
    assert_eq!(
        said(of_bodies("badge", Vec::new(), still, still)),
        "part \"badge\": it has no bodies"
    );
    let twins = vec![
        piece("a", [0.0; 3], [1.0; 3], 1),
        piece("a", [2.0, 0.0, 0.0], [3.0, 1.0, 1.0], 1),
    ];
    assert_eq!(
        said(of_bodies("badge", twins, still, still)),
        "part \"badge\": two of its bodies are called \"a\""
    );
}

#[test]
fn an_inlay_fits_the_hole_that_was_cut_for_it_at_any_angle() {
    let body = |name: &str, s: &feruscad_kernel::Solid| {
        Body::new(id(name), Mesh::of(s).unwrap(), None, None)
    };
    for turn in [0.0, 17.0, 33.3, 45.0] {
        let place = Affine::turn_z(turn).then(Affine::shift(v3(31.7, 12.9, 0.0)));
        let base = brick(v3(60.0, 40.0, 4.0), v3(-30.0, -20.0, 0.0));
        let base = base.moved(place).unwrap();
        let peg = cylinder(7.0, 2.0, RoundOptions::default()).unwrap();
        let peg = peg.moved(Affine::shift(v3(5.0, 3.0, 2.0)).then(place));
        let peg = peg.unwrap();
        let cut = base.cut(&peg).unwrap();
        let sign = |base| {
            let bodies = vec![body("base", base), body("peg", &peg)];
            of_bodies("sign", bodies, Pose::STILL, Pose::STILL)
        };
        assert_eq!(said(sign(&cut)), "accepted", "turned by {turn}");
        assert_eq!(code(sign(&base)), FaultCode::Overlap);
    }
}

#[test]
fn slots_names_and_colors_of_filaments_are_checked() {
    let blue = color("#1e90Ff");
    assert_eq!(
        (blue, blue.to_string()),
        (Color::rgb(0x1e, 0x90, 0xff), "#1E90FF".into())
    );
    for bad in [
        "", "1E90FF", "#1E90F", "#1E90FFF", "#1E90FG", "red", "#+1E90F",
    ] {
        assert_eq!(
            said(bad.parse::<Color>()),
            format!("color \"{bad}\": a color looks like #1E90FF")
        );
    }
    for bad in [0, 33, u64::MAX] {
        assert_eq!(
            said(Material::new(bad, None, None)),
            format!("slot {bad}: filament slots go from 1 to 32")
        );
    }
    let two_lines = Material::new(1, Some("a\nb".into()), None);
    assert_eq!(code(two_lines), FaultCode::BadName);
    let petg = |name: &str, color| Material::new(2, Some(name.into()), color).unwrap();
    let white = petg("White PETG", Some(color("#FFFFFF")));
    assert_eq!((white.slot(), white.name()), (2, Some("White PETG")));

    let post = |name, material| {
        let body = Body::new(id(name), block(1.0, 1.0, 1.0), Some(material), None);
        of_bodies(name, vec![body], Pose::STILL, Pose::STILL).unwrap()
    };
    let parts = vec![post("a", white), post("b", petg("Black PETG", None))];
    assert_eq!(
        said(project("box", (100.0, 100.0), vec![plate("a", parts)])),
        "part \"b\": slot 2 has another name or color in an earlier part"
    );
}
