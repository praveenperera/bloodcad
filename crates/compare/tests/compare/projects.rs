//! Differences between what a slicer reads from two 3MF files

use feruscad_compare::{Asked, Comparison, Held, Limit, Sameness, Verdict, What};

use crate::made::{block, close, compared, folder, mesh, three_mf, wrong};

const PAINT: &str = "pid=\"9\" p1=\"1\" paint_color=\"8\"";

fn model() -> String {
    let (base, lid) = (
        block([0.0; 3], [10.0; 3]),
        block([2.0, 2.0, 10.0], [6.0, 6.0, 1.0]),
    );
    format!(
        "<model unit=\"millimeter\"><metadata name=\"Application\">one</metadata><resources>
         <basematerials id=\"9\"><base name=\"black\" displaycolor=\"#000000\"/><base name=\"red\" displaycolor=\"#FF0000\"/></basematerials>
         <object id=\"1\" name=\"base\" pid=\"9\" pindex=\"0\">{}</object><object id=\"2\" name=\"lid\">{}</object>
         <object id=\"3\" name=\"box\"><components><component objectid=\"1\"/><component objectid=\"2\"/></components></object>
         <object id=\"4\" name=\"spare\">{}</object></resources>
         <build><item objectid=\"3\" transform=\"1 0 0 0 1 0 0 0 1 30 40 0\"/><item objectid=\"4\"/></build></model>",
        mesh(&base, PAINT),
        mesh(&lid, ""),
        mesh(&lid, ""),
    )
}

const SETTINGS: &str = "<config>
    <object id=\"3\"><metadata key=\"name\" value=\"box\"/><metadata key=\"enable_support\" value=\"1\"/>
    <part id=\"1\" subtype=\"normal_part\"><metadata key=\"extruder\" value=\"2\"/></part><part id=\"2\" subtype=\"normal_part\"/></object>
    <object id=\"4\"><metadata key=\"name\" value=\"spare\"/></object>
    <plate><metadata key=\"plater_id\" value=\"1\"/><metadata key=\"plater_name\" value=\"left\"/><model_instance><metadata key=\"object_id\" value=\"3\"/><metadata key=\"instance_id\" value=\"0\"/></model_instance></plate>
    <plate><metadata key=\"plater_id\" value=\"2\"/><model_instance><metadata key=\"object_id\" value=\"4\"/><metadata key=\"instance_id\" value=\"0\"/></model_instance></plate></config>";

/// The file beside one with something else in its model or its settings
fn changed(from: &str, to: &str, asked: &Asked) -> Comparison {
    let (model, settings) = (model(), SETTINGS.to_owned());
    let (other, more) = (model.replacen(from, to, 1), settings.replacen(from, to, 1));
    assert!(
        (&other, &more) != (&model, &settings) || from == to,
        "{from} is not there"
    );
    let one = folder(&[("kit.3mf", three_mf(&model, &settings))]);
    let two = folder(&[("kit.3mf", three_mf(&other, &more))]);
    compared(one.path(), two.path(), asked)
}

#[test]
fn the_same_project_agrees() {
    let c = changed("box", "box", &close());
    assert_eq!(wrong(&c), []);
    assert!(
        matches!(c.verdict(), Verdict::Agree { holds, .. } if holds > 60),
        "{}",
        c.verdict()
    );
}

#[test]
fn blood_reference_application_metadata_agrees_with_feruscad() {
    let blood = model().replacen(">one<", ">BloodCAD<", 1);
    let ferus = model().replacen(">one<", ">FerusCAD<", 1);
    let other = model().replacen(">one<", ">Other<", 1);
    let one = folder(&[("kit.3mf", three_mf(&blood, SETTINGS))]);
    let two = folder(&[("kit.3mf", three_mf(&ferus, SETTINGS))]);
    let three = folder(&[("kit.3mf", three_mf(&other, SETTINGS))]);
    assert_eq!(wrong(&compared(one.path(), two.path(), &close())), []);
    assert_eq!(
        wrong(&compared(two.path(), three.path(), &close())),
        [What::Setting]
    );
}

