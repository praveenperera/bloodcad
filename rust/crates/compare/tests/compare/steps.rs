//! STEP files: what is read from them, and differences between two

use std::collections::BTreeMap;

use bloodcad_check::Point;
use bloodcad_compare::{Asked, Limit, Sameness, StepError, StepModel, What, compare};

use crate::made::{close, folder, wrong};

/// A box of 10 x 20 x 30 mm called `peg`, with one red face, put into an assembly twice
fn file() -> String {
    let mut out = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('it''s /* no remark */ a box'),'2;1');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n
#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.)); /* a remark; #9=X(); */
#2=PRODUCT('peg','peg','',(#3));\n#3=PRODUCT_CONTEXT('',$,'mechanical');
#4=PRODUCT_DEFINITION_FORMATION('','',#2);\n#5=PRODUCT_DEFINITION('design','',#4,$);\n#6=PRODUCT_DEFINITION_SHAPE('','',#5);
#7=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#40),#1);\n#8=SHAPE_DEFINITION_REPRESENTATION(#6,#7);
#10=NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','','',#5,#5,$);\n#11=NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#5,#5,$);
#20=COLOUR_RGB('',1.,0.,0.);\n#21=FILL_AREA_STYLE_COLOUR('',#20);\n#22=PRESENTATION_STYLE_ASSIGNMENT((#21));\n#23=STYLED_ITEM('color',(#22),#60);\n",
    );
    let corner = |i: usize| [i & 1, i >> 1 & 1, i >> 2 & 1];
    for i in 0..8 {
        let [x, y, z] = corner(i);
        out += &format!(
            "#{}=CARTESIAN_POINT('',({}.,{}.E+1,{}.));\n",
            30 + i,
            10 * x,
            2 * y,
            30 * z
        );
    }
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    for (i, f) in faces.iter().enumerate() {
        let f = f.map(|c| format!("#{}", 30 + c)).join(",");
        out += &format!(
            "#{}=FACE_SURFACE('',(#{}),#{},.T.);\n",
            60 + i,
            70 + i,
            80 + i
        );
        out += &format!(
            "#{}=FACE_OUTER_BOUND('',#{},.T.);\n#{}=PLANE('',#30);\n#{}=POLY_LOOP('',({f}));\n",
            70 + i,
            90 + i,
            80 + i,
            90 + i
        );
    }
    out + "#40=FACETED_BREP('own',#41);\n#41=CLOSED_SHELL('',(#60,#61,#62,#63,#64,#65));\nENDSEC;\nEND-ISO-10303-21;\n"
}

fn read(text: &str) -> Result<StepModel, StepError> {
    StepModel::read(text.as_bytes())
}

#[test]
fn a_file_tells_its_solids_faces_names_and_colors() {
    let model = read(&file()).expect("the file is sound");
    assert_eq!(
        (model.products.as_slice(), model.placed),
        (["peg".to_owned()].as_slice(), 2)
    );
    assert_eq!(model.length_unit, ".MILLI. .METRE.");
    let [peg] = model.solids.as_slice() else {
        panic!("{:?}", model.solids)
    };
    assert_eq!((peg.name.as_str(), peg.hollows), ("peg", 0));
    assert_eq!(peg.faces, BTreeMap::from([("PLANE".to_owned(), 6)]));
    assert_eq!(peg.colors, BTreeMap::from([("#FF0000".to_owned(), 1)]));
    let corners = peg.corners.expect("it has corners");
    assert_eq!(
        (corners.low, corners.high),
        (Point::ORIGIN, Point::new(10.0, 20.0, 30.0))
    );
    // a color of the whole solid is that of every face
    let all = read(&file().replace("(#22),#60)", "(#22),#40)")).expect("the file is sound");
    assert_eq!(
        all.solids[0].colors,
        BTreeMap::from([("#FF0000".to_owned(), 6)])
    );
}

