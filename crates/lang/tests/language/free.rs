//! Free surfaces, longer parts, inlays, frames, and what a nozzle can print

use crate::model::{around, errors, printed, run_with};
use feruscad_lang::source::Source;

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").map(|(_, value)| value.to_string());
    printed(lines).into_iter().filter_map(value).collect()
}

/// Whether each line that `dbg` prints is `true`
fn all_true(lines: &str, count: usize) {
    assert_eq!(values_of(lines), vec!["true"; count], "{lines}");
}

#[test]
fn a_bottle_goes_through_its_outlines() {
    all_true(
        "let level = plane(at: (0mm, 0mm, 60mm), facing: Z)?
let foot = rounded_rectangle(width: 44mm, height: 32mm, radius: 10mm)?
let neck = circle(radius: 9mm)?.on(level)
let bottle = loft([foot.on(GROUND), neck], start: .Along(Z), end: .Along(Z))?
let solid = bottle.filled()?
let _size = dbg(solid.bounds().size().x < 44.01mm)
let _high = dbg(solid.bounds().high().z == 60mm)
let shell = bottle.with_thickness(1.6mm, .Back)?
let _thin = dbg(shell.volume() < solid.volume() * 0.3)
let middle = plane(at: (0mm, 0mm, 25mm), facing: Z)?
let swells = match loft([foot.on(GROUND), foot.on(middle), neck]) {
    Ok(_) => false
    Err(own) => own.code == .Bulges
}
let _swells = dbg(swells)
let onto = foot.on(GROUND)
let closed = onto.is_closed()
let _closed = dbg(closed)
let _long = dbg(onto.length() > 130mm && onto.length() < 135mm)",
        6,
    );
}

#[test]
fn a_cover_goes_through_a_grid_of_points() {
    let values = values_of(
        "let rows = for j in 0..4 {
    for i in 0..6 {
        let along = i / 5
        let up = j / 3
        (50mm * along, 30mm * up, 8mm + 2mm * (up - 0.5) * (along - 0.5))
    }
}
let surface = surface_through(rows)?
let cover = surface.down_to(GROUND)?
let _volume = dbg((cover.volume() - 12000mm3).abs() < 1mm3)
let middle = surface.spot(along: 0.5, up: 0.5)?
let _middle = dbg(middle.at.distance_to((25mm, 15mm, 8mm)) < 0.001mm)
let _front = dbg(middle.front)
let _near = dbg((surface_near(rows, within: 0.1mm)?.down_to(GROUND)?.volume() - 12000mm3).abs() < 60mm3)
let ones = for _j in 0..4 { for _i in 0..6 { 1.0 } }
let pulled = surface_from_controls(rows, degree_along: 1, degree_up: 1, weights: ones)?
let _pulled = dbg((pulled.down_to(GROUND)?.volume() - 12000mm3).abs() < 1mm3)
let _degree = dbg(match surface_from_controls(rows, degree_up: 5) {
    Ok(_) => false
    Err(own) => own.code == .BadControls
})",
    );
    assert_eq!(
        values,
        ["true", "true", "(0, 0, 1)", "true", "true", "true"]
    );
}

#[test]
fn a_patch_closes_a_ring_and_rings_make_a_tube() {
    all_true(
        "let ring = wire_circle(radius: 10mm, around: Z)?
let cap = patch(ring, points: [(0mm, 0mm, 3mm)])?
let _top = dbg((cap.filled()?.bounds().high().z - 3mm).abs() < 0.01mm)
let _spot = dbg(cap.spot((0mm, 0mm, 9mm))?.at.distance_to((0mm, 0mm, 3mm)) < 0.01mm)
let skin = cap.with_thickness(1mm, .Front)?
let _skin = dbg(skin.volume() > 300mm3 && skin.volume() < 400mm3)
let rows = for j in 0..3 {
    for i in 0..12 { (10mm * cos(30deg * i), 10mm * sin(30deg * i), 10mm * j) }
}
let tube = surface_through(rows, row_ends: .Ring)?.filled()?
let _tube = dbg(tube.volume() > 6200mm3 && tube.volume() < 6300mm3)
let joined = joined_wires([
    wire([(0mm, 0mm, 0mm), (10mm, 0mm, 0mm)])?,
    wire_arc(from: (10mm, 0mm, 0mm), through: (5mm, 5mm, 0mm), to: (0mm, 0mm, 0mm))?,
])?
let _joined = dbg(joined.is_closed())
let curve = wire_through([(0mm, 0mm, 0mm), (5mm, 2mm, 1mm), (9mm, 0mm, 4mm)])?.moved(by: (1mm, 0mm, 0mm))?
let _start = dbg(curve.start().distance_to((1mm, 0mm, 0mm)) == 0mm && curve.end().distance_to((10mm, 0mm, 4mm)) < 0.000001mm)",
        6,
    );
}

