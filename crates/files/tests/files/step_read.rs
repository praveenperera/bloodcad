//! STEP files of other programs: bodies, places, names, units and colors

use std::f64::consts::PI;

use feruscad_files::ImportErrorKind::{
    BadNumber, BadSyntax, BadUnit, Cycle, Empty, Missing, TooDeep, TooMany, Truncated, Unsupported,
};
use feruscad_files::{
    FilePlace, ImportErrorKind, PartName, RoundFaces, StepChild, StepFault, StepGroup, StepMissing,
    StepModel, StepPart, read_step, write_step,
};
use feruscad_kernel::ShapeErrorKind::InsideOut;
use feruscad_kernel::{
    Affine, Color, FaceNumber, Id, ORIGIN, Placement, Solid, Surface, Tolerance, TrimmedErrorKind,
    v3,
};

use super::step_sample::{Link, MILLI, Sample, changed, one_bar, read, row, two_bars};
use super::step_write::hollowed;
use super::support::{assert_near, on_line, plate, rod, stood};

/// Why the first body with a name cannot be read
#[track_caller]
pub fn fault_of(m: &StepModel, name: &str) -> StepFault {
    m.body(name).unwrap().shape.as_ref().unwrap_err().clone()
}

/// What is wrong in a record of a body
#[track_caller]
pub fn damage_of(m: &StepModel, name: &str) -> ImportErrorKind {
    match fault_of(m, name) {
        StepFault::Damaged(e) => {
            assert!(matches!(e.place, Some(FilePlace::Line(8..))), "{e}");
            e.kind
        }
        other => panic!("no damage: {other}"),
    }
}

fn is_close(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() <= slack
}

pub fn surfaces_of(s: &Solid) -> Vec<Surface> {
    let faces = (0..s.face_count()).map(FaceNumber::new);
    faces.filter_map(|f| s.surface(f)).collect()
}

#[track_caller]
fn only(m: &StepModel) -> &Solid {
    assert_eq!(m.bodies.len(), 1);
    m.bodies[0].solid().unwrap()
}

/// Where the assembly puts the origin of a body
fn origins(m: &StepModel, body: usize) -> Vec<f64> {
    let places = m.bodies[body].places.iter();
    places.map(|p| p.point(ORIGIN).len()).collect()
}

#[test]
fn a_bar_with_an_exact_cylinder_comes_back_in_millimeters_from_any_unit() {
    let si = |prefix: &str| format!("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT({prefix},.METRE.))");
    let inch = "(CONVERSION_BASED_UNIT('INCH',#2)LENGTH_UNIT()NAMED_UNIT(#1))";
    for (length, scale) in [
        (MILLI, 1.0),
        (&si("$"), 1000.0),
        (&si(".CENTI."), 10.0),
        (&si(".DECI."), 100.0),
        (inch, 25.4),
    ] {
        let mut s = Sample::default();
        s.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
        s.add("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#3)");
        s.add(MILLI);
        let b = s.bar("bar", 1.0, 2.0);
        let c = s.context_in(length);
        s.part("Bar", &[b], c);
        let m = s.read();
        assert_eq!((m.unit, m.bodies.len()), (Some(scale), 1));
        let body = m.body("Bar").unwrap();
        let solid = body.solid().unwrap();
        assert!(is_close(solid.bounds().size().z, 2.0 * scale, 1e-9));
        assert_eq!(solid.face_count(), 3);
        let volume = solid.volume_props().volume / (scale * scale * scale);
        assert!(is_close(volume, 2.0 * PI, 0.02), "{volume}");
        assert!(body.shape.as_ref().unwrap().off < 1e-9);
        assert!(is_close(body.span.unwrap().size().z, 2.0 * scale, 1e-9));
        let surfaces = surfaces_of(solid);
        let mut radii = surfaces.iter().filter_map(|s| match s {
            Surface::Cylinder { radius, .. } => Some(*radius),
            _ => None,
        });
        assert!(is_close(radii.next().unwrap(), scale, 1e-9));
        assert_eq!(radii.next(), None);
    }
}

#[test]
fn an_assembly_puts_its_copies_in_their_places_whichever_way_it_is_written() {
    for turned in [false, true] {
        let m = two_bars(turned).read();
        assert_eq!((m.bodies.len(), m.bodies[0].places.len()), (1, 2));
        let placed = m.solids().unwrap();
        assert_eq!(placed.len(), 2);
        let (a, b) = (placed[0].bounds(), placed[1].bounds());
        assert!(is_close(a.low.x, 9.0, 0.01) && is_close(a.high.z, 2.0, 1e-9));
        // the second one lies along x
        assert!(is_close(b.low.x, 0.0, 1e-9) && is_close(b.high.x, 2.0, 1e-9));
        assert!(is_close(b.center().y, 20.0, 0.01));
    }
}

#[test]
fn a_part_without_a_name_of_its_own_has_the_name_of_its_place() {
    // Open CASCADE calls every body SOLID that is in a named group
    let text = changed(&two_bars(false).text(), "SOLID_BREP('bar'", "SOLID_BREP(''");
    let named = changed(&text, "PRODUCT('Bar','Bar'", "PRODUCT('SOLID','SOLID'");
    let name = |text: &str| read(text).unwrap().bodies[0].name.clone();
    assert_eq!(name(&named), "bar 0");
    // a name that is there wins
    assert_eq!(name(&text), "Bar");
    // and one that a program made up is still better than the name of the whole
    assert_eq!(name(&changed(&named, "'bar 0'", "'NAUO1'")), "Pair");
}

