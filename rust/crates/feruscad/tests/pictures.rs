//! Pictures of a design: which there are, what they show, and what they say is wrong

use std::fs;
use std::time::Duration;

use feruscad::{
    Body, Budget, Color, Design, Direction, Exceptions, FaultCode, Filament, LookOptions, Looked,
    Move, Name, Part, Pictures, Plane, Printer, Side, Solid, Verified, degrees, mm,
};
use png::{ColorType, Decoder};
use tempfile::TempDir;

/// The axes and the edges of a cut have some pixels of any color
const FEW: usize = 1000;

/// A block with the lowest corner of its box at a place
fn block(size: [f64; 3], corner: [f64; 3]) -> Solid {
    let [x, y, z] = [0, 1, 2].map(|i| mm(corner[i] + size[i] / 2.0));
    Solid::block(mm(size[0]), mm(size[1]), mm(size[2]), (x, y, z)).unwrap()
}

fn cube(name: &str, size: f64, x: f64) -> Part {
    Part::new(name, &block([size; 3], [x, 0.0, 0.0])).unwrap()
}

/// Cubes of 10 mm in a row
fn row(count: usize) -> Vec<Part> {
    (0..count)
        .map(|i| cube(&format!("block-{i}"), 10.0, 20.0 * i as f64))
        .collect()
}

/// Goes on without everything that does not hold, as a picture shows that too
fn verified(parts: Vec<Part>) -> Verified {
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    let open = match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => return verified,
        Err(refused) => refused.report.open().map(|a| a.id()).collect::<Vec<_>>(),
    };
    design.verify(&Exceptions::named(open)).unwrap()
}

fn drawn(parts: Vec<Part>) -> Pictures {
    verified(parts).pictures().unwrap()
}

/// The colors of a picture, as another reader of PNG files finds them
struct Seen {
    width: usize,
    height: usize,
    pixels: Vec<[f64; 3]>,
}

impl Seen {
    fn of(all: &Pictures, name: &str) -> Self {
        let path = format!("pictures/{name}.png");
        let file = all.files.iter().find(|f| f.path() == path);
        Self::of_png(file.unwrap().bytes())
    }

    fn of_png(file: &[u8]) -> Self {
        let mut reader = Decoder::new(std::io::Cursor::new(file))
            .read_info()
            .unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut bytes).unwrap();
        assert_eq!(info.color_type, ColorType::Rgb);
        Self {
            width: info.width as usize,
            height: info.height as usize,
            pixels: bytes
                .as_chunks()
                .0
                .iter()
                .map(|c| c.map(f64::from))
                .collect(),
        }
    }

    fn count(&self, looks: impl Fn([f64; 3]) -> bool) -> usize {
        self.pixels.iter().filter(|c| looks(**c)).count()
    }

    fn green(&self) -> usize {
        self.count(|[r, g, b]| g > 90.0 && r < 0.4 * g && b < 0.4 * g)
    }

    fn blue(&self) -> usize {
        self.count(|[r, g, b]| b > 90.0 && r < 0.4 * b && g < 0.4 * b)
    }

    /// The orange of faces that hang over
    fn orange(&self) -> usize {
        self.count(|[r, g, b]| r > 120.0 && f64::abs(g / r - 0.57) < 0.06 && b < 0.3 * r)
    }
}

fn paths(all: &Pictures) -> Vec<&str> {
    all.files.iter().map(|f| f.path()).collect()
}

