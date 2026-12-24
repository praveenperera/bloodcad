//! Holes and bosses, drawings on faces, and shapes on a grid

use std::time::{Duration, Instant};

use crate::model::{errors, printed, run_with};
use bloodcad::Printer;
use bloodcad_lang::source::Source;
use bloodcad_lang::{Job, Limits, run};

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
let long = box(width: 50mm, depth: 6mm, height: 4mm, center: (0mm, 0mm, 0mm))?.moved(turn(30deg, around: Z))?.main_box()
let _long = dbg((long.length, long.width, long.height))
let _near = dbg(foot.nearest_to((20mm, 0mm, -2mm))?)";
    assert_eq!(
        values_of(lines),
        [
            "28.08g",
            "(0mm, 0mm, -2mm)",
            "56.16g",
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
    let outcome = run_with(&Source::new("example.bcad", text), &[]);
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
        source: &Source::new("example.bcad", text),
        sizes: &[],
        printer: Printer::unmeasured(),
        limits,
        read: &|_| Ok(Vec::new()),
    });
    let told = format!("{:?}", outcome.checked.problems);
    assert!(told.contains("the time of the budget is over"), "{told}");
    assert!(began.elapsed() < Duration::from_secs(3));
}