#[test]
fn a_shape_that_is_used_by_a_map_has_the_places_of_its_uses() {
    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    let home = s.frame([0.0; 3]);
    let shape = s.add(format!("SHAPE_REPRESENTATION('',({b},{home}),{c})"));
    let map = s.add(format!("REPRESENTATION_MAP({home},{shape})"));
    let uses = [5.0, 9.0].map(|z| {
        let place = s.frame([0.0, 0.0, z]);
        s.add(format!("MAPPED_ITEM('',{map},{place})"))
    });
    s.part_as("SHAPE_REPRESENTATION", "Stack", &uses, c);
    let m = s.read();
    assert_eq!((m.bodies.len(), &*m.bodies[0].name), (1, "bar"));
    assert_eq!(origins(&m, 0), [5.0, 9.0]);
}

#[test]
fn a_body_on_an_unknown_surface_is_named_with_it_and_the_others_are_read() {
    let mut s = Sample::default();
    let odd = s.bar_with("odd", 3.0, 4.0, "OFFSET_SURFACE('',#1,1.,.F.)");
    let good = s.bar("good", 1.0, 2.0);
    let c = s.context();
    s.part("Odd", &[odd], c);
    s.part("Good", &[good], c);
    let m = s.read();
    assert_eq!(m.bodies.len(), 2);
    let fault = StepFault::Surface {
        kind: "offset surface".into(),
        faces: 1,
    };
    assert_eq!(fault_of(&m, "Odd"), fault);
    let span = m.body("Odd").unwrap().span.unwrap();
    assert!(is_close(span.high.x, 3.0, 1e-9));
    assert_eq!((span.low.z, span.high.z), (0.0, 4.0));
    let good = m.body("Good").unwrap().solid().unwrap();
    assert!(is_close(good.volume_props().volume, 2.0 * PI, 0.02));
    // no list of solids without it
    let name = "Odd".to_owned();
    assert_eq!(m.solids().unwrap_err(), StepMissing::Unread { name, fault });
    let names = vec!["Odd".to_owned(), "Good".to_owned()];
    assert_eq!(m.body("Bad").unwrap_err(), StepMissing::NoBody { names });
}

#[test]
fn an_edge_far_from_its_face_is_told_with_the_gap() {
    let mut s = Sample::default();
    // the walls of the bar are 0.2 mm farther out than its rims
    let at = s.frame([0.0; 3]);
    let b = s.bar_with(
        "bar",
        1.0,
        2.0,
        &format!("CYLINDRICAL_SURFACE('',{at},1.2)"),
    );
    let c = s.context();
    s.part("Bar", &[b], c);
    match fault_of(&s.read(), "Bar") {
        StepFault::Apart { gap } => assert!(is_close(gap, 0.2, 1e-9), "{gap}"),
        other => panic!("{other}"),
    }
}

#[test]
fn surfaces_without_a_body_are_told() {
    let mut s = Sample::default();
    let at = s.frame([0.0; 3]);
    let c = s.context();
    let lines = s.add("GEOMETRIC_CURVE_SET('',(#1))");
    s.part_as("SHAPE_REPRESENTATION", "Lines", &[lines, at], c);
    let m = s.read();
    assert_eq!(m.bodies.len(), 1);
    let kind = "geometric curve set".into();
    assert_eq!(fault_of(&m, "Lines"), StepFault::Loose { kind });

    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    let shell = s.all("CLOSED_SHELL")[0];
    let open = changed(s.get(shell), "CLOSED_SHELL", "OPEN_SHELL");
    s.set(shell, open);
    s.set(b, "NOTHING()");
    let model = s.add(format!("SHELL_BASED_SURFACE_MODEL('',({shell}))"));
    s.part_as("MANIFOLD_SURFACE_SHAPE_REPRESENTATION", "Open", &[model], c);
    let kind = "surfaces".into();
    assert_eq!(fault_of(&s.read(), "Open"), StepFault::Loose { kind });
}

#[test]
fn what_feruscad_writes_comes_back_the_same() {
    let holed = plate(20.0, 10.0, 3.0).cut(&rod(2.0, 9.0, ORIGIN)).unwrap();
    let inner = stood(3.0, 2.0, 1.0, v3(3.0, 3.0, 3.0));
    let hollow = hollowed(&plate(9.0, 9.0, 9.0), &inner);
    let red: Color = "#CC0000".parse().unwrap();
    let up = Placement::new(Affine::shift(v3(0.0, 0.0, 30.0))).unwrap();
    let part = |name: &str| name.parse::<PartName>().unwrap();
    let (red_plate, plain) = (holed.painted().with_color(red), hollow.painted());
    let children = vec![
        StepChild::Part(StepPart {
            name: part("plate"),
            shape: &red_plate,
            places: vec![Placement::STILL, up],
        }),
        StepChild::Part(StepPart {
            name: part("box in a box"),
            shape: &plain,
            places: vec![Placement::STILL],
        }),
    ];
    let name = part("all");
    let file = write_step(&StepGroup { name, children }, RoundFaces::Facets).unwrap();
    let m = read(file.text()).unwrap();
    let told: Vec<_> = m
        .bodies
        .iter()
        .map(|b| (&*b.name, b.places.len()))
        .collect();
    assert_eq!(told, [("plate", 2), ("box in a box", 1)]);
    for (name, s) in [("plate", &holed), ("box in a box", &hollow)] {
        let back = m.body(name).unwrap().solid().unwrap();
        let (new, old) = (back.volume_props().volume, s.volume_props().volume);
        assert!(is_close(new, old, 1e-6 * old), "{name}: {new} for {old}");
        let (new, old) = (back.surface_props().area, s.surface_props().area);
        assert!(is_close(new, old, 1e-6 * old), "{name}: {new} for {old}");
        assert_eq!(back.shell_count(), s.shell_count());
        let (new, old) = (back.bounds(), s.bounds());
        assert!(new.low.distance_to(old.low) < 1e-9 && new.high.distance_to(old.high) < 1e-9);
    }
    let color = |name: &str| m.body(name).unwrap().painted().unwrap().color();
    assert_eq!((color("plate"), color("box in a box")), (Some(red), None));
}