#[test]
fn a_broken_file_says_what_is_wrong() {
    let text = file();
    let case = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        read(&text.replacen(from, to, 1)).expect_err("it is broken")
    };
    assert_eq!(read("solid box"), Err(StepError::NoStep));
    assert_eq!(
        case("#41=CLOSED", "#99=CLOSED"),
        StepError::Lost { from: 40, to: 41 }
    );
    assert_eq!(case("#21=FILL", "#20=FILL"), StepError::Twice(20));
    assert_eq!(
        case("#40=FACETED_BREP", "#40=SOLID_MODEL"),
        StepError::NoSolid
    );
    assert_eq!(case("(#60,#61,#62,#63,#64,#65)", "()"), StepError::Odd(40));
    assert_eq!(case("'own',#41", "'own'"), StepError::Odd(40));
    assert_eq!(
        case("HEADER;", "HEADER"),
        StepError::Broken {
            line: 3,
            why: "a ; is missing"
        }
    );
    assert_eq!(
        case(".MILLI.", "1.2.3"),
        StepError::Broken {
            line: 8,
            why: "this is no number"
        }
    );
    let deep = format!(
        "#200=X({}{});\nENDSEC;\nEND",
        "(".repeat(100_000),
        ")".repeat(100_000)
    );
    assert!(matches!(
        case("ENDSEC;\nEND", &deep),
        StepError::Broken {
            why: "lists nest too deep",
            ..
        }
    ));
    // an end that is not there is no end
    assert!(matches!(
        read(&text[..text.len() - 20]),
        Err(StepError::Broken { .. })
    ));
    // entries that name each other in a circle end
    let circle = text.replacen("#80=PLANE('',#30)", "#80=PLANE('',#60)", 1);
    assert_eq!(
        read(&circle).map(|m| m.solids[0].faces.clone()),
        Ok(BTreeMap::from([("PLANE".to_owned(), 6)]))
    );
}

#[test]
fn garbled_files_do_no_harm() {
    let text = file().into_bytes();
    let (mut read, mut refused) = (0, 0);
    let mut state = 1_u64;
    let mut roll = |sides: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % sides
    };
    for _ in 0..20_000 {
        let mut own = text.clone();
        for _ in 0..=roll(3) {
            let at = roll(own.len());
            match roll(3) {
                0 => own[at] = b"#(),;='.$*09AZ/ "[roll(16)],
                1 => drop(own.remove(at)),
                _ => own.truncate(own.len() - roll(9)),
            }
        }
        match StepModel::read(&own) {
            Ok(_) => read += 1,
            Err(_) => refused += 1,
        }
    }
    assert!(
        read > 1000 && refused > 1000,
        "{read} read, {refused} refused"
    );
}

#[test]
fn every_difference_between_two_files_is_found() {
    let text = file();
    let one = folder(&[("kit.step", &text)]);
    let with = |from: &str, to: &str, asked: &Asked| {
        assert!(text.contains(from), "{from}");
        let two = folder(&[("kit.step", text.replace(from, to))]);
        let c = compare(
            one.path(),
            two.path(),
            asked,
            &bloodcad_check::Limits::USUAL,
        );
        wrong(&c.expect("both can be read"))
    };
    assert_eq!(with("peg", "peg", &close()), []);
    let cases = [
        ("'peg'", "'pin'", vec![What::There]),
        (
            "#61=FACE_SURFACE('',(#71),#81",
            "#61=FACE_SURFACE('',(#71),#80",
            vec![],
        ),
        ("#81=PLANE", "#81=CYLINDRICAL_SURFACE", vec![What::Faces]),
        (
            "#41=CLOSED_SHELL('',(#60,",
            "#41=CLOSED_SHELL('',(",
            vec![What::Faces, What::Colors],
        ),
        ("'',1.,0.,0.", "'',0.,0.,1.", vec![What::Colors]),
        (".MILLI.", ".CENTI.", vec![What::LengthUnit]),
        ("(10.,2.E+1,30.)", "(10.,2.E+1,30.01)", vec![What::Bounds]),
        (
            "#11=NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','','',#5,#5,$);",
            "",
            vec![What::There],
        ),
        (
            "#40=FACETED_BREP('own',#41)",
            "#40=BREP_WITH_VOIDS('own',#41,(#41))",
            vec![What::Hollows],
        ),
    ];
    for (from, to, want) in cases {
        assert_eq!(with(from, to, &close()), want, "{from} -> {to}");
        let any = Asked {
            faces: Sameness::Any,
            bounds: Limit::Any,
            ..close()
        };
        assert_eq!(with(from, to, &any), [], "{from} -> {to}");
    }
}
