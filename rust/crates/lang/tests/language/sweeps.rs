//! Drawings along paths, lofts, pipes, springs, threads and solids around others

use bloodcad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").map(|(_, value)| value.to_string());
    printed(lines).into_iter().filter_map(value).collect()
}

/// The only fault of a model with these lines
fn fault_of(lines: &str) -> String {
    let text = around(lines);
    let source = Source::new("example.bcad", text.as_str());
    let outcome = run_with(&source, &[]);
    let told = errors(&outcome);
    let [fault] = &told[..] else {
        panic!("one fault: {told:?}")
    };
    fault.render(&source)
}

#[test]
fn a_bar_follows_a_bent_path() {
    let corners =
        "let corners = [(0mm, 0mm, 0mm), (0mm, 0mm, 30mm), (80mm, 0mm, 30mm), (80mm, 0mm, 0mm)]
let bar = circle(radius: 5mm)?
";
    let lines = "let way = wire_bent(corners, radius: 12mm)?
let handle = bar.sweep(way)?
let _size = dbg(handle.bounds().size())
let _full = dbg((handle.volume() / 1mm3 / 3.14159265 / 25 - way.length() / 1mm).abs() < 0.5)
let _mid = dbg(way.at(0.5)?)
let _back = dbg(way.reversed().direction(0)?)
let tube = bar.sweep(way, wall: .Inside(1mm))?
let _tube = dbg((tube.volume() / handle.volume() * 100).round())
let turned = rectangle(width: 10mm, height: 4mm)?.sweep(wire([(0mm, 0mm, 0mm), (0mm, 0mm, 40mm)])?, up: Y, twist: 90deg, size: .To(0.5))?
let _turned = dbg((turned.volume() / 1mm3).round())
let _end = dbg(turned.find_face(faces().facing(Z))?.area())";
    assert_eq!(
        values_of(&format!("{corners}{lines}")),
        [
            "(90mm, 10mm, 35mm)",
            "true",
            "(40mm, 0mm, 30mm)",
            "Z",
            "36",
            // a prism that shrinks to a half has 7/12 of the full one, however it turns
            "933",
            "10mm2",
        ]
    );
    let tight = fault_of(&format!(
        "{corners}let _bar = bar.sweep(wire_bent(corners, radius: 4mm)?)?"
    ));
    assert!(tight.contains("bend_too_tight"), "{tight}");
}

#[test]
fn a_duct_goes_from_a_square_to_a_circle() {
    let lines = "let way = wire_bent([(0mm, 0mm, 0mm), (0mm, 0mm, 60mm), (60mm, 0mm, 60mm)], radius: 40mm)?
let stops = [drawing_at(0, rectangle(width: 40mm, height: 40mm)?), drawing_at(1, circle(radius: 16mm)?)]
let duct = sweep_between(stops, way, change: .Eased, wall: .Inside(1.2mm))?
let _light = dbg(duct.volume() < 25000mm3)
let _ends = dbg(duct.faces(faces().flat().facing(-Z))?.len())
let high = plane(at: (0mm, 0mm, 12mm), facing: Z)?
let foot = loft([section(rectangle(width: 30mm, height: 30mm)?, on: GROUND), section(circle(radius: 8mm)?, on: high)])?
let _foot = dbg(foot.bounds().size())
let tip = loft([section(rectangle(width: 30mm, height: 30mm)?, on: GROUND)], end: (0mm, 0mm, 10mm))?
let _tip = dbg((tip.volume() / 1mm3).round())
let ring = rectangle(width: 20mm, height: 20mm)?.with_holes([circle(radius: 4mm)?])?
let _hollow = dbg((loft([section(ring, on: GROUND), section(ring, on: high)])?.volume() - ring.extrude(12mm)?.volume()).abs() < 0.01mm3)";
    assert_eq!(
        values_of(lines),
        ["true", "1", "(30mm, 30mm, 12mm)", "3000", "true"]
    );
}