#[test]
fn an_outline_along_a_bent_path_has_a_skin() {
    // the wall is 1 mm around a circle of 4 mm, along 18 and 28 mm and a quarter of a circle of 12
    all_true(
        "let corners = [(0mm, 0mm, 0mm), (0mm, 0mm, 30mm), (40mm, 0mm, 30mm)]
let path = wire_bent(corners, radius: 12mm)?
let _long = dbg((path.length() - 64.85mm).abs() < 0.01mm)
let pipe = circle(radius: 4mm)?.swept_surface(path)?
let wall = pipe.with_thickness(1mm, .Back)?
let _wall = dbg((wall.volume() - 1426mm3).abs() < 10mm3)
let _sharp = dbg(match circle(radius: 4mm)?.swept_surface(wire(corners)?) {
    Ok(_) => false
    Err(own) => own.code == .BadPath
})
let straight = wire([(0mm, 0mm, 0mm), (0mm, 0mm, 40mm)])?
let flat = ellipse(radius_x: 6mm, radius_y: 3mm)?
let screw = flat.swept_surface(straight, up: Y, twist: 90deg, size: .To(2))?.filled()?
let _screw = dbg((screw.bounds().size().y - 24mm).abs() < 0.05mm)
let waves: SweepTwist = .Stops([twist_at(0, 0deg), twist_at(0.5, 90deg), twist_at(1, 0deg)])
let swells: SweepSize = .Stops([size_at(0, x: 1, y: 1), size_at(0.5, x: 1.5, y: 1), size_at(1, x: 1, y: 1)])
let vase = flat.swept_surface(straight, up: Y, twist: waves, size: swells)?.filled()?
let _vase = dbg((vase.bounds().size().y - 18mm).abs() < 0.1mm)
let foot = drawing_at(0, circle(radius: 9mm)?)
let collar = [foot, drawing_at(0.4, circle(radius: 9mm)?), drawing_at(1, circle(radius: 4mm)?)]
let _swells = dbg(match collar.swept_surface(straight) {
    Ok(_) => false
    Err(own) => own.code == .Bulges
})
let _allowed = dbg(collar.swept_surface(straight, bulge: 2mm)?.filled()?.volume() > 6000mm3)
let rail = wire_through([(6mm, 0mm, 0mm), (9mm, 0mm, 20mm), (6mm, 0mm, 40mm)])?
let along = flat.swept_surface(straight, up: Y, frame: .Upright(Y), size: .WidthTo(rail))?.filled()?
let _along = dbg((along.bounds().high().x - 9mm).abs() < 0.05mm)
let curve = wire_bezier([(0mm, 0mm, 0mm), (20mm, 0mm, 5mm), (35mm, 15mm, 20mm), (50mm, 25mm, 35mm)])?
let target = wire([(0mm, 0mm, 120mm), (50mm, 25mm, 120mm)])?
let upright = flat.swept_surface(curve, up: Y, frame: .Upright(Z))?.filled()?
let toward = flat.swept_surface(curve, up: Y, frame: .Toward(target))?.filled()?
let _frames = dbg((upright.bounds().size().z - toward.bounds().size().z).abs() > 1mm)",
        9,
    );
}