#[test]
fn a_damaged_file_is_refused_with_the_line() {
    let text = one_bar(MILLI).text();
    let after = |old: &str, new: &str| read(&changed(&text, old, new)).unwrap_err();
    assert_eq!(read("").unwrap_err(), on_line(BadSyntax, 1));
    assert_eq!(
        read("solid x\nendsolid").unwrap_err(),
        on_line(BadSyntax, 1)
    );
    let end = text.lines().count();
    // the rest of the file is one record without a number
    assert_eq!(after("ENDSEC;\nEND-ISO", "ISO").kind, Truncated);
    assert_eq!(after("END-ISO-10303-21;", ""), on_line(Truncated, end + 1));
    assert_eq!(after("#2=", "#1="), on_line(BadSyntax, 9));
    assert_eq!(after(".MILLI.", ".GIGA.").kind, BadUnit);
    let mut plain = Sample::default();
    plain.context();
    assert_eq!(plain.try_read().unwrap_err(), Empty.into());
}

#[test]
fn a_part_inside_of_itself_is_refused() {
    let mut s = Sample::default();
    let c = s.context();
    let home = s.frame([0.0; 3]);
    let at = |i: usize| Link(home.0 + i);
    s.add(format!("SHAPE_REPRESENTATION('',({}),{c})", at(4)));
    let map = s.add(format!("REPRESENTATION_MAP({home},{})", at(1)));
    s.add(format!("SHAPE_REPRESENTATION('',({}),{c})", at(5)));
    s.add(format!("MAPPED_ITEM('',{},{home})", at(6)));
    s.add(format!("MAPPED_ITEM('',{map},{home})"));
    s.add(format!("REPRESENTATION_MAP({home},{})", at(3)));
    assert_eq!(s.try_read().unwrap_err().kind, Cycle);

    // and one that is its own part
    let mut s = Sample::default();
    let c = s.context();
    let home = s.frame([0.0; 3]);
    let next = Link(home.0 + 3);
    let list = s.add(format!("SHAPE_REPRESENTATION('',({next}),{c})"));
    let map = s.add(format!("REPRESENTATION_MAP({home},{list})"));
    s.add(format!("MAPPED_ITEM('',{map},{home})"));
    assert_eq!(s.try_read().unwrap_err(), on_line(Cycle, 7 + next.0));
}

/// Lists inside each other, each `copies` times in the next one, with a bar in the innermost
fn nested(levels: usize, copies: usize) -> Sample {
    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    let home = s.frame([0.0; 3]);
    let mut items = vec![b];
    for _ in 0..levels {
        let list = s.add(format!("SHAPE_REPRESENTATION('',({}),{c})", row(&items)));
        let map = s.add(format!("REPRESENTATION_MAP({home},{list})"));
        let used = |_| s.add(format!("MAPPED_ITEM('',{map},{home})"));
        items = (0..copies).map(used).collect();
    }
    s.part_as("SHAPE_REPRESENTATION", "All", &items, c);
    s
}

#[test]
fn assemblies_have_a_limit_on_their_depth_and_their_parts() {
    let m = nested(60, 1).read();
    assert_eq!((m.bodies.len(), m.bodies[0].places.len()), (1, 1));
    assert_eq!(nested(5, 6).read().bodies[0].places.len(), 7_776);
    let deep = nested(70, 1).try_read().unwrap_err();
    assert_eq!(deep, TooDeep { most: 64 }.into());
    // a file of 40 kB that asks for ten billion bars
    let many = nested(10, 10).try_read().unwrap_err();
    assert_eq!(many, TooMany { most: 100_000 }.into());
}

#[test]
fn a_cone_may_open_against_its_axis() {
    for (low, high, angle) in [
        (10.0, 5.0, "-0.7853981633974483"),
        (5.0, 10.0, "0.7853981633974483"),
    ] {
        let mut s = Sample::default();
        // its axis is the first frame that the bar adds after its corners
        let side = format!("CONICAL_SURFACE('',#8,{low:?}E0,{angle})");
        let b = s.any_bar("plug", [low, high], [0.0, 5.0], Some(&side));
        assert!(s.get(Link(8)).starts_with("AXIS2_PLACEMENT_3D"));
        let c = s.context();
        s.part("Plug", &[b], c);
        let m = s.read();
        let volume = only(&m).volume_props().volume;
        assert!(is_close(volume, 916.297857, 0.5), "{volume}");
        let surfaces = surfaces_of(only(&m));
        let cones: Vec<f64> = surfaces
            .iter()
            .filter_map(|s| match s {
                Surface::Cone {
                    degrees,
                    hollow: false,
                    ..
                } => Some(*degrees),
                _ => None,
            })
            .collect();
        assert!(
            cones.len() == 1 && is_close(cones[0], 45.0, 1e-9),
            "{cones:?}"
        );
    }
}

