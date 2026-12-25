//! Holes and bosses, drawings on faces, and shapes on a grid

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::model::{around, errors, printed, run_with};
use feruscad::{Point3, Printer, Solid, mm, write_stl_text};
use feruscad_lang::source::Source;
use feruscad_lang::{Job, Limits, calls, run};

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").map(|(_, value)| value.to_string());
    printed(lines).into_iter().filter_map(value).collect()
}

const PLATE: &str =
    "let plate = box(width: 60mm, depth: 40mm, height: 8mm, center: (0mm, 0mm, 0mm))?
let wide = cylinder(radius: 6mm, height: 10mm, at: (0mm, 0mm, -5mm))?
let narrow = cylinder(radius: 2.1mm, height: 10mm, at: (-20mm, 0mm, 1mm))?
let body = plate.cut(wide)?.cut(narrow)?
";

#[test]
fn holes_are_found_by_what_they_are() {
    let lines = format!(
        "{PLATE}let screw = body.find_feature(features().holes().blind())?
let _radius = dbg(screw.radius())
let _at = dbg(screw.at())
let _through = dbg(screw.goes_through())
let _kind = dbg(match screw.kind() {{
    .Hole(radius, depth, floor: .Flat, ..) => (radius, depth)
    _ => return Err(fault(\"it is no hole with a flat floor\"))
}})
let _many = dbg(body.features(features().holes()).unwrap_len())
"
    )
    .replace(".unwrap_len()", "?.len()");
    assert_eq!(
        values_of(&lines),
        [
            "Some(2.1mm)",
            "(-20mm, 0mm, 4mm)",
            "Some(false)",
            "(2.1mm, 3mm)",
            "2"
        ]
    );
}

#[test]
fn a_function_takes_what_a_case_of_the_sdk_holds() {
    let lines = format!(
        "fn floor(end: HoleEnd) -> Text {{ match end {{ .Flat => \"flat\", .Open => \"open\", _ => \"other\" }} }}
{PLATE}let screw = body.find_feature(features().holes().blind())?
let _ends = dbg(match screw.kind() {{
    .Hole(mouth, floor: end, ..) => (floor(mouth), floor(end))
    _ => (\"none\", \"none\")
}})"
    );
    assert_eq!(values_of(&lines), ["(open, flat)"]);
}

#[test]
fn every_type_that_a_call_shows_has_a_name_in_a_model() {
    let mut names = BTreeSet::new();
    for call in calls(None) {
        for word in call
            .signature
            .split(|own: char| !own.is_alphanumeric() && own != '.')
        {
            // `Surface.Flat` has a type in front of the dot, `one.name` a value, and a constant such as `FRONT` no small letter
            let name = word.split('.').next().unwrap_or_default();
            let is_type = name.starts_with(|own: char| own.is_ascii_uppercase())
                && name.contains(|own: char| own.is_ascii_lowercase());
            if is_type {
                names.insert(name.to_string());
            }
        }
    }
    for known in ["HoleEnd", "OutlineShape", "BoreEnd", "Surface", "Solid"] {
        assert!(names.contains(known), "{known} is not in {names:?}");
    }
    for name in &names {
        let takes = match name.as_str() {
            "List" | "Option" | "Result" => format!("{name}<Length>"),
            _ => name.clone(),
        };
        let source = Source::new(
            "example.fcad",
            around(&format!("fn own(_given: {takes}) -> Int {{ 3 }}")),
        );
        let outcome = run_with(&source, &[]);
        let told = errors(&outcome);
        let told: Vec<_> = told.iter().map(|own| own.message.as_str()).collect();
        assert!(told.is_empty(), "{name}: {told:?}");
    }
}

#[test]
fn descriptions_of_features_combine() {
    let lines = format!(
        "{PLATE}let _none = dbg(body.features(features().bosses())?.len())
let _up = dbg(body.features(features().holes().along(Z))?.len())
let _across = dbg(body.features(features().along(X, up_to: 10deg))?.len())
let _left = dbg(body.find_feature(features().within((-30mm, -20mm, 0mm), (-10mm, 20mm, 9mm)))?.radius())
let _not = dbg(body.find_feature(features().holes().not(features().through()))?.radius())
let _or = dbg(body.find_features(features().with_radius(6mm).or(features().with_radius(2.1mm)))?.len())
let _near = dbg(body.nearest_feature(features().holes(), to: (5mm, 0mm, 4mm))?.radius())
let _missed = dbg(match body.find_feature(features().holes().with_radius(4.2mm)) {{ Ok(_) => \"found\", Err(own) => if own.code == .NotFound {{ \"not found\" }} else {{ \"other\" }} }})"
    );
    let values = values_of(&lines);
    assert_eq!(
        values,
        [
            "0",
            "2",
            "0",
            "Some(2.1mm)",
            "Some(2.1mm)",
            "2",
            "Some(6mm)",
            "not found"
        ]
    );
}

#[test]
fn a_shaft_tells_its_steps_and_flats() {
    let lines = "let shaft = cylinder(radius: 5mm, height: 20mm, at: (0mm, 0mm, 0mm))?
let end = cylinder(radius: 3mm, height: 10mm, at: (0mm, 0mm, 20mm))?
let flat = box(width: 10mm, depth: 4mm, height: 40mm, center: (0mm, 6mm, 10mm))?
let shaft = shaft.join(end)?.cut(flat)?
let boss = shaft.find_feature(features().bosses().with_radius(5mm))?
let bore = match boss.bore() { Some(bore) => bore, None => return Err(fault(\"a boss has one\")) }
let _hollow = dbg(bore.is_hollow())
let _length = dbg(bore.length())
let _steps = dbg(for step in bore.steps() { step.from })
let _ends = dbg(bore.ends())
let _flats = dbg(for flat in shaft.flats_on(boss)? { (flat.off, flat.whole) })";
    assert_eq!(
        values_of(lines),
        [
            "false",
            "30mm",
            "[3mm, 5mm]",
            "(Level, Level)",
            "[(4mm, true)]"
        ]
    );
}

#[test]
fn drawings_lie_on_faces() {
    let lines = "let outside = cylinder(radius: 15mm, height: 40mm, at: (0mm, 0mm, 0mm))?
let tube = outside.cut(cylinder(radius: 12mm, height: 42mm, at: (0mm, 0mm, -1mm))?)?
let front = tube.skin_at(at: (0mm, -15mm, 20mm), up: Z)?
let arrow = polygon([(-6mm, -3mm), (6mm, 0mm), (-6mm, 3mm)])?
let _more = dbg(tube.raised(arrow, on: front, height: 0.8mm)?.volume() > tube.volume())
let _less = dbg(tube.engraved(arrow, on: front, depth: 0.8mm)?.volume() < tube.volume())
let _deep = dbg(match tube.engraved(arrow, on: front, depth: 3.5mm) { Ok(_) => \"cut\", Err(own) => if own.code == .ThroughWall { \"through\" } else { \"other\" } })
let slot = rounded_rectangle(width: 14mm, height: 5mm, radius: 2.5mm)?
let _pierced = dbg(tube.pierced(slot, on: front)?.volume() < tube.volume())
let _place = dbg(front.place((0mm, 5mm), height: 1mm))
let _turn = dbg(match front.turn_length() { Some(own) => abs(own - 30mm * 180deg.radians()) < 0.001mm, None => false })
let egg = sphere(radius: 20mm, center: (0mm, 0mm, 0mm))?
let above = plane(at: (0mm, 0mm, 30mm), facing: Z)?
let marked = egg.engraved_along(arrow, from: above, depth: 1mm)?
let _stretch = dbg(marked.longest_stretch < 1.1 && marked.least_depth > 0.9mm && marked.solid.volume() < egg.volume())
let wall = outside.unrolled_at(at: (15mm, 0mm, 10mm), up: Z)?
let _wall = dbg(abs(wall.outline().bounds().height() - 40mm) < 0.001mm)";
    assert_eq!(
        values_of(lines),
        [
            "true",
            "true",
            "through",
            "true",
            "(0mm, -16mm, 25mm)",
            "true",
            "true",
            "true"
        ]
    );
}

#[test]
fn weights_are_added_and_long_parts_are_measured() {
    let lines = "let foot = box(width: 30mm, depth: 30mm, height: 4mm, center: (0mm, 0mm, -2mm))?
let steel = foot.balance(7.8g/cm3)?
let _mass = dbg(steel.mass())
let _center = dbg(steel.center())
let _both = dbg(balance_of([steel, steel])?.mass())
let _turn = dbg((steel.inertia_around(Z) / 1g / 1mm2).round())
let long = box(width: 50mm, depth: 6mm, height: 4mm, center: (0mm, 0mm, 0mm))?.moved(turn(30deg, around: Z))?.main_box()
let _long = dbg((long.length, long.width, long.height))
let _near = dbg(foot.nearest_to((20mm, 0mm, -2mm))?)";
    assert_eq!(
        values_of(lines),
        [
            "28.08g",
            "(0mm, 0mm, -2mm)",
            "56.16g",
            "4212",
            "(50mm, 6mm, 4mm)",
            "(15mm, 0mm, -2mm)"
        ]
    );
}

#[test]
fn grids_make_what_has_no_exact_step() {
    let lines = "let plate = box(width: 30mm, depth: 20mm, height: 4mm, center: (0mm, 0mm, 0mm))?
let post = cylinder(radius: 5mm, height: 10mm, at: (0mm, 0mm, 0mm))?
let foot = plate.blend(post, radius: 2mm, cell: 0.4mm)?
let _foot = dbg(foot.volume() > plate.join(post)?.volume())
let _exact = dbg(plate.grid_error())
let block = box(width: 20mm, depth: 20mm, height: 20mm, center: (0mm, 0mm, 0mm))?
let wall = graded_along(axis(through: (0mm, 0mm, 0mm), along: Z), from: -10mm, to: 10mm, first: 1.8mm, last: 1.4mm)
let gyroid = lattice(.Gyroid, period: 10mm, wall)?
let light = block.infilled(gyroid, wall: 1.6mm, cell: 0.7mm)?
let _light = dbg(light.volume() < block.volume() * 0.8 && light.grid_error() > 0mm)
let _thin = dbg(match block.latticed(lattice(.Gyroid, period: 10mm, wall: 0.8mm)?, cell: 0.7mm) { Ok(_) => \"made\", Err(own) => if own.code == .TooThin { \"too thin\" } else { \"other\" } })
let egg = implicit_sphere(radius: 5mm)?.smooth_join(capsule(from: (0mm, 0mm, 0mm), to: (9mm, 0mm, 0mm), radius: 2mm)?, width: 1mm)?
let _inside = dbg(egg.distance((0mm, 0mm, 0mm)) < 0mm)
let _solid = dbg(egg.moved((0mm, 0mm, 3mm))?.to_solid(cell: 0.5mm)?.volume() > 500mm3)";
    assert_eq!(
        values_of(lines),
        ["true", "0mm", "true", "too thin", "true", "true"]
    );
}

#[test]
fn a_shape_cannot_double_without_end() {
    let text = "/// Any\ninput radius: Length = 5mm in 1mm..=9mm\nfn build() -> Result<Design> {
let ball = implicit_sphere(radius)?
let all = for _i in 0..40 with all = ball { all.join(all)? }
design(parts: [part(\"ball\", all.to_solid(cell: 1mm)?)?])
}";
    let began = Instant::now();
    let outcome = run_with(&Source::new("example.fcad", text), &[]);
    assert_eq!(errors(&outcome).len(), 1);
    let told = format!("{:?}", outcome.checked.problems);
    assert!(told.contains("more than 1000 shapes"), "{told}");
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_grid_ends_with_the_time_of_a_run() {
    let text = "/// Any\ninput radius: Length = 5mm in 1mm..=9mm\nfn build() -> Result<Design> {
let ball = implicit_sphere(radius)?
let all = for i in 0..300 with all = ball { all.smooth_join(ball.moved((0.1mm * i, 0mm, 0mm))?, width: 1mm)? }
design(parts: [part(\"ball\", all.to_solid(cell: 0.35mm)?)?])
}";
    let began = Instant::now();
    let limits = Limits {
        time: Duration::from_millis(300),
        ..Limits::default()
    };
    let outcome = run(&Job {
        source: &Source::new("example.fcad", text),
        sizes: &[],
        printer: Printer::unmeasured(),
        limits,
        read: &|_| Ok(Vec::new()),
    });
    let told = format!("{:?}", outcome.checked.problems);
    assert!(told.contains("the time of the budget is over"), "{told}");
    assert!(began.elapsed() < Duration::from_secs(3));
}

#[test]
fn grips_and_textures_close_around_a_part() {
    let lines = "let knob = cylinder(radius: 15mm, height: 20mm, at: (0mm, 0mm, 0mm))?
let side = knob.skin_at(at: (0mm, -15mm, 10mm), up: Z)?
let grip = knob.gripped(on: side, length: 16mm, pattern: .Diamond(30deg), pitch: 2.5mm)?
let _grooves = dbg(grip.grooves)
let _less = dbg(grip.solid.volume() < knob.volume() && grip.overhang < 45deg)
let coin = knob.gripped(on: side, length: 22mm, pattern: .Straight, low: .Open, high: .Open)?
let _coin = dbg(coin.solid.volume() < knob.volume())
let _short = dbg(match knob.gripped(on: side, length: 1mm) { Ok(_) => \"made\", Err(own) => if own.code == .BadBand { \"bad band\" } else { \"other\" } })
let waves = height_map(for y in 0..12 { for x in 0..12 { 0.5 + 0.5 * cos(30deg * x) * cos(30deg * y) } })?
let _map = dbg((waves.columns(), waves.rows()))
let whole = knob.whole_skin_at(at: (0mm, -15mm, 10mm), up: Z)?
let _length = dbg(whole.length)
let rough = knob.engraved_texture(waves, on: whole.skin, span: .Around(12), height: whole.length, relief: 0.8mm, open: .Both)?
let _rough = dbg(rough.solid.volume() < knob.volume() && rough.triangles < 200000)
let patch = knob.raised_texture(waves, on: side, span: .Width(12mm), height: 12mm, fade: 2mm)?
let _patch = dbg(patch.solid.volume() > knob.volume())
let _uneven = dbg(match height_map([[0, 1], [1]]) { Ok(_) => \"made\", Err(own) => if own.code == .BadCount { \"bad count\" } else { \"other\" } })";
    assert_eq!(
        values_of(lines),
        [
            "38",
            "true",
            "true",
            "bad band",
            "(12, 12)",
            "20mm",
            "true",
            "true",
            "bad count"
        ]
    );
}

/// What `dbg` prints with a file in place of the one that an input names, or the first error
pub fn told_with(file: &[u8], lines: &str) -> Result<Vec<String>, String> {
    let text = around(&format!(
        "/// Of another program\ninput file: File = \"any\"\nfn all() -> Result<()> {{\n{lines}\n}}\nfn build() -> Result<Design> {{\nall()?\ndesign(parts: [part(\"any\", box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?)?])\n}}"
    ));
    let source = Source::new("example.fcad", text.as_str());
    let outcome = run(&Job {
        source: &source,
        sizes: &[],
        printer: Printer::unmeasured(),
        limits: Limits::default(),
        read: &|_| Ok(file.to_vec()),
    });
    if let Some(error) = errors(&outcome).first() {
        return Err(error.render(&source));
    }
    let value = |(_, text): &(_, String)| text.split_once(" = ").map(|(_, value)| value.into());
    Ok(outcome.log.iter().filter_map(value).collect())
}

#[test]
fn a_drawing_comes_from_a_file() {
    let svg = br#"<svg width="60mm" height="40mm" viewBox="0 0 60 40"><rect id="edge" width="60" height="40"/>
        <circle id="hole" cx="30" cy="20" r="8"/><text x="4" y="8">front</text></svg>"#;
    let lines = "let panel = file.read_svg()?
let _scale = dbg(panel.scale_source())
let _skipped = dbg(panel.skipped())
let _size = dbg(panel.drawing()?.extrude(3mm)?.bounds().size())
let _names = dbg(for own in panel.outlines() { own.name() })
let _large = dbg(file.read_svg(unit: 2mm)?.drawing()?.bounds().width())
let _path = dbg(svg_path(\"M0 0 H10 V5 H0 Z\", unit: 1mm)?.drawing()?.area())";
    assert_eq!(
        told_with(svg, lines).expect("the file is right"),
        [
            "File",
            "[(text, 1)]",
            "(60mm, 40mm, 3mm)",
            "[edge, hole]",
            "120mm",
            "50mm2"
        ]
    );
    let broken = told_with(
        b"<svg>\n<circle r='much'/></svg>",
        "let _own = file.read_svg()?",
    )
    .unwrap_err();
    assert!(
        broken.contains("error[bad_file]") && broken.contains("line 2"),
        "{broken}"
    );
}

#[test]
fn a_mesh_comes_from_a_file() {
    let block = Solid::block(mm(10.0), mm(20.0), mm(30.0), Point3::ORIGIN).expect("a block");
    let stl = write_stl_text(&[block], "block").expect("a file");
    let lines = "let scan = file.read_stl(unit: .Millimeter)?
let _size = dbg(scan.solid()?.bounds().size())
let _parts = dbg(for own in scan.parts() { own.solids()?.len() })
let _inch = dbg(file.read_stl(unit: .Inch)?.solid()?.bounds().size().x)
let _other = dbg(match file.read_3mf() { Ok(_) => \"read\", Err(own) => if own.code == .BadFile { \"bad file\" } else { \"other\" } })";
    assert_eq!(
        told_with(stl.as_bytes(), lines).expect("the file is right"),
        ["(10mm, 20mm, 30mm)", "[1]", "254mm", "bad file"]
    );
    // its faces and holes are found like those of a part that the model makes
    let round = Solid::cylinder(mm(3.0), mm(40.0), (mm(0.0), mm(0.0), mm(-20.0))).expect("a pin");
    let block = Solid::block(mm(20.0), mm(20.0), mm(30.0), Point3::ORIGIN).expect("a block");
    let drilled = block.cut(&round).expect("a block with a hole");
    let stl = write_stl_text(&[drilled], "drilled").expect("a file");
    let lines = "let body = file.read_stl(unit: .Millimeter)?.solid()?
let hole = body.find_feature(features().holes().through())?
let _size = dbg((hole.radius().or(0mm) - 3mm).abs() < 0.001mm)
let _deep = dbg(body.stretched(plane(at: (0mm, 8mm, 0mm), facing: Y)?, by: 5mm)?.bounds().size().y)";
    assert_eq!(
        told_with(stl.as_bytes(), lines).expect("the file is right"),
        ["true", "25mm"]
    );
    // the format has no unit, and nothing guesses one
    let without = told_with(stl.as_bytes(), "file.read_stl()?").unwrap_err();
    assert!(
        without.contains("unit") && without.contains("FileUnit"),
        "{without}"
    );
}

#[test]
fn heights_come_from_a_picture() {
    // a checkerboard of 4 x 4 pixels
    let png = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00, 0x8c,
        0x9a, 0xc1, 0xa2, 0x00, 0x00, 0x00, 0x0f, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60,
        0xf8, 0x0f, 0x85, 0x0c, 0x70, 0x16, 0x00, 0x4f, 0xc4, 0x07, 0xf9, 0xfd, 0x14, 0xad, 0x76,
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    let lines = "let _size = dbg(file.read_heights()?.columns())
let _rows = dbg(file.read_heights(.Brightness)?.rows())";
    assert_eq!(
        told_with(&png, lines).expect("the file is right"),
        ["4", "4"]
    );
}

#[test]
fn a_file_with_two_bodies_says_how_to_take_one() {
    let block = |at: f64| {
        let center = Point3::new(mm(at), mm(0.0), mm(0.0));
        Solid::block(mm(10.0), mm(10.0), mm(10.0), center).expect("a block")
    };
    let stl = write_stl_text(&[block(0.0), block(30.0)], "two").expect("a file");
    let refused = told_with(
        stl.as_bytes(),
        "let _one = file.read_stl(unit: .Millimeter)?.solid()?",
    )
    .unwrap_err();
    assert!(
        refused.contains("it has 2 bodies") && refused.contains("`solids()?` the bodies of a part"),
        "{refused}"
    );
    let lines = "let bodies = for own in file.read_stl(unit: .Millimeter)?.parts() { join_all(own.solids()?)? }
let _all = dbg(join_all(bodies)?.volume())";
    assert_eq!(
        told_with(stl.as_bytes(), lines).expect("the file is right"),
        ["2000mm3"]
    );
}

#[test]
fn a_bought_part_gives_its_sizes_and_its_solid() {
    let motor = include_bytes!("../../../feruscad/tests/samples/motor.step");
    let lines = "let bought = file.read_step()?
let _names = dbg(for body in bought.bodies() { body.name() })
let motor = bought.body(\"motor\")?
let holes = motor.solid()?.find_features(features().holes().with_radius(1.25mm))?
let _count = dbg((holes.len(), motor.places().len(), motor.placed()?.len()))
let _all = dbg(bought.solids()?.len())
let _told = dbg(bought.listing()?)
let _none = dbg(match bought.body(\"gear\") { Ok(_) => \"there\", Err(own) => own.reason() })";
    let told = told_with(motor, lines).expect("the file is read");
    let has = |text: &str| told.iter().any(|own| own.contains(text));
    assert!(
        has("[\"motor\", \"plug\"]") || has("[motor, plug]"),
        "{told:?}"
    );
    assert!(has("(4, 1, 1)"), "{told:?}");
    assert!(told.iter().any(|own| own == "2"), "{told:?}");
    assert!(has("42.3 x 42.3 x 60"), "{told:?}");
    assert!(has("gear"), "{told:?}");
    let broken = told_with(b"no step file", "let _bought = file.read_step()?");
    assert!(broken.is_err(), "{broken:?}");
}