#[test]
fn a_triangle_with_another_material_at_a_corner_is_refused_and_never_the_same() {
    let mixed = "pid=\"9\" p1=\"1\" p2=\"1\" p3=\"0\" paint_color=\"8\"";
    let c = changed(PAINT, mixed, &close());
    assert_eq!(wrong(&c), [What::Readable], "{c}");
    assert!(
        c.to_string().contains("do not all name one material"),
        "{c}"
    );
}

#[test]
fn everything_that_a_slicer_reads_is_compared() {
    let cases = [
        (">one<", ">two<", vec![What::Setting]),
        ("name=\"red\"", "name=\"blue\"", vec![What::Colored]),
        ("#000000", "#101010", vec![What::Material]),
        ("pindex=\"0\"", "pindex=\"1\"", vec![What::Material]),
        (
            "paint_color=\"8\"",
            "paint_color=\"4\"",
            vec![What::Painted],
        ),
        (PAINT, "", vec![What::Painted, What::Colored]),
        // the list is that of the object then
        (PAINT, "p1=\"0\" paint_color=\"8\"", vec![What::Colored]),
        (
            "\"enable_support\" value=\"1\"",
            "\"enable_support\" value=\"0\"",
            vec![What::Setting],
        ),
        (
            "<metadata key=\"enable_support\" value=\"1\"/>",
            "",
            vec![What::Setting],
        ),
        (
            "\"extruder\" value=\"2\"",
            "\"extruder\" value=\"1\"",
            vec![What::Setting],
        ),
        ("value=\"left\"", "value=\"right\"", vec![What::Setting]),
        // the plate has the other part
        (
            "\"object_id\" value=\"4\"",
            "\"object_id\" value=\"3\"",
            vec![What::OnPlate],
        ),
        // the place is no part of the build
        (
            "\"object_id\" value=\"4\"",
            "\"object_id\" value=\"5\"",
            vec![What::OnPlate],
        ),
    ];
    for (from, to, want) in cases {
        let c = changed(from, to, &close());
        assert_eq!(wrong(&c), want, "{from} -> {to}\n{c}");
        // the same difference is told and not judged when it does not matter
        let any = Asked {
            settings: Sameness::Any,
            area: Limit::Any,
            ..close()
        };
        let c = changed(from, to, &any);
        assert_eq!(wrong(&c), [], "{from} -> {to}");
        assert!(c.to_string().contains("Not judged: area"), "{c}");
    }
}

#[test]
fn material_that_became_a_support_blocker_is_a_lost_part() {
    let (from, to) = (
        "id=\"2\" subtype=\"normal_part\"",
        "id=\"2\" subtype=\"support_blocker\"",
    );
    assert_eq!(
        wrong(&changed(from, to, &close())),
        [What::There, What::Kind]
    );
    let any = Asked {
        settings: Sameness::Any,
        ..close()
    };
    assert_eq!(wrong(&changed(from, to, &any)), [What::There]);
}

#[test]
fn where_a_part_lies_is_apart_from_its_shape() {
    // 0.2 mm along the plate. The parts of the finished object are read from the same file, so they are elsewhere too
    let any = Asked {
        surface: Limit::Any,
        bounds: Limit::Any,
        center: Limit::Any,
        ..close()
    };
    let c = changed("30 40 0", "30.2 40 0", &any);
    assert_eq!(wrong(&c), [What::Pose]);
    let pose = c
        .findings()
        .find(|f| f.what == What::Pose)
        .and_then(|f| f.apart)
        .expect("it was measured");
    assert!((pose.by - 0.2).abs() < 1e-9, "{}", pose.by);
    let of_shape = c
        .groups
        .iter()
        .filter(|g| matches!(g.about, feruscad_compare::Subject::ItemBody { .. }))
        .flat_map(|g| &g.findings)
        .filter(|f| f.what == What::SurfaceThere)
        .map(|f| f.apart.expect("it was measured").by);
    assert!(of_shape.fold(0.0, f64::max) < 1e-9);

    // a quarter turn on the plate keeps the box of a square part but not where its lid is, nor how it is painted
    let c = changed(
        "1 0 0 0 1 0 0 0 1 30 40 0",
        "0 1 0 -1 0 0 0 0 1 40 40 0",
        &close(),
    );
    assert_eq!(wrong(&c), []);
}