#[test]
fn a_map_may_move_a_body_with_an_operator_but_not_stretch_or_mirror_it() {
    for (y, size, is_rigid) in [
        ("0.,0.,1.", "1.", true),
        ("0.,0.,1.", "$", true),
        ("0.,0.,1.", "2.", false),
        ("0.,0.,-1.", "1.", false),
    ] {
        let mut s = Sample::default();
        let b = s.bar("bar", 1.0, 2.0);
        let c = s.context();
        let home = s.frame([0.0; 3]);
        let shape = s.add(format!("SHAPE_REPRESENTATION('',({b},{home}),{c})"));
        let map = s.add(format!("REPRESENTATION_MAP({home},{shape})"));
        let at = s.point(50.0, 0.0, 0.0);
        // x stays, y goes up, so z goes to -y
        let [p, q, r] = ["1.,0.,0.", y, "0.,-1.,0."].map(|d| s.direction(d));
        let to = format!("CARTESIAN_TRANSFORMATION_OPERATOR_3D('',{p},{q},{at},{size},{r})");
        let to = s.add(to);
        let used = s.add(format!("MAPPED_ITEM('',{map},{to})"));
        s.part_as("SHAPE_REPRESENTATION", "Stack", &[used], c);
        let m = s.read();
        if is_rigid {
            let b = m.solids().unwrap()[0].bounds();
            assert!(is_close(b.low.x, 49.0, 0.01) && is_close(b.low.y, -2.0, 1e-9));
            assert!(is_close(b.high.y, 0.0, 1e-9));
        } else {
            assert_eq!(fault_of(&m, "bar"), StepFault::BadPlace);
        }
    }
}

#[test]
fn an_operator_without_its_first_two_axes_takes_those_of_the_format() {
    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    let home = s.frame([0.0; 3]);
    let shape = s.add(format!("SHAPE_REPRESENTATION('',({b},{home}),{c})"));
    let map = s.add(format!("REPRESENTATION_MAP({home},{shape})"));
    let at = s.point(50.0, 0.0, 0.0);
    let up = s.direction("1.,0.,0.");
    let to = format!("CARTESIAN_TRANSFORMATION_OPERATOR_3D('',$,$,{at},1.,{up})");
    let to = s.add(to);
    let used = s.add(format!("MAPPED_ITEM('',{map},{to})"));
    s.part_as("SHAPE_REPRESENTATION", "Stack", &[used], c);
    // the bar stood along z, and now lies along x
    let b = s.read().solids().unwrap()[0].bounds();
    assert!(is_close(b.low.x, 50.0, 1e-9) && is_close(b.high.x, 52.0, 1e-9));
    assert!(is_close(b.high.z, 1.0, 0.01));
}

/// Two bars, the second one 3 mm wide
fn one_and_two() -> Sample {
    let mut s = Sample::default();
    let (a, b) = (s.bar("one", 1.0, 2.0), s.bar("two", 3.0, 2.0));
    let c = s.context();
    s.part("One", &[a], c);
    s.part("Two", &[b], c);
    s
}

#[test]
fn a_shell_inside_of_itself_and_a_line_without_its_fields_are_damage_of_one_body() {
    let whole = one_and_two();
    let shell = whole.all("CLOSED_SHELL")[0];
    let line = whole.all("LINE")[0];
    for (at, new, kind) in [
        (
            shell,
            format!("ORIENTED_CLOSED_SHELL('',*,{shell},.T.)"),
            Cycle,
        ),
        (line, "LINE()".to_owned(), BadSyntax),
    ] {
        let mut s = whole.clone();
        s.set(at, new);
        let m = s.read();
        assert_eq!(m.bodies.len(), 2);
        assert_eq!(damage_of(&m, "One"), kind);
        assert_eq!(m.body("Two").unwrap().solid().unwrap().face_count(), 3);
    }
}

#[test]
fn a_hollow_in_an_oriented_shell_is_turned_inside_out() {
    let mut s = Sample::default();
    let outer = s.bar("outer", 5.0, 6.0);
    let inner = s.any_bar("inner", [1.0, 1.0], [2.0, 4.0], None);
    let shells = s.all("CLOSED_SHELL");
    let c = s.context();
    s.set(inner, "NOTHING()");
    let read = |sense| {
        let mut s = s.clone();
        let turned = s.add(format!(
            "ORIENTED_CLOSED_SHELL('',*,{},.{sense}.)",
            shells[1]
        ));
        s.set(
            outer,
            format!("BREP_WITH_VOIDS('',{},({turned}))", shells[0]),
        );
        s.part("Case", &[outer], c);
        s.read().bodies.remove(0).shape
    };
    let solid = read("F").unwrap().painted.solid().clone();
    assert_near(solid.volume_props().volume, 148.0 * PI, 0.2);
    assert_eq!(solid.shell_count(), 2);
    // as it stands, the inner shell has its material inside, like the outer one
    let kind = TrimmedErrorKind::Shape(InsideOut);
    assert_eq!(read("T").unwrap_err(), StepFault::Broken(kind.into()));
}