#[test]
fn pipes_and_walls_that_lean_come_out_as_named() {
    let lines = "let run = wire([(-30mm, 0mm, 0mm), (30mm, 0mm, 0mm)])?
let branch = wire([(0mm, 0mm, 0mm), (0mm, 0mm, 25mm)])?
let arms = [pipe_arm(run, bore: 10mm), pipe_arm(branch, bore: 6mm)]
let _flat = dbg(pipe(arms, wall: 1.5mm)?.faces(faces().flat())?.len())
let _round = dbg(((pipe(arms, wall: 1.5mm)?.volume() - rounded_pipe(arms, wall: 1.5mm, radius: 3mm)?.volume()) / 1mm3).round())
let plan = rectangle(width: 60mm, height: 40mm)?
let block = plan.extrude_shaped(20mm, taper: -5deg)?
let _wider = dbg(((block.bounds().size().x - 60mm) / 2 / 20mm - tan(5deg)).abs() < 0.001)
let tray = block.punch(plan, on: plane(at: (0mm, 0mm, 20mm), facing: Z)?, depth: 18mm, draft: 5deg)?
let _tray = dbg(tray.volume() < block.volume() / 2)
let _beveled = dbg(plan.extrude_beveled(10mm, bevel: 1mm)?.find_face(faces().facing(Z))?.area())
let roof = box(width: 80mm, depth: 80mm, height: 10mm, center: (0mm, 0mm, 45mm))?
let post = circle(radius: 4mm)?.extrude_to(roof, into: 0.2mm)?
let _post = dbg(post.bounds().size().z)
let half = block.halved(plane(at: (0mm, 0mm, 5mm), facing: Z)?)?
let _low = dbg(half.back.ok_or(\"it has a lower half\")?.bounds().size().z)
let _leans = dbg(box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?.draft(faces().facing(X), angle: 45deg, neutral: GROUND)?.find_face(faces().facing(Z))?.area())";
    assert_eq!(
        values_of(lines),
        [
            "3", "15", "true", "true", "2204mm2", "40.2mm", "5mm", "200mm2"
        ]
    );
}

#[test]
fn a_hull_lies_around_solids_and_points() {
    let lines = "let a = box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 0mm))?
let b = a.moved((20mm, 0mm, 0mm))?
let _long = dbg(hull([a, b])?.bounds().size())
let _dents = dbg((a.is_convex(), a.join(b)?.is_convex()))
let tip = [(0mm, 0mm, 0mm), (10mm, 0mm, 0mm), (0mm, 10mm, 0mm), (0mm, 0mm, 10mm)]
let _tip = dbg(hull_of_points(tip)?.volume() == polyhedron(tip, [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]])?.volume())
let _grown = dbg(box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 0mm))?.grown_by(a)?.bounds().size())";
    assert_eq!(
        values_of(lines),
        [
            "(30mm, 10mm, 10mm)",
            "(true, false)",
            "true",
            "(20mm, 20mm, 20mm)",
        ]
    );
}

#[test]
fn a_wall_comes_apart_with_a_tongue() {
    let lines = "let wall = box(width: 100mm, depth: 4mm, height: 30mm, center: (0mm, 0mm, 15mm))?
let cut = plane(at: (0mm, 0mm, 0mm), facing: X)?
let both = wall.split_lap(faces().facing(-Y), at: cut, end: plane(at: (12mm, 0mm, 0mm), facing: X)?, thickness: 1.8mm)?
let _back = dbg(both.back.bounds().size().x)
let _front = dbg((both.front.bounds().size().x / 0.1mm).round())";
    assert_eq!(values_of(lines), ["62mm", "497"]);
}

#[test]
fn springs_and_threads_fit_together() {
    let lines = "let spring = compression_spring(wire: 2mm, coil: 16mm, turns: 5, rise: .Length(40mm))?
let _free = dbg(spring.free_length())
let _pushed = dbg(spring.solid_length() < 16mm)
let _solid = dbg((spring.solid()?.bounds().size().z - 40mm).abs() < 0.001mm)
let pulled = extension_spring(wire: 1.6mm, coil: 12mm, turns: 8, upper: .Plain)?
let _pulled = dbg(pulled.free_length() > pulled.solid_length())
let wound = torsion_spring(wire: .Flat(width: 2mm, height: 1.5mm), coil: 14mm, turns: 5.25, lower_leg: 20mm, upper_leg: 15mm)?
let _wound = dbg(wound.solid()?.summary()?.bodies)
let screw = threaded_rod(diameter: 12mm, pitch: 1.75mm, length: 10mm, clearance: 0.4mm)?
let nut = box(width: 30mm, depth: 30mm, height: 10mm, center: (0mm, 0mm, 5mm))?.cut(thread_cutter(diameter: 12mm, pitch: 1.75mm, length: 10mm, clearance: 0.4mm)?)?
let _free = dbg(match nut.common(screw) { Ok(_) => \"they touch\", Err(own) => if own.code == .NothingLeft { \"free\" } else { \"other\" } })
let jar = cylinder(radius: 20mm, height: 12mm, at: (0mm, 0mm, 0mm))?.join(thread_ridge(radius: 20mm, pitch: 4mm, height: 8mm, hand: .Left)?)?
let _jar = dbg(jar.bounds().size().x > 44mm)";
    assert_eq!(
        values_of(lines),
        ["40mm", "true", "true", "true", "1", "free", "true"]
    );
    let touching = fault_of(
        "let _short = compression_spring(wire: 2mm, coil: 16mm, turns: 5, rise: .Length(12mm))?",
    );
    assert!(touching.contains("coils_touch"), "{touching}");
}
