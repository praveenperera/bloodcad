//! Folders with a `parts.json`

use std::fs::{create_dir, write};

use feruscad_check::{
    Limits, NamedMesh, PartsError, PartsReport, ReadError, check_parts, overlapping, read_bytes,
    read_parts,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::asking::ask;
use crate::shapes::{P, Shape, all, block, cavity, faces, file, mesh, moved, post, wedge};

const STILL: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

fn shifted(x: f64, z: f64) -> Value {
    let mut out = STILL;
    (out[9], out[11]) = (x, z);
    json!(out)
}

fn sum(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A folder with this list and these files
fn folder_of(list: &Value, files: &[(&str, Vec<u8>)]) -> TempDir {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    create_dir(folder.path().join("print")).expect("the folder is new");
    for (name, data) in files {
        write(folder.path().join(name), data).expect("the folder can be written");
    }
    write(folder.path().join("parts.json"), list.to_string()).expect("the folder can be written");
    folder
}

/// What the judge says about a folder with this list and these files
fn try_check(list: &Value, files: &[(&str, Vec<u8>)]) -> Result<PartsReport, ReadError> {
    check_parts(folder_of(list, files).path(), &Limits::USUAL)
}

fn check(list: &Value, files: &[(&str, Vec<u8>)]) -> PartsReport {
    try_check(list, files).expect("all files can be read")
}

/// Two tetrahedra, the second one `shift` along x on the plate and `lift` above the first in place
fn two(shift: f64, lift: f64) -> Value {
    let sum = sum(&file(&wedge(0.0, 6.0)));
    json!({
        "format": "printable-parts", "version": 1, "unit": "mm", "bed_mm": {"width": 40.0, "depth": 40.0},
        "parts": [
            {"id": "a", "mesh": "a.stl", "sha256": sum, "print_transform": STILL, "assembly_transform": STILL},
            {"id": "b", "mesh": "a.stl", "sha256": sum, "print_transform": shifted(shift, 0.0),
             "assembly_transform": shifted(0.0, lift)},
        ],
        "plates": [{"number": 1, "name": "all", "parts": ["a", "b"], "smallest_margin_mm": 14.0 - shift}],
    })
}

/// The faults of the two tetrahedra after a change to the list at this place
fn changed(at: &str, to: Value) -> Vec<String> {
    let mut list = two(8.0, 10.0);
    match list.pointer_mut(at) {
        Some(place) => *place = to,
        None => panic!("the list has no {at}"),
    }
    check(&list, &[("a.stl", file(&wedge(0.0, 6.0)))]).faults
}

#[test]
fn a_sound_folder_of_parts_passes_and_each_kind_of_damage_is_found() {
    let files = [("a.stl", file(&wedge(0.0, 6.0)))];
    let good = check(&two(8.0, 10.0), &files);
    assert_eq!(
        good.notes,
        [
            "plate 1: a, b, smallest margin 6.0000 mm",
            "assembly: 6.00 x 6.00 x 16.00 mm"
        ]
    );
    assert!(good.is_sound(), "{good:?}");

    let other = check(&two(8.0, 10.0), &[("a.stl", file(&wedge(0.0, 5.0)))]);
    assert_eq!(
        other.faults,
        ["a.stl is not the file that parts.json describes"; 2]
    );
    let faults = |shift, lift| check(&two(shift, lift), &files).faults;
    assert_eq!(faults(15.0, 10.0), ["plate 1 runs off the bed"]);
    assert_eq!(faults(1.0, 10.0), ["parts on plate 1 touch or overlap"]);
    assert_eq!(faults(8.0, 1.0), ["parts overlap in the assembly"]);

    // the second part hangs over the plate, on which the first one rests
    assert_eq!(
        changed("/parts/1/print_transform", shifted(8.0, 10.0)),
        ["b does not lie on plate 1"]
    );
    assert_eq!(
        changed("/unit", json!("inch")),
        ["not a version 1 list of printable parts in mm"]
    );
    assert_eq!(changed("/parts/1/id", json!("a")), ["a is listed twice"]);
    let bent = "b has a transform that is not a plain move and turn";
    assert_eq!(changed("/parts/1/print_transform/0", json!(1.1)), [bent]);
    assert_eq!(changed("/parts/1/assembly_transform", json!([1.0])), [bent]);
    assert_eq!(
        changed("/plates/0/parts", json!(["a"])).last().unwrap(),
        "b is on no plate"
    );
    assert_eq!(
        changed("/plates/0/parts", json!(["a", "b", "c"])),
        ["plate 1 names c, which is not a part"]
    );
    assert_eq!(
        changed("/plates/0/parts", json!(["a", "b", "a"])),
        ["a is placed twice", "parts on plate 1 touch or overlap"]
    );
    assert_eq!(changed("/plates/0/parts", json!([]))[0], "plate 1 is empty");
    assert_eq!(
        changed("/parts/1/mesh", Value::Null),
        ["b has neither one mesh with its sha256 nor bodies"]
    );
    // extra measures may be left out
    assert_eq!(
        changed("/plates/0/smallest_margin_mm", Value::Null),
        [""; 0]
    );
    assert_eq!(
        changed("/plates/0/smallest_margin_mm", json!(7.0)),
        ["plate 1 has a margin of 6.0 mm, not 7.0"]
    );
    assert_eq!(changed("/parts", json!([])), ["the list has no parts"]);
}

#[test]
fn the_file_of_a_whole_plate_has_to_hold_its_parts() {
    let part = file(&wedge(0.0, 6.0));
    let plate = |x| file(&all(&[wedge(0.0, 6.0), wedge(x, 6.0)]));
    let faults = |data| {
        check(
            &two(8.0, 10.0),
            &[("a.stl", part.clone()), ("print/all.stl", data)],
        )
        .faults
    };
    assert_eq!(faults(plate(8.0)), [""; 0]);
    let off = faults(plate(8.25));
    assert!(
        off.len() == 1 && off[0].starts_with("all.stl differs from its named parts by 0.25"),
        "{off:?}"
    );
    // a part that is missing from the plate
    assert!(faults(part.clone())[0].starts_with("all.stl differs from its named parts by "));
}

#[test]
fn a_list_names_binary_files_only_whoever_reads_it() {
    let text = b"solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid a\n";
    let is_refused = |why: ReadError, file: &str| {
        assert!(
            matches!(&why, ReadError::Parts(PartsError::NoMesh(name)) if name == file),
            "{why:?}"
        );
    };
    let mut list = two(8.0, 10.0);
    for part in 0..2 {
        list["parts"][part]["sha256"] = json!(sum(text));
    }
    let folder = folder_of(&list, &[("a.stl", text.to_vec())]);
    let why = check_parts(folder.path(), &Limits::USUAL).expect_err("it is text");
    is_refused(why, "a.stl");
    let why = read_parts(folder.path(), &Limits::USUAL).expect_err("it is text");
    is_refused(why, "a.stl");

    let files = [
        ("a.stl", file(&wedge(0.0, 6.0))),
        ("print/all.stl", text.to_vec()),
    ];
    let why = try_check(&two(8.0, 10.0), &files).expect_err("it is text");
    is_refused(why, "print/all.stl");
}

#[test]
fn a_list_cannot_reach_out_of_its_folder_or_leave_out_what_places_a_part() {
    let files = [("a.stl", file(&wedge(0.0, 6.0)))];
    let error = |at: &str, to: Value| {
        let mut list = two(8.0, 10.0);
        *list.pointer_mut(at).unwrap() = to;
        try_check(&list, &files).unwrap_err()
    };
    for name in ["../a.stl", "/etc/hostname", ""] {
        let e = error("/parts/0/mesh", json!(name));
        assert!(
            matches!(&e, ReadError::Parts(PartsError::Outside(n)) if n == name),
            "{e:?}"
        );
    }
    let e = error("/plates/0/name", json!("../../a"));
    assert!(
        matches!(e, ReadError::Parts(PartsError::Outside(_))),
        "{e:?}"
    );
    assert!(matches!(
        error("/parts/0/mesh", json!("b.stl")),
        ReadError::Io { .. }
    ));
    assert!(matches!(
        error("/parts/0/assembly_transform", Value::Null),
        ReadError::Parts(PartsError::Unfit { .. })
    ));
    let mut list = two(8.0, 10.0);
    list["parts"][0]["role"] = json!("bought");
    assert!(matches!(
        try_check(&list, &files).unwrap_err(),
        ReadError::Parts(PartsError::Unfit { .. })
    ));
    // a part that prints lies somewhere on its plate
    let list = {
        let mut list = two(8.0, 10.0);
        list["parts"][0]["print_transform"] = Value::Null;
        list
    };
    let faults = try_check(&list, &files).unwrap().faults;
    assert_eq!(faults[0], "a prints, and it has no print_transform");
}

#[test]
fn a_reference_part_is_only_judged_in_the_finished_object() {
    let files = [("a.stl", file(&wedge(0.0, 6.0)))];
    // the second part is bought, and hangs in the air above the first one
    let list = |lift: f64| {
        let mut list = two(8.0, lift);
        let own = list["parts"][1].as_object_mut().unwrap();
        own.insert("role".into(), json!("reference"));
        own.insert("color".into(), json!("#7E8EA0"));
        own.remove("print_transform");
        list["plates"][0]["parts"] = json!(["a"]);
        list["plates"][0]["smallest_margin_mm"] = Value::Null;
        list
    };
    let good = check(&list(10.0), &files);
    assert!(good.is_sound(), "{good:?}");
    assert_eq!(good.notes[1], "assembly: 6.00 x 6.00 x 16.00 mm");
    assert_eq!(
        check(&list(1.0), &files).faults,
        ["parts overlap in the assembly"]
    );

    let mut on_plate = list(10.0);
    on_plate["plates"][0]["parts"] = json!(["a", "b"]);
    assert_eq!(
        check(&on_plate, &files).faults,
        ["plate 1 has b, which is a reference part and not printed"]
    );
    let mut turned = list(10.0);
    turned["parts"][1]["print_transform"] = json!(STILL);
    assert_eq!(
        check(&turned, &files).faults,
        ["b is a reference part, which has no print_transform"]
    );
}

/// The faults of a square post of 6 mm that is `deep` in a block below it, in all of its lower end, when the
/// list has these overlaps
fn sunk(deep: f64, overlaps: &Value) -> PartsReport {
    let files = [
        ("a.stl", file(&block([10.0, 10.0, 5.0], [0.0; 3]))),
        ("b.stl", file(&block([6.0, 6.0, 5.0], [0.0; 3]))),
    ];
    let part = |id: &str, k: usize, lift: f64| {
        json!({
            "id": id, "mesh": files[k].0, "sha256": sum(&files[k].1),
            "print_transform": shifted(20.0 * k as f64, 0.0), "assembly_transform": shifted(2.0, lift),
        })
    };
    let list = json!({
        "format": "printable-parts", "version": 1, "unit": "mm", "bed_mm": {"width": 100, "depth": 100},
        "parts": [part("a", 0, 0.0), part("b", 1, 5.0 - deep)],
        "plates": [{"number": 1, "name": "all", "parts": ["a", "b"]}],
        "overlaps": overlaps,
    });
    check(&list, &files)
}

#[test]
fn an_overlap_that_the_list_allows_passes_up_to_its_depth() {
    let allowed = |most: f64| json!([{"parts": ["b", "a"], "at_most_mm": most}]);
    for most in [0.02, 0.1, 0.5] {
        for part in [0.01, 0.5, 1.0] {
            let own = sunk(most * part, &allowed(most));
            assert!(own.is_sound(), "{most} {part}: {own:?}");
            let said = format!("b and a may be {most} mm in each other");
            assert!(own.notes.contains(&said), "{own:?}");
        }
        let said = format!("b and a are in each other by more than the {most} mm that they may");
        assert_eq!(sunk(most * 1.03 + 5e-4, &allowed(most)).faults, [said]);
        // without a word about it none may be
        assert_eq!(
            sunk(most, &json!([])).faults,
            ["parts overlap in the assembly"]
        );
    }
    // on its own plate a part never may
    let mut list = two(1.0, 10.0);
    list["overlaps"] = allowed(6.0);
    let files = [("a.stl", file(&wedge(0.0, 6.0)))];
    assert_eq!(
        check(&list, &files).faults,
        ["parts on plate 1 touch or overlap"]
    );
}

#[test]
fn an_overlap_is_between_two_parts_of_the_list_and_has_a_depth() {
    let one = |a: &str, b: &str, most: f64| json!({"parts": [a, b], "at_most_mm": most});
    for (overlaps, fault) in [
        (
            json!([one("a", "c", 0.1)]),
            "the overlap of a and c names what is not a part",
        ),
        (
            json!([one("a", "a", 0.1)]),
            "the overlap of a and a is about one part",
        ),
        (
            json!([one("a", "b", 0.1), one("b", "a", 5.0)]),
            "the overlap of b and a is listed twice",
        ),
        (
            json!([one("a", "b", 0.0)]),
            "the overlap of a and b is 0.0 mm, which is no depth",
        ),
        (
            json!([one("a", "b", -1.0)]),
            "the overlap of a and b is -1.0 mm, which is no depth",
        ),
    ] {
        assert_eq!(sunk(0.0, &overlaps).faults, [fault]);
    }
}

/// One part with these bodies and all their measures, and their files
fn sign(bodies: &[Shape]) -> (Value, Vec<(String, Vec<u8>)>) {
    let files: Vec<(String, Vec<u8>)> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| (format!("{i}.stl"), file(b)))
        .collect();
    let listed: Vec<Value> = bodies
        .iter()
        .zip(&files)
        .enumerate()
        .map(|(i, (shape, (name, data)))| {
            let r = mesh(shape).report();
            json!({
                "id": format!("b{i}"), "mesh": name, "sha256": sum(data), "triangles": r.triangles, "volume_mm3": r.sum,
                "low_mm": r.bounds.low, "high_mm": r.bounds.high,
            })
        })
        .collect();
    let list = json!({
        "format": "printable-parts", "version": 1, "unit": "mm", "bed_mm": {"width": 100, "depth": 100},
        "parts": [{"id": "sign", "bodies": listed, "print_transform": STILL, "assembly_transform": STILL}],
        "plates": [{"number": 1, "name": "a", "parts": ["sign"]}],
    });
    (list, files)
}

/// What is found about one part with these bodies, whose list may be changed
fn signed(bodies: &[Shape], change: impl FnOnce(&mut Value)) -> PartsReport {
    let (mut list, files) = sign(bodies);
    change(&mut list["parts"][0]);
    let files: Vec<(&str, Vec<u8>)> = files
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    check(&list, &files)
}

fn faults(bodies: &[Shape]) -> Vec<String> {
    signed(bodies, |_| {}).faults
}

const NONE: [&str; 0] = [];

fn base() -> Shape {
    block([20.0, 20.0, 3.0], [0.0; 3])
}

/// Two letters in one body, on top of the plate
fn word() -> Shape {
    all(&[
        block([4.0, 4.0, 1.0], [2.0, 2.0, 3.0]),
        block([4.0, 4.0, 1.0], [10.0, 2.0, 3.0]),
    ])
}

/// Whether two shapes share material as two parts of an assembly, as two bodies of a part, as two items of a file and as two
/// bodies of an item
fn share(a: &Shape, b: &Shape) -> [bool; 4] {
    // each file lies on the bed, one beside the other
    let height = |shape: &Shape| {
        shape
            .iter()
            .flatten()
            .fold(f64::INFINITY, |z, p| z.min(p[2]))
    };
    let filed = |shape: &Shape| file(&moved(shape, |[x, y, z]| [x, y, z - height(shape)]));
    let part = |id: &str, shape: &Shape, x: f64| {
        json!({"id": id, "mesh": format!("{id}.stl"), "sha256": sum(&filed(shape)), "print_transform": shifted(x, 0.0),
            "assembly_transform": shifted(0.0, height(shape))})
    };
    let list = json!({
        "format": "printable-parts", "version": 1, "unit": "mm", "bed_mm": {"width": 900.0, "depth": 900.0},
        "parts": [part("a", a, -200.0), part("b", b, 100.0)],
        "plates": [{"number": 1, "name": "all", "parts": ["a", "b"]}],
    });
    let both = check(&list, &[("a.stl", filed(a)), ("b.stl", filed(b))]);
    let overlaps = ["parts overlap in the assembly"];
    assert!(
        both.is_sound() || both.faults == overlaps,
        "{:?}",
        both.faults
    );
    let read = |shape: &Shape, item| {
        let mut all = read_bytes(&file(shape), "a.stl", &Limits::USUAL).expect("it is a file");
        NamedMesh {
            item,
            ..all.remove(0)
        }
    };
    [
        !both.is_sound(),
        faults(&[a.clone(), b.clone()]).contains(&"sign.b0 and sign.b1 share material".to_owned()),
        !overlapping(&[read(a, 0), read(b, 1)]).is_empty(),
        !overlapping(&[read(a, 0), read(b, 0)]).is_empty(),
    ]
}

#[test]
fn bodies_with_one_outline_share_material_wherever_that_is_asked() {
    for (wide, deep) in [(0.4, 0.003), (10.0, 0.04), (200.0, 1.0)] {
        let low = post(wide, 0.0, false, wide);
        let cases = [
            ("on it", post(wide, wide, false, 2.0 * wide), false),
            ("leaning on it", post(wide, wide, true, 3.0 * wide), false),
            // both have no more than a thin wedge along one edge
            (
                "leaning into it",
                post(wide, wide - deep, true, 3.0 * wide),
                true,
            ),
            (
                "a little into it",
                post(wide, wide - deep, false, 2.0 * wide),
                true,
            ),
            (
                "half into it",
                post(wide, wide / 2.0, false, 1.5 * wide),
                true,
            ),
            ("the same", low.clone(), true),
            ("cut short", post(wide, 0.0, false, wide / 2.0), true),
            (
                "its middle",
                post(wide, wide / 4.0, false, wide / 2.0),
                true,
            ),
        ];
        for (name, other, want) in cases {
            assert_eq!(share(&low, &other), [want; 4], "{wide} {name}");
            assert_eq!(share(&other, &low), [want; 4], "{wide} {name}, turned");
            // as pieces of one mesh. Those that have the same edges are at fault for that already
            let whole = mesh(&all(&[low.clone(), other])).report();
            let has_twins = matches!(name, "on it" | "leaning on it" | "the same" | "cut short");
            assert_eq!(whole.edges.has_passed(), !has_twins, "{wide} {name}");
            assert_eq!(whole.is_clean(), !has_twins && !want, "{wide} {name}");
        }
    }
}

#[test]
fn bodies_of_one_part_may_touch_and_each_has_to_be_sound_by_itself() {
    let good = signed(&[base(), word()], |_| {});
    assert_eq!(
        (good.notes[0].as_str(), good.is_sound()),
        ("sign: 2 bodies, b0, b1", true)
    );
    // what a slicer cannot tell from contact is allowed, and more is not
    let letter = |z| block([4.0, 4.0, 1.0], [2.0, 2.0, z]);
    assert_eq!(faults(&[base(), letter(2.9995)]), NONE);
    for z in [2.99, 2.0, 1.0, 0.0] {
        assert_eq!(
            faults(&[base(), letter(z)]),
            ["sign.b0 and sign.b1 share material"],
            "at {z}"
        );
    }
    // a deep peg under a wide lid that is sunk in by less than the limit
    let lid = block([20.0, 20.0, 3.0], [0.0, 0.0, 2.9998]);
    assert_eq!(faults(&[base(), lid.clone()]), NONE);
    let peg = block([1.0, 1.0, 2.0], [9.0, 9.0, 1.0]);
    assert!(faults(&[base(), lid, peg]).contains(&"sign.b0 and sign.b2 share material".to_owned()));

    // a hole, and an outside in block
    let open = faults(&[base(), word()[1..].to_vec()]);
    let hole = "sign.b1 is not a clean solid: it is not closed, with 3 edges that do not join two triangles";
    assert_eq!(open, [hole]);
    let upset = faults(&[base(), cavity([4.0, 4.0, 1.0], [2.0, 2.0, 3.0])]);
    assert_eq!(upset[0], "sign.b1 is not a clean solid: it is inside out");

    // a piece within a piece, which is a hollow when it is inside out
    let nested = ["sign.b0 has a piece that is inside out or inside another one"];
    assert_eq!(faults(&[all(&[base(), letter(1.0)])]), nested);
    assert_eq!(
        faults(&[all(&[base(), cavity([4.0, 4.0, 1.0], [2.0, 2.0, 1.0])])]),
        NONE
    );
    assert_eq!(
        faults(&[all(&[base(), cavity([4.0, 4.0, 1.0], [30.0, 2.0, 1.0])])]),
        nested
    );

    let high = faults(&[block([20.0, 20.0, 3.0], [0.0, 0.0, 0.5])]);
    assert_eq!(high, ["sign does not lie at z = 0"]);
    assert_eq!(
        faults(&[block([20.0, 60.0, 3.0], [0.0; 3])]),
        ["plate 1 runs off the bed"]
    );
}

/// What is found about a part with one mesh, and maybe a number of pieces
fn hinge(shape: &[[P; 3]], pieces: Option<u64>) -> PartsReport {
    let data = file(shape);
    let mut part = json!({
        "id": "hinge", "mesh": "a.stl", "sha256": sum(&data), "print_transform": STILL, "assembly_transform": STILL,
    });
    if let Some(n) = pieces {
        part["pieces"] = json!(n);
    }
    let list = json!({
        "format": "printable-parts", "version": 1, "unit": "mm", "bed_mm": {"width": 100, "depth": 100}, "parts": [part],
        "plates": [{"number": 1, "name": "a", "parts": ["hinge"]}],
    });
    check(&list, &[("a.stl", data)])
}

#[test]
fn a_mesh_has_as_many_separate_pieces_as_the_list_says_and_1_without_a_number() {
    let small = |at| block([4.0, 4.0, 1.0], at);
    let apart = all(&[base(), small([30.0, 0.0, 0.0])]);
    // two blocks that meet at a corner only come apart too
    let corner = all(&[base(), small([20.0, 20.0, 3.0])]);
    let hollow = all(&[base(), cavity([4.0, 4.0, 1.0], [2.0, 2.0, 1.0])]);
    let open = apart[1..].to_vec();
    // a hollow that reaches the top
    let film = all(&[
        block([10.0; 3], [0.0; 3]),
        cavity([6.0, 6.0, 8.0], [2.0; 3]),
    ]);
    let two = Some("hinge: 2 separate pieces");
    let missing =
        "hinge has 2 separate pieces, and parts.json lists 1, which leaving out `pieces` means";
    let cases = [
        ("one", base(), None, None, None),
        ("one told", base(), Some(1), None, None),
        ("apart told", apart.clone(), Some(2), two, None),
        ("apart by mistake", apart.clone(), None, two, Some(missing)),
        (
            "apart told as 1",
            apart.clone(),
            Some(1),
            two,
            Some("hinge has 2 separate pieces, and parts.json lists 1"),
        ),
        (
            "apart told as 3",
            apart,
            Some(3),
            two,
            Some("hinge has 2 separate pieces, and parts.json lists 3"),
        ),
        (
            "grown together",
            base(),
            Some(2),
            None,
            Some("hinge has 1 separate piece, and parts.json lists 2"),
        ),
        ("corner", corner, None, two, Some(missing)),
        // a sealed hollow is a surface, but not a piece
        ("hollow", hollow, None, None, None),
        (
            "film",
            film,
            None,
            None,
            Some(
                "hinge is not a clean solid: 2 pairs of its triangles have a wall without thickness between them",
            ),
        ),
        // the summary has the number in the file. A mesh that is not closed has none
        (
            "open",
            open,
            Some(2),
            None,
            Some(
                "hinge is not a clean solid: it is not closed, with 3 edges that do not join two triangles",
            ),
        ),
    ];
    for (what, shape, pieces, note, fault) in cases {
        let got = hinge(&shape, pieces);
        assert_eq!(
            got.notes
                .iter()
                .find(|n| n.contains("separate"))
                .map(String::as_str),
            note,
            "{what}"
        );
        assert_eq!(got.faults, fault.into_iter().collect::<Vec<_>>(), "{what}");
    }
}

#[test]
fn each_of_several_bodies_has_as_many_pieces_as_the_list_says_or_any_number() {
    let bodies = [base(), word()];
    let told = |n: u64| signed(&bodies, |part| part["bodies"][1]["pieces"] = json!(n)).faults;
    assert_eq!(told(2), NONE);
    assert_eq!(
        told(1),
        ["sign.b1 has 2 separate pieces, and parts.json lists 1"]
    );
    let both = signed(&bodies, |part| part["pieces"] = json!(2)).faults;
    assert_eq!(
        both,
        ["sign lists `pieces` beside its bodies, each of which has a number of its own"]
    );
}

#[test]
fn what_the_list_says_about_each_body_has_to_hold() {
    let bodies = [base(), block([4.0, 4.0, 1.0], [2.0, 2.0, 3.0])];
    let set = |at: &str, to: Value| {
        signed(&bodies, |part| *part.pointer_mut(at).unwrap() = to).faults[0].clone()
    };
    assert_eq!(
        set("/bodies/1/volume_mm3", json!(16.5)),
        "sign.b1 has 16.0000 mm3, not 16.5"
    );
    assert_eq!(
        set("/bodies/0/triangles", json!(13)),
        "sign.b0 has 12 triangles, not 13"
    );
    let corner = "sign.b1 has its highest corner at 6.0000, 6.0000, 4.0000, not 6.0, 6.0, 4.1";
    assert_eq!(set("/bodies/1/high_mm/z", json!(4.1)), corner);
    assert_eq!(set("/bodies/1/id", json!("b0")), "sign.b0 is listed twice");
    assert_eq!(
        set("/bodies/1/mesh", json!("0.stl")),
        "0.stl is not the file that parts.json describes"
    );
    let both = signed(&bodies, |part| part["mesh"] = json!("0.stl")).faults;
    assert_eq!(
        both,
        ["sign has neither one mesh with its sha256 nor bodies"]
    );
}

#[test]
fn the_totals_of_a_part_cover_all_its_bodies_and_a_wrong_one_is_a_fault() {
    let bodies = [base(), block([4.0, 4.0, 1.0], [18.0, 2.0, 3.0])];
    let told = |at: &str, to: Value| {
        let change = |part: &mut Value| {
            part["triangles"] = json!(24);
            part["volume_mm3"] = json!(1216);
            part["low_mm"] = json!({"x": 0, "y": 0, "z": 0});
            part["high_mm"] = json!({"x": 22, "y": 20, "z": 4});
            *part.pointer_mut(at).unwrap() = to;
        };
        signed(&bodies, change).faults
    };
    assert_eq!(told("/triangles", json!(24)), NONE);
    assert_eq!(
        told("/triangles", json!(999)),
        ["sign has 24 triangles, not 999"]
    );
    assert_eq!(
        told("/volume_mm3", json!(1217)),
        ["sign has 1216.0000 mm3, not 1217.0"]
    );
    let high = "sign has its highest corner at 22.0000, 20.0000, 4.0000, not 20.0, 20.0, 4.0";
    assert_eq!(told("/high_mm/x", json!(20)), [high]);
    let low = "sign has its lowest corner at 0.0000, 0.0000, 0.0000, not 0.0, 1.0, 0.0";
    assert_eq!(told("/low_mm/y", json!(1)), [low]);
}

/// A box of 20 x 20 x 3 mm whose sides have a line of points `band` below the top
fn banded(band: f64) -> Shape {
    let mut shape = base()[..4].to_vec();
    let ring = [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];
    for (low, high) in [(0.0, 3.0 - band), (3.0 - band, 3.0)] {
        for i in 0..4 {
            let ([ax, ay], [bx, by]) = (ring[i], ring[(i + 1) % 4]);
            shape.extend(faces(
                &[[ax, ay, low], [bx, by, low], [bx, by, high], [ax, ay, high]],
                &[[0, 1, 2], [0, 2, 3]],
            ));
        }
    }
    shape
}

#[test]
fn the_thickness_of_a_shared_layer_decides_not_how_finely_the_sides_are_cut() {
    for band in [0.001, 0.01, 1.0] {
        for (deep, is_fine) in [(0.0005, true), (0.002, false)] {
            let got = faults(&[
                banded(band),
                block([20.0, 20.0, 3.0], [0.0, 0.0, 3.0 - deep]),
            ]);
            assert_eq!(
                got.is_empty(),
                is_fine,
                "a layer of {deep} with a band of {band} gave {got:?}"
            );
        }
    }
}

/// A wedge that starts with a sharp edge at `x`, and gets thicker by `slope` in both directions of z
fn sharp_body(x: f64, z: f64, slope: f64) -> Shape {
    let half = (30.0 - x) * slope;
    let points: Vec<P> = [5.0, 15.0]
        .iter()
        .flat_map(|&y| [[x, y, z], [30.0, y, z - half], [30.0, y, z + half]])
        .collect();
    faces(
        &points,
        &[
            [0, 1, 2],
            [3, 5, 4],
            [0, 3, 4],
            [0, 4, 1],
            [1, 4, 5],
            [1, 5, 2],
            [2, 5, 3],
            [2, 3, 0],
        ],
    )
}

#[test]
fn how_thick_a_sharp_edge_is_where_it_enters_another_body_decides_not_how_far_it_goes() {
    for (deep, slope, is_fine) in [
        (0.1, 0.002, true),
        (0.1, 0.02, false),
        (4.0, 0.002, false),
        (0.0005, 0.5, true),
    ] {
        let got = faults(&[
            block([20.0, 20.0, 10.0], [0.0; 3]),
            sharp_body(20.0 - deep, 6.0, slope),
        ]);
        assert_eq!(
            got.is_empty(),
            is_fine,
            "an edge {deep} deep with a slope of {slope} gave {got:?}"
        );
    }
}

#[test]
fn pieces_of_one_mesh_may_touch_whichever_triangle_comes_first() {
    let base = block([10.0, 10.0, 4.0], [0.0; 3]);
    for x in [0.0, 3.0] {
        let small = block([4.0, 4.0, 1.0], [x, x, 4.0]);
        // the sides of the small block in both orders, as its bottom is as large as its top
        let mut other_way = small.clone();
        other_way.rotate_left(6);
        for top in [small, other_way] {
            assert_eq!(faults(&[all(&[base.clone(), top.clone()])]), NONE);
            assert_eq!(faults(&[all(&[top, base.clone()])]), NONE);
        }
    }
    // sunk in by less than a crossing of triangles shows
    let sunk = faults(&[all(&[
        base.clone(),
        block([10.0, 10.0, 40.0], [0.0, 0.0, 3.9995]),
    ])]);
    assert!(
        matches!(&sunk[..], [one] if one.starts_with("sign.b0 is not a clean solid: two of its bodies share material, as at ")),
        "{sunk:?}"
    );
    // inside out on the block, and within it against its top
    let upset = faults(&[all(&[
        base.clone(),
        cavity([4.0, 4.0, 1.0], [3.0, 3.0, 4.0]),
    ])]);
    assert_eq!(
        upset,
        ["sign.b0 has a piece that is inside out or inside another one"]
    );
    let within = faults(&[all(&[base, block([4.0, 4.0, 1.0], [3.0; 3])])]);
    assert!(
        within[0].contains("pairs of its triangles cross, as at "),
        "{within:?}"
    );
}

#[test]
fn a_very_thin_body_is_not_taken_for_one_that_is_inside_out() {
    assert_eq!(faults(&[block([10.0, 10.0, 0.00004], [0.0; 3])]), NONE);
    let upset = faults(&[cavity([10.0, 10.0, 0.00004], [0.0; 3])]);
    assert_eq!(upset[0], "sign.b0 is not a clean solid: it is inside out");
}

#[test]
fn a_turned_part_is_placed_as_its_numbers_say() {
    // lying on its side in place, the first part reaches from x = -3 to 0 and stands beside the second
    let bodies = [base()];
    let turn = json!([0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let got = signed(&bodies, |part| part["assembly_transform"] = turn);
    assert_eq!(
        got.notes.last().unwrap(),
        "assembly: 3.00 x 20.00 x 20.00 mm"
    );
}

#[test]
fn facts_are_measured_where_parts_belong_and_each_prints_its_own_way_up() {
    let mut list = two(8.0, 10.0);
    // the second one prints upside down
    list["parts"][1]["assembly_transform"] = json!([1, 0, 0, 0, -1, 0, 0, 0, -1, 0, 0, 16]);
    let lines = "part a, b
volume 36
part a
bounds 0 0 0 to 6 6 6
bed min 18
part b
bounds 0 -6 10 to 6 0 16
bed min 18
overhang max 0
gap a b 4 to 11";
    let said = |size| {
        let files = [("a.stl", file(&wedge(0.0, size)))];
        ask(folder_of(&list, &files).path(), lines)
    };
    assert!(
        said(6.0).ends_with("\nall 10 facts hold\n"),
        "{}",
        said(6.0)
    );
    assert_eq!(
        said(5.0),
        "a.stl is not the file that parts.json describes. Make the folder anew"
    );
}

#[test]
fn the_bodies_of_one_part_have_names_but_are_no_pairs() {
    let (list, files) = sign(&[base(), word()]);
    let files: Vec<(&str, Vec<u8>)> = files
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    let folder = folder_of(&list, &files);
    let said = ask(folder.path(), "gap b0 b1 0\nbodies 3\nvolume 1232");
    assert!(said.ends_with("\nall 4 facts hold\n"), "{said}");
    let said = ask(folder.path(), "gap all min 0");
    let why = "`all` compares parts, and there is only one. Its bodies need their names here";
    assert!(said.contains(why), "{said}");
}

#[test]
fn a_list_may_begin_with_a_byte_order_mark() {
    let list = two(8.0, 10.0);
    let folder = folder_of(&list, &[("a.stl", file(&wedge(0.0, 6.0)))]);
    let marked = format!("\u{feff}{list}");
    write(folder.path().join("parts.json"), marked).expect("the folder can be written");
    let report = check_parts(folder.path(), &Limits::USUAL).expect("the list can be read");
    assert_eq!((report.faults.as_slice(), report.notes.len()), (&[][..], 2));
}