#[test]
fn damage_inside_of_one_body_leaves_the_others() {
    let s = one_and_two();
    let whole = s.text();
    let faces = s.all("ADVANCED_FACE");
    for (old, new, kind) in [
        ("3.0E0);", "-3.0E0);".to_owned(), BadNumber),
        (
            "(3.0E0,0.0E0,2.0E0)",
            "(3.0.0E0,0.0E0,2.0E0)".to_owned(),
            BadNumber,
        ),
        (
            &format!("CLOSED_SHELL('',({},", faces[3]),
            "CLOSED_SHELL('',(#99999,".into(),
            Missing,
        ),
    ] {
        let m = read(&changed(&whole, old, &new)).unwrap();
        assert_eq!(m.body("One").unwrap().solid().unwrap().face_count(), 3);
        assert_eq!(damage_of(&m, "Two"), kind, "{new}");
    }
}

#[test]
fn text_in_a_file_may_have_quotes_other_letters_and_comments() {
    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    s.part(r"Bob''s \X2\00D8\X0\ bar /* no comment */ (;", &[b], c);
    let m = read(&changed(&s.text(), "DATA;", "DATA; /* a comment; */")).unwrap();
    assert_eq!(m.bodies[0].name, "Bob's Ø bar /* no comment */ (;");
}