#[test]
fn a_design_has_a_picture_of_all_of_each_plate_and_of_each_part() {
    let two = |size| vec![cube("one", size, 0.0), cube("two", 10.0, 40.0)];
    let first = drawn(two(10.0));
    let names = ["assembled", "plate-1", "parts/one", "parts/two", "overview"];
    assert_eq!(paths(&first), names.map(|n| format!("pictures/{n}.png")));
    assert_eq!(first.notes, [""; 0]);
    for name in names {
        let seen = Seen::of(&first, name);
        assert!(seen.width == 1500 && seen.height > 300, "{name}");
    }

    // another size of one part changes all pictures but that of the other part
    let second = drawn(two(20.0));
    for (a, b) in first.files.iter().zip(&second.files) {
        let is_same = a.path() == "pictures/parts/two.png";
        assert_eq!(a.bytes() == b.bytes(), is_same, "{}", a.path());
    }

    let mut plates = two(10.0);
    plates[1] = plates[1].clone().with_plate(2).unwrap();
    let plates = drawn(plates);
    assert_eq!(
        paths(&plates)[1..3],
        ["pictures/plate-1.png", "pictures/plate-2.png"]
    );
}

#[test]
fn the_overview_of_one_part_is_its_own_picture() {
    let one = drawn(row(1));
    let [.., own, overview] = &one.files[..] else {
        panic!("no pictures");
    };
    assert_eq!(own.path(), "pictures/parts/block-0.png");
    assert_eq!(overview.path(), "pictures/overview.png");
    assert!(own.bytes() == overview.bytes());
}

#[test]
fn the_overview_of_many_parts_is_smaller_and_names_what_it_leaves_out() {
    let five = drawn(row(5));
    let seen = Seen::of(&five, "overview");
    assert_eq!(seen.width, 1800);
    assert!((1500..4000).contains(&seen.height));
    assert_eq!(five.notes, [""; 0]);

    let many = drawn(row(13));
    let said = "pictures/overview.png: it has only the first 12 of 13 parts. The others are in \
                pictures/parts";
    assert_eq!(many.notes, [said]);
    let parts = paths(&many);
    let parts = parts.iter().filter(|p| p.starts_with("pictures/parts/"));
    assert_eq!(parts.count(), 13);
}

#[test]
fn parts_in_the_same_place_are_named_and_still_drawn() {
    let pinned = |gap: f64| {
        let wide = 10.0 + 2.0 * gap;
        let hole = block([wide, wide, 30.0], [10.0 - gap, 10.0 - gap, -5.0]);
        let around = block([30.0, 30.0, 20.0], [0.0; 3]).cut(&hole).unwrap();
        let pin = block([10.0, 10.0, 20.0], [10.0, 10.0, 0.0]);
        vec![
            Part::new("block", &around).unwrap(),
            Part::new("pin", &pin).unwrap(),
        ]
    };
    assert_eq!(drawn(pinned(0.2)).notes, [""; 0]);

    // 10.0² - 9.8² across and 20 mm high
    let base = TempDir::new().unwrap();
    let made = verified(pinned(-0.1)).export(base.path()).unwrap();
    let said = "pictures/assembled.png: collision 1: block and pin share about ";
    let note = made.notes[0].strip_prefix(said).unwrap();
    let volume: f64 = note.split(' ').next().unwrap().parse().unwrap();
    assert!((60.0..100.0).contains(&volume), "{note}");
    assert!(base.path().join("pictures/assembled.png").exists());
}

#[test]
fn overhangs_have_a_color_where_the_part_prints_and_not_where_it_goes() {
    let foot = block([10.0, 10.0, 10.0], [10.0, 10.0, 0.0]);
    let table = foot
        .join(&block([30.0, 30.0, 4.0], [0.0, 0.0, 10.0]))
        .unwrap();
    let table = Part::new("table", &table).unwrap();
    let turned = Move::turn(degrees(180.0), Direction::X);
    let turned = table.clone().with_print(turned).unwrap();

    let hanging = drawn(vec![table]);
    assert!(Seen::of(&hanging, "parts/table").orange() > 5000);
    assert!(Seen::of(&hanging, "plate-1").orange() > 100);
    assert!(Seen::of(&hanging, "assembled").orange() < FEW);
    assert!(Seen::of(&drawn(vec![turned]), "parts/table").orange() < FEW);
}

