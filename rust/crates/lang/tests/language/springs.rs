//! Springs that are pushed, pulled or turned

use bloodcad::{
    CompressionSpring, ExtensionSpring, Hand, SpringEnds, SpringHook, SpringRise, SpringShape,
    SpringWire, TorsionSpring, mm,
};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit};
use crate::model::printed;

#[test]
fn a_spring_is_pushed_together() {
    let round = SpringWire::Round(mm(2.0));
    let usual = CompressionSpring::new(round, mm(16.0), 5.0, SpringRise::Length(mm(40.0)));
    let flat = SpringWire::Flat {
        width: mm(3.0),
        height: mm(2.0),
    };
    let springs = [
        (
            "wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Length(40mm)",
            usual,
        ),
        (
            "wire: .Strip(width: 3mm, height: 2mm), coil: 16mm, turns: 3.5, rise: .Pitch(5mm), ends: .Open, hand: .Left",
            CompressionSpring {
                wire: flat,
                turns: 3.5,
                rise: SpringRise::Pitch(mm(5.0)),
                ends: SpringEnds::Open,
                hand: Hand::Left,
                ..usual
            },
        ),
        (
            "wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Length(40mm), shape: .Cone(10mm), ends: .Closed",
            CompressionSpring {
                shape: SpringShape::Cone { top: mm(10.0) },
                ends: SpringEnds::Closed,
                ..usual
            },
        ),
        (
            "wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Length(40mm), shape: .Barrel(20mm), ends: .OpenGround",
            CompressionSpring {
                shape: SpringShape::Barrel { middle: mm(20.0) },
                ends: SpringEnds::OpenGround,
                ..usual
            },
        ),
        (
            "wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Length(40mm), shape: .Even, ends: .ClosedGround, hand: .Right",
            usual,
        ),
    ];
    for (written, sizes) in springs {
        assert_same(
            &format!("let made = compression_spring({written})?.solid"),
            &sizes.wind().unwrap().solid().unwrap(),
        );
    }
    let short = "compression_spring(wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Length(12mm))";
    assert_caught("", short, "CoilsTouch");
    let none = "compression_spring(wire: .Round(0mm), coil: 16mm, turns: 5, rise: .Length(40mm))";
    assert_caught("", none, "BadSize");
}

#[test]
fn a_spring_is_pulled_apart() {
    let usual = ExtensionSpring::new(mm(2.0), mm(14.0), 6.0);
    let hook = SpringHook {
        across: Some(mm(10.0)),
        opening: mm(4.0),
    };
    let springs = [
        ("", usual),
        (
            ", upper: .Loop",
            ExtensionSpring {
                upper: Some(SpringHook::default()),
                ..usual
            },
        ),
        (
            ", gap: 0.6mm, lower: .Off, upper: .Loop(across: 10mm, opening: 4mm), hand: .Left",
            ExtensionSpring {
                gap: mm(0.6),
                lower: None,
                upper: Some(hook),
                hand: Hand::Left,
                ..usual
            },
        ),
    ];
    for (written, sizes) in springs {
        assert_same(
            &format!(
                "let made = extension_spring(wire: 2mm, coil: 14mm, turns: 6{written})?.solid"
            ),
            &sizes.wind().unwrap().solid().unwrap(),
        );
    }
    let touching = "extension_spring(wire: 2mm, coil: 14mm, turns: 6, gap: 0mm)";
    assert_caught("", touching, "BadSize");
}

#[test]
fn a_spring_is_wound_up_by_its_legs() {
    let flat = SpringWire::Flat {
        width: mm(3.0),
        height: mm(2.0),
    };
    let usual = TorsionSpring::new(flat, mm(20.0), 4.25, mm(15.0));
    let call = "torsion_spring(wire: .Strip(width: 3mm, height: 2mm), coil: 20mm, turns: 4.25";
    assert_same(
        &format!("let made = {call}, lower_leg: 15mm, upper_leg: 15mm)?.solid"),
        &usual.wind().unwrap().solid().unwrap(),
    );
    let other = TorsionSpring {
        lower_leg: mm(0.0),
        gap: mm(1.0),
        hand: Hand::Left,
        ..usual
    };
    assert_same(
        &format!(
            "let made = {call}, lower_leg: 0mm, upper_leg: 15mm, gap: 1mm, hand: .Left)?.solid"
        ),
        &other.wind().unwrap().solid().unwrap(),
    );
    let short = format!("{call}, lower_leg: -1mm, upper_leg: 15mm)");
    assert_caught("", &short, "BadSize");
}

#[test]
fn a_spring_tells_its_lengths() {
    let found = printed(
        "let spring = extension_spring(wire: 2mm, coil: 14mm, turns: 6)?
let shorter = spring.free_length - spring.solid_length
let _shorter = dbg((shorter - 2.4mm).abs() < 0.000001mm)
let _pitch = dbg(spring.pitch == extension_spring(wire: 2mm, coil: 14mm, turns: 6)?.pitch && spring.pitch > 2.4mm)
let _path = dbg(spring.path.length() > 260mm)",
    );
    let is_true = |own: &String| own.ends_with("= true");
    assert!(found.len() == 3 && found.iter().all(is_true), "{found:?}");
}

#[test]
fn a_wrong_unit_does_not_run() {
    for call in [
        "compression_spring(wire: .Round(2deg), coil: 16mm, turns: 5, rise: .Length(40mm))",
        "compression_spring(wire: .Round(2mm), coil: 16mm, turns: 5mm, rise: .Length(40mm))",
        "compression_spring(wire: .Round(2mm), coil: 16mm, turns: 5, rise: .Pitch(40deg))",
        "extension_spring(wire: 2mm, coil: 14deg, turns: 6)",
        "extension_spring(wire: 2mm, coil: 14mm, turns: 6, upper: .Loop(opening: 4deg))",
        "torsion_spring(wire: .Round(2mm), coil: 16mm, turns: 5, lower_leg: 15deg, upper_leg: 15mm)",
    ] {
        assert_wrong_unit(&format!("let _made = {call}?"));
    }
}

#[test]
fn the_lists_show_every_spring() {
    for (name, words) in [
        (
            "compression_spring",
            ["rise: SpringRise", "ends: Option<SpringEnds>"],
        ),
        (
            "extension_spring",
            ["lower: Option<SpringHook>", "Result<Spring>"],
        ),
        ("torsion_spring", ["lower_leg: Length", "wire: SpringWire"]),
        ("Spring", ["Spring.free_length", "Length"]),
        (
            "SpringHook",
            ["SpringHook.Loop(", "opening: Option<Length>"],
        ),
        ("SpringShape", ["SpringShape.Barrel(", "middle: Length"]),
    ] {
        assert_listed(name, &words);
    }
    let meaning = bloodcad_lang::explain("coils_touch").expect("the SDK has this code");
    assert!(meaning.text.len() > 20, "{}", meaning.text);
}