#[test]
fn a_sign_that_is_cut_off_does_not_run_into_the_next_field() {
    for (text, name) in [
        (r"M\S\|ller", "Müller"),
        (r"M\X\FCller", "Müller"),
        (r"\PA\M\S\|ller", "Müller"),
        // another part of ISO 8859, whose signs the reader does not know
        (r"M\PE\\S\|ller", "M\u{FFFD}ller"),
        // a quote is doubled in a text, also as the half of a sign
        (r"5\S\''", "5§"),
        (r"foo\S\", "foo"),
        (r"foo\X\", "foo"),
        (r"foo\X\A", "fooA"),
    ] {
        let mut s = Sample::default();
        let b = s.bar(text, 1.0, 2.0);
        let c = s.context();
        s.part(text, &[b], c);
        assert_eq!(s.read().bodies[0].name, name, "{text}");
    }
}

#[test]
fn a_name_without_end_is_cut() {
    let mut s = Sample::default();
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    s.part(&"Ø".repeat(100_000), &[b], c);
    let name = &s.read().bodies[0].name;
    assert_eq!(name.chars().count(), 201);
    assert!(name.starts_with("ØØ") && name.ends_with("Ø…"));
}

#[test]
fn parts_with_one_name_are_told_apart() {
    let mut s = Sample::default();
    let bodies = [2.0, 3.0, 4.0].map(|height| s.bar("bar", 1.0, height));
    let c = s.context();
    s.part("Bar 2", &bodies[..1], c);
    s.part("Bar", &bodies[1..2], c);
    s.part("Bar", &bodies[2..], c);
    let m = s.read();
    let names: Vec<&str> = m.bodies.iter().map(|b| &*b.name).collect();
    assert_eq!(names, ["Bar 2", "Bar", "Bar 3"]);
    assert!(is_close(
        m.body("Bar 3").unwrap().solid().unwrap().bounds().high.z,
        4.0,
        1e-9
    ));
}

#[test]
fn a_list_of_shapes_and_its_links_are_read_as_one_word_or_as_several() {
    // the part keeps its body in a list of its own, linked in three ways
    for link in [
        "SHAPE_REPRESENTATION_RELATIONSHIP('','',%,&)",
        "REPRESENTATION_RELATIONSHIP('','',%,&)",
        "(REPRESENTATION_RELATIONSHIP('','',%,&)SHAPE_REPRESENTATION_RELATIONSHIP())",
    ] {
        for list in [
            "ADVANCED_BREP_SHAPE_REPRESENTATION('',(@),!)",
            "(ADVANCED_BREP_SHAPE_REPRESENTATION()REPRESENTATION('',(@),!)SHAPE_REPRESENTATION())",
            "REPRESENTATION('',(@),!)",
        ] {
            let mut s = Sample::default();
            let b = s.bar("bar", 1.0, 2.0);
            let c = s.context();
            let (home, there) = (s.frame([0.0; 3]), s.frame([10.0, 0.0, 0.0]));
            let part = s.part_as("SHAPE_REPRESENTATION", "Bar", &[home], c);
            let own = list
                .replace('@', &b.to_string())
                .replace('!', &c.to_string());
            let own = s.add(own);
            let shapes = part.shapes.to_string();
            s.add(link.replace('%', &shapes).replace('&', &own.to_string()));
            let whole = s.part_as("SHAPE_REPRESENTATION", "All", &[there], c);
            s.used("one", whole, part, |s| {
                let way = format!("ITEM_DEFINED_TRANSFORMATION('','',{home},{there})");
                let way = s.add(way);
                s.add(format!(
                    "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION('','',{},{},{way})",
                    part.shapes, whole.shapes
                ))
            });
            let m = s.read();
            assert_eq!((m.bodies.len(), &*m.bodies[0].name), (1, "Bar"));
            assert_eq!(origins(&m, 0), [10.0]);
        }
    }
}

#[test]
fn a_place_that_leads_to_something_unknown_is_no_reason_to_leave_the_part_at_the_origin() {
    let text = two_bars(false).text();
    assert_eq!(read(&text).unwrap().bodies[0].places.len(), 2);
    let lost = changed(&text, "=SHAPE_REPRESENTATION('',", "=ODD_LIST('',");
    assert_eq!(read(&lost).unwrap_err().kind, Unsupported);
}

#[test]
fn each_place_counts_in_the_unit_of_its_own_list() {
    let mut s = Sample::default();
    let inch = s.add("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#2)");
    s.add(MILLI);
    let none = s.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
    let b = s.bar("bar", 1.0, 2.0);
    let unit = format!("(CONVERSION_BASED_UNIT('INCH',{inch})LENGTH_UNIT()NAMED_UNIT({none}))");
    let (c, mm) = (s.context_in(&unit), s.context());
    let own = s.add(format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',({b}),{c})"));
    let (home, there) = (s.frame([10.0, 0.0, 0.0]), s.frame([0.0; 3]));
    let part = s.part_as("SHAPE_REPRESENTATION", "Bar", &[home], mm);
    s.add(format!(
        "SHAPE_REPRESENTATION_RELATIONSHIP('','',{},{own})",
        part.shapes
    ));
    let whole = s.part_as("SHAPE_REPRESENTATION", "All", &[there], mm);
    s.used("one", whole, part, |s| {
        s.placed([part.shapes, whole.shapes], home, there)
    });
    let m = s.read();
    // the bar is 2 inches long, but 10 mm is no 10 inches
    let solid = only(&m);
    assert_eq!(m.bodies[0].places[0].point(ORIGIN).x, -10.0);
    assert!(is_close(solid.bounds().size().z, 50.8, 1e-9));
}

#[test]
fn a_list_without_a_unit_only_matters_to_its_own_bodies() {
    let mut s = Sample::default();
    let good = s.bar("good", 1.0, 2.0);
    let c = s.context();
    let bare = s.add("REPRESENTATION_CONTEXT('','')");
    let at = s.point(1.0, 2.0, 3.0);
    s.add(format!("SHAPE_REPRESENTATION('note',({at}),{bare})"));
    s.part("Good", &[good], c);
    assert_eq!(s.read().solids().unwrap().len(), 1);
    let odd = s.bar("odd", 3.0, 4.0);
    s.part("Odd", &[odd], bare);
    let all = s.read();
    assert_eq!((all.bodies.len(), &*all.bodies[0].name), (2, "Good"));
    assert_eq!(
        fault_of(&all, "Odd"),
        StepFault::Damaged(on_line(BadUnit, 7 + odd.0))
    );
    assert_eq!(all.body("Odd").unwrap().span, None);
}

#[test]
fn a_unit_of_something_else_than_length_is_no_length() {
    // an inch that counts in seconds, and one that counts in itself
    for (length, kind) in [
        (
            "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.SECOND.))",
            BadUnit,
        ),
        (
            "(CONVERSION_BASED_UNIT('INCH',#2)LENGTH_UNIT()NAMED_UNIT(#1))",
            BadUnit,
        ),
        ("(LENGTH_UNIT()NAMED_UNIT(*))", BadUnit),
    ] {
        let mut s = Sample::default();
        s.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
        s.add("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#3)");
        s.add("(NAMED_UNIT(*)SI_UNIT($,.SECOND.)TIME_UNIT())");
        let b = s.bar("bar", 1.0, 2.0);
        let c = s.context_in(length);
        s.part("Bar", &[b], c);
        assert_eq!(s.try_read().unwrap_err().kind, kind, "{length}");
    }
    let mut s = Sample::default();
    s.add("(CONVERSION_BASED_UNIT('INCH',#2)LENGTH_UNIT()NAMED_UNIT(#1))");
    s.add("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1)");
    let b = s.bar("bar", 1.0, 2.0);
    let c = s.context();
    let own = changed(s.get(c), &format!("(({},", Link(c.0 - 2)), "((#1,");
    s.set(c, own);
    s.part("Bar", &[b], c);
    assert_eq!(s.try_read().unwrap_err(), on_line(Cycle, 8));
}

#[test]
fn a_body_in_a_second_list_that_nobody_uses_is_there_once() {
    let mut s = two_bars(false);
    let body = s.all("MANIFOLD_SOLID_BREP")[0];
    let context = s.all("(GEOMETRIC_REPRESENTATION_CONTEXT")[0];
    s.add(format!("SHAPE_REPRESENTATION('x',({body}),{context})"));
    let m = s.read();
    assert_eq!((m.bodies.len(), &*m.bodies[0].name), (1, "Bar"));
    assert_eq!(origins(&m, 0), [10.0, 20.0]);
}

#[test]
fn a_body_in_no_list_is_there_all_the_same() {
    let mut s = Sample::default();
    s.bar("alone", 1.0, 2.0);
    let c = s.context_in("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.CENTI.,.METRE.))");
    let at = s.point(0.0, 0.0, 0.0);
    s.add(format!("SHAPE_REPRESENTATION('note',({at}),{c})"));
    let m = s.read();
    assert_eq!(m.bodies[0].name, "alone");
    assert!(is_close(only(&m).bounds().size().z, 20.0, 1e-9));
    // two lists that count in different units say nothing about it
    let mm = s.context();
    s.add(format!("SHAPE_REPRESENTATION('note',({at}),{mm})"));
    assert_eq!(damage_of(&s.read(), "alone"), BadUnit);
}

#[test]
fn closed_surfaces_inside_each_other_are_no_two_bodies() {
    let mut s = Sample::default();
    // the solids only stand on the same shells
    for body in [s.bar("outer", 5.0, 6.0), s.bar("inner", 1.0, 2.0)] {
        s.set(body, "NOTHING()");
    }
    let shells = s.all("CLOSED_SHELL");
    let c = s.context();
    let both = s.add(format!("SHELL_BASED_SURFACE_MODEL('',({}))", row(&shells)));
    s.part_as("MANIFOLD_SURFACE_SHAPE_REPRESENTATION", "Case", &[both], c);
    let m = s.read();
    assert_eq!(m.bodies.len(), 2);
    for body in &m.bodies {
        assert_eq!(body.shape.as_ref().unwrap_err(), &StepFault::Nested);
    }
    // one alone is a body
    s.set(
        both,
        format!("SHELL_BASED_SURFACE_MODEL('',({}))", shells[0]),
    );
    let volume = only(&s.read()).volume_props().volume;
    assert!(is_close(volume, 150.0 * PI, 1.0), "{volume}");
}

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};
const GREEN: Color = Color {
    red: 0,
    green: 255,
    blue: 0,
};

#[test]
fn a_body_has_its_own_color_or_that_of_most_of_its_faces() {
    let whole = one_bar(MILLI);
    let body = whole.all("MANIFOLD_SOLID_BREP")[0];
    let faces = whole.all("ADVANCED_FACE");
    let color = |styles: &[(Link, &str)]| {
        let mut s = whole.clone();
        for (item, color) in styles {
            let color = s.add(*color);
            let style = s.add(format!("PRESENTATION_STYLE_ASSIGNMENT(({color}))"));
            s.add(format!("STYLED_ITEM('',({style}),{item})"));
        }
        s.read().bodies[0].painted().unwrap().color()
    };
    let (red, green) = (
        "COLOUR_RGB('',1.,0.,0.)",
        "DRAUGHTING_PRE_DEFINED_COLOUR('green')",
    );
    assert_eq!(color(&[]), None);
    assert_eq!(color(&[(body, red), (faces[0], green)]), Some(RED));
    let mixed = [(faces[0], red), (faces[1], green), (faces[2], green)];
    assert_eq!(color(&mixed), Some(GREEN));
    assert_eq!(color(&mixed[..2]), Some(RED));
    // a color that nobody can read is no reason to lose the body
    for bad in [
        "COLOUR_RGB('',2.,0.,0.)",
        "COLOUR_RGB('')",
        "DRAUGHTING_PRE_DEFINED_COLOUR('x')",
    ] {
        assert_eq!(color(&[(body, bad)]), None, "{bad}");
    }
}

#[test]
fn styles_that_lead_to_each_other_many_times_over_cost_no_time() {
    let mut s = one_bar(MILLI);
    let body = s.all("MANIFOLD_SOLID_BREP")[0];
    // each of 12 levels leads to all 40 of the next one, and none has a color but the last
    let first = s.len() + 1;
    for level in 1..=12 {
        let next: Vec<Link> = (0..40).map(|i| Link(first + level * 40 + i)).collect();
        for _ in 0..40 {
            s.add(format!("PRESENTATION_STYLE_ASSIGNMENT(({}))", row(&next)));
        }
    }
    for i in 0..40 {
        s.add(if i < 39 {
            "NOTHING()"
        } else {
            "COLOUR_RGB('',1.,0.,0.)"
        });
    }
    s.add(format!("STYLED_ITEM('',({}),{body})", Link(first)));
    assert_eq!(s.read().bodies[0].painted().unwrap().color(), Some(RED));
}

#[test]
fn a_box_is_only_told_when_it_is_around_all_edges() {
    let whole = one_bar(MILLI).text();
    // a damaged roof and a damaged wall leave only the rim of the floor
    let lost = read(&changed(&whole, "ADVANCED_FACE('',(", "ADVANCED_FACE((")).unwrap();
    assert_eq!(damage_of(&lost, "Bar"), BadSyntax);
    assert_eq!(lost.bodies[0].span, None);
    // faces on unknown surfaces still have their edges
    let odd = changed(&whole, "PLANE('',", "ODD_SURFACE('',");
    let odd = read(&changed(&odd, "CYLINDRICAL_SURFACE(", "ODDER_SURFACE(")).unwrap();
    let kind = "odd surface, odder surface".into();
    assert_eq!(fault_of(&odd, "Bar"), StepFault::Surface { kind, faces: 3 });
    let span = odd.bodies[0].span.unwrap();
    assert!(span.size().z == 2.0 && is_close(span.high.x, 1.0, 1e-9));
}

#[test]
fn a_shell_that_a_thousand_bodies_share_is_not_made_a_thousand_times() {
    let mut s = one_bar(MILLI);
    let shell = s.all("CLOSED_SHELL")[0];
    for _ in 0..2_000 {
        s.add(format!("MANIFOLD_SOLID_BREP('',{shell})"));
    }
    let m = s.read();
    assert_eq!(m.bodies.len(), 2_001);
    assert!(m.bodies[0].shape.is_ok());
    assert_eq!(damage_of(&m, "body 2000"), ImportErrorKind::Repeated);
}

#[test]
fn a_finer_tolerance_gives_more_facets() {
    let text = one_bar(MILLI).text();
    let count = |t| {
        let m = read_step(text.as_bytes(), t).unwrap();
        only(&m).triangle_count()
    };
    assert!(count(Tolerance::new(0.0001, 1.0).unwrap()) > 2 * count(Tolerance::STANDARD));
}

#[test]
fn a_cone_has_a_radius_that_a_part_can_have() {
    let plug = |radius: &str, angle: &str| {
        let mut s = Sample::default();
        let side = format!("CONICAL_SURFACE('',#8,{radius},{angle})");
        let b = s.any_bar("plug", [5.0, 5.0], [0.0, 5.0], Some(&side));
        let c = s.context();
        s.part("Plug", &[b], c);
        s.read()
    };
    for radius in ["-1.", "2.E6", "1.E308"] {
        assert_eq!(
            damage_of(&plug(radius, "0.01"), "Plug"),
            BadNumber,
            "{radius}"
        );
    }
    // it may start at its tip, so nothing is wrong with a radius of zero
    let tip = fault_of(&plug("0.", "0.01"), "Plug");
    assert!(matches!(tip, StepFault::Apart { .. }), "{tip}");
    // one that is nearly a cylinder has its tip far away, and is right all the same
    let long = plug("5.", "1.E-8");
    let volume = only(&long).volume_props().volume;
    assert!(is_close(volume, 125.0 * PI, 0.2), "{volume}");
}

#[test]
fn an_angle_has_a_unit_that_is_a_number() {
    let unit = "(CONVERSION_BASED_UNIT('TURN',#1)NAMED_UNIT(*)PLANE_ANGLE_UNIT())";
    let read = |size: &str| {
        let mut s = Sample::default();
        s.add(format!(
            "PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE({size}),#2)"
        ));
        s.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
        let b = s.bar("bar", 1.0, 2.0);
        let c = s.context();
        let own = Link(c.0 - 1);
        s.set(own, unit);
        s.part("Bar", &[b], c);
        s.try_read()
    };
    assert_eq!(read("6.283185307179586").unwrap().bodies.len(), 1);
    for size in ["1.E308", "1.E20", "0.", "-1."] {
        assert_eq!(read(size).unwrap_err().kind, BadUnit, "{size}");
    }
}

#[test]
fn a_file_has_a_limit_on_the_words_that_it_makes_up() {
    let most = 100_000;
    let mut s = one_bar(MILLI);
    for i in 0..most {
        s.add(format!("MADE_UP_{i}()"));
    }
    assert_eq!(s.try_read().unwrap_err().kind, TooMany { most });
}

#[test]
fn a_direction_too_long_for_its_length_is_refused_and_not_left_out() {
    let whole = two_bars(false);
    let way = whole.all("DIRECTION")[0];
    let mut s = whole.clone();
    for (along, is_read) in [("0.,0.,1.E100", true), ("0.,0.,1.E200", false)] {
        s.set(way, format!("DIRECTION('',({along}))"));
        assert_eq!(s.read().solids().is_ok(), is_read, "{along}");
    }
    // the same as the side of a place, where the format has another one for a side that is missing
    let placed = |side: &str| {
        let mut s = Sample::default();
        let b = s.bar("bar", 1.0, 2.0);
        let c = s.context();
        let home = s.frame([0.0; 3]);
        let shape = s.add(format!("SHAPE_REPRESENTATION('',({b},{home}),{c})"));
        let map = s.add(format!("REPRESENTATION_MAP({home},{shape})"));
        let to = s.turned_frame([0.0; 3], "0.,0.,1.", side);
        let used = s.add(format!("MAPPED_ITEM('',{map},{to})"));
        s.part_as("SHAPE_REPRESENTATION", "Stack", &[used], c);
        s.try_read()
            .map(|m| m.bodies[0].places[0].map().x.y.round())
    };
    assert_eq!(placed("0.,7.,0.").unwrap(), 1.0);
    assert_eq!(placed("0.,1.E200,0.").unwrap_err().kind, BadNumber);
}

#[test]
fn a_body_that_is_only_a_surface_has_its_color_too() {
    let (red, green) = ("1.,0.,0.", "0.,1.,0.");
    let color = |is_model: bool, styles: &[(&str, &str)]| {
        let mut s = Sample::default();
        let bar = s.bar("bar", 1.0, 2.0);
        let c = s.context();
        let shell = s.all("CLOSED_SHELL")[0];
        if is_model {
            s.set(bar, format!("SHELL_BASED_SURFACE_MODEL('',({shell}))"));
        } else {
            // the solid stands on its shell by way of another record
            let turned = s.add(format!("ORIENTED_CLOSED_SHELL('',*,{shell},.T.)"));
            s.set(bar, format!("MANIFOLD_SOLID_BREP('bar',{turned})"));
        }
        s.part("Bar", &[bar], c);
        for (word, share) in styles {
            for item in s.all(word) {
                let color = s.add(format!("COLOUR_RGB('',{share})"));
                let style = s.add(format!("PRESENTATION_STYLE_ASSIGNMENT(({color}))"));
                s.add(format!("STYLED_ITEM('',({style}),{item})"));
            }
        }
        s.read().bodies[0].painted().unwrap().color()
    };
    let (model, shell, face) = ("SHELL_BASED_SURFACE_MODEL", "CLOSED_SHELL", "ADVANCED_FACE");
    assert_eq!(color(true, &[]), None);
    for word in [model, shell, face] {
        assert_eq!(color(true, &[(word, red)]), Some(RED), "{word}");
    }
    assert_eq!(color(true, &[(model, red), (face, green)]), Some(RED));
    assert_eq!(color(true, &[(model, red), (shell, green)]), Some(GREEN));
    assert_eq!(color(false, &[(face, red)]), Some(RED));
    assert_eq!(color(false, &[(shell, red)]), Some(RED));
}