#[test]
fn a_bracket_gets_longer_and_its_hole_stays() {
    all_true(
        "let bar = box(width: 60mm, depth: 20mm, height: 6mm, center: (0mm, 0mm, 0mm))?
let hole = cylinder(radius: 3mm, height: 20mm, at: (20mm, 0mm, -10mm))?
let bracket = bar.cut(hole)?
let long = bracket.stretched(at: plane(at: (0mm, 0mm, 0mm), facing: X)?, by: 10mm)?
let _long = dbg(long.bounds().size().x == 70mm)
let _same = dbg(long.find_feature(features().holes())?.radius() .is_some())
let end = bracket.find_face(faces().facing(X))?
let _short = dbg(bracket.stretched_at(end, by: -4mm)?.bounds().size().x == 56mm)
let _much = dbg(match bracket.stretched_at(end, by: -8mm) {
    Ok(_) => false
    Err(own) => own.code == .NotStraight
})",
        4,
    );
}

#[test]
fn an_inlay_and_its_body_are_the_part() {
    all_true(
        "let knob = cylinder(radius: 15mm, height: 30mm, at: (0mm, 0mm, 0mm))?
let side = knob.skin_at(at: (0mm, -15mm, 15mm), up: Z)?
let ring = circle(radius: 6mm)?.drawing().cut(circle(radius: 3mm)?.drawing())?
let held = InlayFit.Lip(width: 1mm, below: 0.8mm)
let made = knob.inlaid(ring, on: side, depth: 2mm, fit: held)?
let _whole = dbg((made.body.volume() + made.inlay.volume() - knob.volume()).abs() < 0.001mm3)
let tight = circle(radius: 6mm)?.drawing().cut(circle(radius: 0.8mm)?.drawing())?
let _loose = dbg(match knob.inlaid(tight, on: side, depth: 2mm, fit: held) {
    Ok(_) => false
    Err(own) => own.code == .LoosePiece
})
let apart = knob.inlaid(ring, on: side, depth: 2mm, fit: .Gap(0.15mm))?
let _apart = dbg(apart.body.volume() + apart.inlay.volume() < knob.volume())
let front = plane(at: (0mm, -30mm, 15mm), facing: -Y)?
let along = knob.inlaid_along(circle(radius: 4mm)?.drawing(), from: front, depth: 1mm)?
let _along = dbg((along.body.volume() + along.inlay.volume() - knob.volume()).abs() < 0.001mm3)",
        4,
    );
}

#[test]
fn a_nozzle_says_what_it_cannot_draw() {
    all_true(
        "let thin = rectangle(width: 5mm, height: 0.3mm)?.drawing()
let _thin = dbg(match STANDARD_NOZZLE.check_drawing(thin) {
    Ok(_) => false
    Err(own) => own.code == .Unprintable
})
STANDARD_NOZZLE.check_drawing(circle(radius: 6mm)?.drawing())?
STANDARD_NOZZLE.check_relief(0.6mm, .Upright)?
let _flat = dbg(!STANDARD_NOZZLE.relief(0.1mm, .Up).depth_shows)
let read = STANDARD_NOZZLE.legibility(thin)?
let _width = dbg((read.thinnest_stroke.width - 0.3mm).abs() < 0.001mm && !read.strokes_hold)
let fine = nozzle(line: 0.25mm, layer: 0.1mm)?
let _fine = dbg(fine.line() == 0.25mm && fine.layer() == 0.1mm && fine.least_stroke() < 0.3mm)
let knob = cylinder(radius: 15mm, height: 30mm, at: (0mm, 0mm, 0mm))?
let grip = knob.gripped(on: knob.skin_at(at: (15mm, 0mm, 15mm), up: Z)?, length: 16mm)?
STANDARD_NOZZLE.check_grip(grip)?
let _grip = dbg(STANDARD_NOZZLE.grip(grip).holds)",
        5,
    );
}

#[test]
fn a_cylinder_lies_between_two_points() {
    let lines =
        "let rod = cylinder_along(from: (-5mm, 0mm, 3mm), to: (15mm, 0mm, 3mm), radius: 2mm)?
dbg(rod.bounds().low())
dbg(rod.bounds().high())";
    assert_eq!(values_of(lines), ["(-5mm, -2mm, 1mm)", "(15mm, 2mm, 5mm)"]);
}