#[test]
fn a_missing_part_or_plate_is_found() {
    let c = changed("<item objectid=\"4\"/>", "", &close());
    assert_eq!(wrong(&c), [What::There, What::OnPlate]);
    let c = changed("<component objectid=\"2\"/>", "", &close());
    assert!(wrong(&c).contains(&What::There));
    let at = SETTINGS
        .find("<plate><metadata key=\"plater_id\" value=\"2\"")
        .expect("it is there");
    let c = changed(&SETTINGS[at..], "</config>", &close());
    assert_eq!(wrong(&c), [What::OnPlate]);
}

#[test]
fn a_file_that_cannot_be_read_agrees_with_nothing() {
    let stl = crate::made::stl(&block([0.0; 3], [10.0; 3]));
    let broken = b"no archive".to_vec();
    let one = folder(&[("a.stl", stl), ("kit.3mf", broken)]);
    let any = Asked {
        settings: Sameness::Any,
        ..close()
    };
    assert_eq!(
        wrong(&compared(one.path(), one.path(), &any)),
        [What::Readable]
    );
}

#[test]
fn parts_of_single_files_belong_together_whatever_is_asked_about_settings() {
    let (whole, any) = (
        model(),
        Asked {
            settings: Sameness::Any,
            ..close()
        },
    );
    let folder = folder(&[
        ("a.3mf", three_mf(&whole, "")),
        (
            "b.3mf",
            three_mf(&whole.replace("\"spare\"", "\"broken\""), ""),
        ),
    ]);
    let [a, b] = ["a.3mf", "b.3mf"].map(|name| folder.path().join(name));
    assert_eq!(wrong(&compared(&a, &a, &any)), []);
    assert_eq!(wrong(&compared(&a, &b, &any)), [What::There]);
    // the part that only one has is a body with a hole now
    let last = whole.rfind("<triangle ").expect("it has triangles");
    let end = last + whole[last..].find("/>").expect("it ends") + 2;
    let open = [&whole[..last], &whole[end..]]
        .concat()
        .replace("\"spare\"", "\"broken\"");
    std::fs::write(&b, three_mf(&open, "")).expect("the folder is there");
    let mut found = wrong(&compared(&a, &b, &any));
    found.sort_by_key(|w| format!("{w:?}"));
    assert_eq!(found, [What::Sound, What::There]);
}

#[test]
fn paint_that_only_one_file_has_fails_without_a_share() {
    let c = changed(PAINT, "", &close());
    let back = changed("box", "box", &close());
    assert_eq!(wrong(&back), []);
    // read the other way around, so that the first one has none
    let (plain, painted) = (model().replacen(PAINT, "", 1), model());
    let one = folder(&[("kit.3mf", three_mf(&plain, SETTINGS))]);
    let two = folder(&[("kit.3mf", three_mf(&painted, SETTINGS))]);
    let new = compared(one.path(), two.path(), &close());
    for (c, gone) in [(&c, Some(100.0)), (&new, None)] {
        let paint = c
            .findings()
            .find(|f| f.what == What::Painted)
            .expect("it is painted");
        assert_eq!(
            (paint.held.clone(), paint.apart.map(|a| a.by)),
            (Held::Fails, gone)
        );
        assert!(!c.to_string().contains("inf"), "{c}");
    }
}