#[test]
fn parts_have_the_colors_of_their_filaments() {
    let ink =
        |slot, name, [r, g, b]: [u8; 3]| Filament::new(slot, name, Color::rgb(r, g, b)).unwrap();
    let green = ink(1, "green", [0, 180, 0]);
    let blue = ink(2, "blue", [0, 0, 200]);
    let (low, high) = (
        block([20.0, 20.0, 5.0], [0.0; 3]),
        block([20.0, 20.0, 5.0], [0.0, 0.0, 5.0]),
    );
    let of = |bodies| Part::of_bodies("sign", bodies).unwrap();
    let two = |filament| {
        of(vec![
            Body::new("low", &low, &blue).unwrap(),
            Body::new("high", &high, filament).unwrap(),
        ])
    };

    // both colors show, each on its own body
    let sign = drawn(vec![two(&green), cube("plain", 10.0, 40.0)]);
    let seen = Seen::of(&sign, "parts/sign");
    assert!(seen.green() > 10_000 && seen.blue() > 5000);
    // nobody chose a filament for the cube, and the slicer takes the one in slot 1
    let plain = Seen::of(&sign, "parts/plain");
    assert!(plain.green() > 10_000 && plain.blue() < FEW);

    // so it is without any filament, for a part of one body and of two
    let uncolored = |name, solid| Part::new(name, solid).unwrap().bodies().remove(0);
    let sign = of(vec![uncolored("low", &low), uncolored("high", &high)]);
    let sign = drawn(vec![sign, cube("plain", 10.0, 40.0)]);
    for name in ["parts/sign", "parts/plain"] {
        let seen = Seen::of(&sign, name);
        assert!(
            seen.count(|[r, _, b]| b > 90.0 && r < 0.8 * b) > 10_000,
            "{name}"
        );
    }

    // without anything in slot 1 it keeps the color of a picture
    let third = ink(3, "green", [0, 180, 0]);
    let sign = drawn(vec![two(&third), cube("plain", 10.0, 40.0)]);
    let plain = Seen::of(&sign, "parts/plain");
    assert!(plain.green() < FEW && plain.blue() < FEW);
}

#[test]
fn a_spent_budget_stops_the_drawing() {
    let made = verified(row(2));
    let spent = Budget::new().time(Duration::ZERO).run(|| made.pictures());
    assert_eq!(spent.unwrap_err().code, FaultCode::OverBudget);
    assert_eq!(made.pictures().unwrap().files.len(), 5);
}

#[test]
fn no_picture_stands_in_the_way_of_the_files_for_the_printer() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let sized = |size| verified(vec![cube("one", size, 0.0), cube("two", 10.0, 40.0)]);
    let read = |path: &str| fs::read(out.join(path)).unwrap();
    sized(10.0).export(out).unwrap();
    let before = read("design.3mf");

    // somebody drew an arrow into one of them
    let mine = "pictures/overview.png";
    fs::write(out.join(mine), "mine").unwrap();
    let made = sized(20.0).export(out).unwrap();
    assert_eq!(read(mine), b"mine");
    assert!(read("design.3mf") != before);
    assert!(made.saved.written.contains(&"pictures/plate-1.png".into()));
    assert_eq!(made.saved.leftover, [""; 0]);
    assert_eq!(made.saved.skipped[0].path, mine);
    assert!(!made.files.contains(&out.join(mine)));
    let said = "pictures/overview.png: it was not written, as the one that is there is not as an \
                export left it, so it stays and may show something else";
    assert_eq!(made.notes, [said]);

    // something else has the name of their folder
    let other = TempDir::new().unwrap();
    let out = other.path();
    fs::write(out.join("pictures"), "a list").unwrap();
    let made = sized(20.0).export(out).unwrap();
    assert_eq!(made.notes.len(), 5);
    assert_eq!(fs::read(out.join("pictures")).unwrap(), b"a list");
    let files = sized(20.0).files().unwrap();
    let needed: Vec<_> = files.iter().filter(|f| !f.is_spare()).collect();
    // pictures/ was blocked, while viewer.html at the export root still wrote cleanly
    assert_eq!(made.files.len(), needed.len() + 1);
    assert!(made.files.contains(&out.join("viewer.html")));
    for f in needed {
        assert!(
            fs::read(out.join(f.path())).unwrap() == f.bytes(),
            "{}",
            f.path()
        );
    }
}