#[test]
fn a_drawing_on_a_plane_stands_upright() {
    let size = |facing: &str| {
        let lines = format!(
            "let flag = polygon([(0mm, 0mm), (30mm, 0mm), (30mm, 10mm), (0mm, 10mm)])?
let on = flag.extrude(1mm, on: plane(at: (0mm, 0mm, 5mm), facing: {facing})?)?.bounds()
dbg(on.low())
dbg(on.high())"
        );
        values_of(&lines).join(" to ")
    };
    assert_eq!(size("Z"), "(0mm, 0mm, 5mm) to (30mm, 10mm, 6mm)");
    assert_eq!(size("-Z"), "(0mm, -10mm, 4mm) to (30mm, 0mm, 5mm)");
    assert_eq!(size("-Y"), "(0mm, -1mm, 5mm) to (30mm, 0mm, 15mm)");
    assert_eq!(size("Y"), "(-30mm, 0mm, 5mm) to (0mm, 1mm, 15mm)");
    assert_eq!(size("X"), "(0mm, 0mm, 5mm) to (1mm, 30mm, 15mm)");
    assert_eq!(size("-X"), "(-1mm, -30mm, 5mm) to (0mm, 0mm, 15mm)");
    // a found face lies as the plane does
    all_true(
        "let block = box(width: 40mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?
let (side, on) = block.drawing_of(block.find_face(faces().facing(Y))?)?
let size = side.bounds()
let _wide = dbg(abs(size.width() - 40mm) < 0.000001mm)
let _high = dbg(abs(size.height() - 10mm) < 0.000001mm)
let flag = polygon([(0mm, 0mm), (5mm, 0mm), (5mm, 2mm), (0mm, 2mm)])?
let own = flag.extrude(1mm, on: on)?.bounds().size()
let _same = dbg(own.distance_to((5mm, 1mm, 2mm)) < 0.000001mm)",
        3,
    );
    // on a slope the y still goes as far up as the plane allows, and the x stays level
    all_true(
        "let flag = rectangle(width: 30mm, height: 10mm)?
let slope = plane(at: (0mm, 0mm, 0mm), facing: direction(toward: (0mm, -1mm, 1mm))?)?
let size = flag.extrude(1mm, on: slope)?.bounds().size()
let _level = dbg((size.x - 30mm).abs() < 0.000001mm)
let _up = dbg((size.z - 11mm * sin(45deg)).abs() < 0.000001mm)",
        2,
    );
}

#[test]
fn two_places_are_compared_by_their_distance() {
    let source = Source::new(
        "example.fcad",
        around("dbg((1mm, 2mm, 3mm) == (1mm, 2mm, 3mm))"),
    );
    let outcome = run_with(&source, &[]);
    let [problem] = &errors(&outcome)[..] else {
        panic!("one error: {:?}", errors(&outcome));
    };
    assert_eq!(
        problem.hint.as_deref(),
        Some("write `a.distance_to(b) < 0.001mm`")
    );
}

#[test]
fn bars_meet_in_balls() {
    all_true(
        "let feet = [(30mm, 30mm, 0mm), (-30mm, 30mm, 0mm), (-30mm, -30mm, 0mm), (30mm, -30mm, 0mm)]
let tops = for foot in feet { (foot.x / 2, foot.y / 2, 40mm) }
let legs = for i in 0..4 { bar(from: feet[i], to: tops[i], radius: 2mm) }
let ring = for i in 0..4 { bar(from: tops[i], to: tops[(i + 1) % 4], radius: 1.5mm) }
let _lean = dbg(legs[0].lean()? < 30deg)
let above = box(width: 100mm, depth: 100mm, height: 100mm, center: (0mm, 0mm, 50mm))?
let stand = frame(legs.concat(ring), trim: above)?
let _flat = dbg(stand.bounds().low().z.abs() < 0.000001mm)
let _apart = dbg(match frame(legs) {
    Ok(_) => false
    Err(own) => own.code == .Apart
})
let _posts = dbg(frame(legs, bodies: .Several)?.summary()?.bodies == 4)
let _alone = dbg(legs[0].solid()?.volume() > 500mm3)",
        5,
    );
}