fn looked(design: &Design, options: LookOptions) -> Looked {
    design.look(&options).unwrap()
}

fn seen(looked: &Looked) -> Seen {
    let seen = Seen::of_png(&looked.png);
    assert_eq!((seen.width, seen.height), (looked.width, looked.height));
    seen
}

/// The yellow of a cut face, as it has no shade
fn is_cut_face([red, green, blue]: [f64; 3]) -> bool {
    red > 200.0 && green > 170.0 && blue < 130.0
}

#[test]
fn a_look_needs_no_check_and_shows_one_side() {
    // two parts in the same place, which every check refuses
    let parts = vec![cube("low", 10.0, 0.0), cube("high", 10.0, 5.0)];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    assert!(design.clone().verify(&Exceptions::none()).is_err());

    let sheet = looked(&design, LookOptions::default());
    assert_eq!(sheet.views.len(), 6);
    assert_eq!(sheet.views[0], "top, from +z");
    assert!(sheet.notes[0].starts_with("collision 1: low and high share"));
    let front = LookOptions {
        side: Some(Side::Front),
        ..LookOptions::default()
    };
    let one = looked(&design, front.clone());
    assert_eq!(one.views, ["front, from -y"]);
    assert_eq!(one, looked(&design, front.clone()));
    assert_eq!(seen(&one).count(is_cut_face), 0);

    // apart, they are no longer in the same place
    let apart = LookOptions {
        explode: 0.5,
        ..front
    };
    let apart = looked(&design, apart);
    assert!(apart.notes.is_empty());
    assert_ne!(apart.png, one.png);
}

#[test]
fn a_look_opens_parts_at_a_cut_and_leaves_others_out() {
    let design = Design::new(&Printer::unmeasured(), row(3), vec![], vec![]).unwrap();
    let level = |z: f64| Some(Plane::level(mm(z)).unwrap());
    let top = LookOptions {
        side: Some(Side::Top),
        cut: level(4.0),
        ..LookOptions::default()
    };
    let all = looked(&design, top.clone());
    assert_eq!(all.views, ["cut, at z = 4"]);
    let two = LookOptions {
        hide: vec!["block-1".into()],
        ..top.clone()
    };
    let two = looked(&design, two);
    assert_eq!(
        two.parts,
        ["block-0", "block-2"].map(|n| Name::new(n).unwrap())
    );
    assert_eq!(two.hidden, [Name::new("block-1").unwrap()]);
    // both pictures have the same scale, as the outer blocks are where they were
    let [all, two] = [all, two].map(|own| seen(&own).count(is_cut_face) as f64);
    assert!((two / all - 2.0 / 3.0).abs() < 0.05, "{two} of {all}");

    let refused = |options: LookOptions| {
        let fault = design.look(&options).unwrap_err();
        (fault.code, fault.hints.join(" "))
    };
    let (code, hint) = refused(LookOptions {
        cut: level(40.0),
        ..top.clone()
    });
    assert_eq!(code, FaultCode::OutOfRange);
    assert!(hint.contains("block-0 from z = 0 to 10"), "{hint}");
    let hide = |names: &[&str]| LookOptions {
        hide: names.iter().map(ToString::to_string).collect(),
        ..LookOptions::default()
    };
    let (code, hint) = refused(hide(&["block"]));
    assert_eq!(code, FaultCode::UnknownPart);
    assert!(hint.contains("block-0, block-1, block-2"), "{hint}");
    let (code, _) = refused(hide(&["block-0", "block-1", "block-2"]));
    assert_eq!(code, FaultCode::BadOptions);
    for explode in [-0.1, 1.1, f64::NAN] {
        let (code, _) = refused(LookOptions {
            explode,
            ..LookOptions::default()
        });
        assert_eq!(code, FaultCode::OutOfRange);
    }
}
