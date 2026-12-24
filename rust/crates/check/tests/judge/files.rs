//! Files of both kinds, and files that somebody damaged or made up

use std::io::{Cursor, Write as _};
use std::panic::catch_unwind;
use std::time::{Duration, Instant};

use bloodcad_check::{
    Limits, NamedMesh, ReadError, StlError, ThreeMfError, Verdict, overlapping, read_bytes,
    read_file,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::shapes::{Shape, block, file, wedge};

/// A 3MF file from the files inside of it
fn packed(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(
            *name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The points and triangles of a mesh in XML
fn mesh_xml(shape: &Shape) -> String {
    let points: String = shape
        .iter()
        .flatten()
        .map(|[x, y, z]| format!("<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>"))
        .collect();
    let faces: String = (0..shape.len())
        .map(|i| {
            format!(
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                3 * i,
                3 * i + 1,
                3 * i + 2
            )
        })
        .collect();
    format!("<mesh><vertices>{points}</vertices><triangles>{faces}</triangles></mesh>")
}

const CORE: &str = "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"";

fn model(unit: &str, resources: &str, build: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><model unit=\"{unit}\" {CORE}><resources>{resources}</resources><build>{build}</build></model>"
    )
}

/// A 3MF file with nothing but its model
fn single(unit: &str, resources: &str, build: &str) -> Vec<u8> {
    packed(&[("3D/3dmodel.model", &model(unit, resources, build))])
}

fn read(data: &[u8]) -> Vec<NamedMesh> {
    read_bytes(data, "kit.3mf", &Limits::USUAL).unwrap()
}

fn refusal(data: &[u8]) -> ThreeMfError {
    match read_bytes(data, "kit.3mf", &Limits::USUAL) {
        Err(ReadError::ThreeMf(why)) => why,
        other => panic!("{other:?}"),
    }
}

/// The name, the item and the box of each mesh
fn told(all: &[NamedMesh]) -> Vec<(String, usize, [f64; 6])> {
    all.iter()
        .map(|m| {
            let b = m.mesh.bounds();
            (
                m.name.clone(),
                m.item,
                [b.low.x, b.low.y, b.low.z, b.high.x, b.high.y, b.high.z],
            )
        })
        .collect()
}

fn cube() -> String {
    mesh_xml(&block([10.0; 3], [0.0; 3]))
}

#[test]
fn units_places_and_nested_objects_are_followed() {
    let resources = format!(
        "<object id=\"1\" name=\"leg\">{}</object>\
         <object id=\"2\" name=\"chair\"><components>\
           <component objectid=\"1\"/><component objectid=\"1\" transform=\"0 1 0 -1 0 0 0 0 1 5 0 0\"/>\
         </components></object>\
         <object id=\"3\">{}</object>",
        mesh_xml(&block([1.0, 2.0, 4.0], [0.0; 3])),
        cube()
    );
    let build =
        "<item objectid=\"2\" transform=\"1 0 0 0 1 0 0 0 1 10 0 0\"/><item objectid=\"3\"/>";
    let all = read(&single("centimeter", &resources, build));
    let want = [
        ("leg", 0, [100.0, 0.0, 0.0, 110.0, 20.0, 40.0]),
        // a quarter turn about z sends x to y, and y to -x
        ("leg", 0, [130.0, 0.0, 0.0, 150.0, 10.0, 40.0]),
        ("kit", 1, [0.0, 0.0, 0.0, 100.0, 100.0, 100.0]),
    ];
    assert_eq!(
        told(&all),
        want.map(|(name, item, b)| (name.to_owned(), item, b))
    );
    assert!(all.iter().all(|m| m.mesh.report().is_clean()));
    for (unit, size) in [
        ("micron", 0.01),
        ("millimeter", 10.0),
        ("inch", 254.0),
        ("foot", 3048.0),
        ("meter", 10_000.0),
    ] {
        let one = read(&single(
            unit,
            &format!("<object id=\"1\">{}</object>", cube()),
            "<item objectid=\"1\"/>",
        ));
        assert!((one[0].mesh.bounds().high.x - size).abs() < 1e-9, "{unit}");
    }
}

#[test]
fn a_mirrored_object_keeps_its_material_inside() {
    let build = "<item objectid=\"1\" transform=\"-1 0 0 0 1 0 0 0 1 0 0 0\"/>";
    let one = read(&single(
        "millimeter",
        &format!("<object id=\"1\">{}</object>", cube()),
        build,
    ));
    let Verdict::Clean(sound) = one[0].mesh.report().verdict() else {
        panic!("not clean")
    };
    assert_eq!(
        (sound.volume(), sound.bounds().low.x, sound.bounds().high.x),
        (1000.0, -10.0, 0.0)
    );
}

#[test]
fn supports_are_no_material_and_the_names_of_a_slicer_count() {
    let resources = format!(
        "<object id=\"1\">{0}</object><object id=\"2\">{0}</object><object id=\"3\" type=\"support\">{0}</object>\
         <object id=\"4\"><components><component objectid=\"1\"/><component objectid=\"2\"/><component objectid=\"3\"/>\
         </components></object>",
        cube()
    );
    let settings = "<config><object id=\"4\"><metadata key=\"name\" value=\"stand &amp; foot\"/>\
        <part id=\"1\" subtype=\"normal_part\"><metadata key=\"name\" value=\"foot\"/></part>\
        <part id=\"2\" subtype=\"negative_part\"><metadata key=\"name\" value=\"cut\"/></part></object></config>";
    let main = model("millimeter", &resources, "<item objectid=\"4\"/>");
    let all = read(&packed(&[
        ("3D/3dmodel.model", &main),
        ("Metadata/model_settings.config", settings),
    ]));
    assert_eq!(
        all.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        ["foot"]
    );

    let alone = model(
        "millimeter",
        &format!("<object id=\"4\">{}</object>", cube()),
        "<item objectid=\"4\"/>",
    );
    let all = read(&packed(&[
        ("3D/3dmodel.model", &alone),
        ("Metadata/model_settings.config", settings),
    ]));
    assert_eq!(all[0].name, "stand & foot");
}

#[test]
fn a_model_in_another_file_is_found_and_names_ignore_capitals() {
    let rels = "<Relationships><Relationship Target=\"/3D/Main.Model\" \
        Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
    let resources = "<object id=\"9\"><components><component p:path=\"/3D/Objects/one.model\" objectid=\"1\"/></components></object>";
    let main = model("millimeter", resources, "<item objectid=\"9\"/>").replace(
        "<model ",
        "<model xmlns:p=\"http://schemas.microsoft.com/3dmanufacturing/production/2015/06\" requiredextensions=\"p\" ",
    );
    // the other file has a unit of its own
    let other = model(
        "inch",
        &format!("<object id=\"1\" name=\"one\">{}</object>", cube()),
        "",
    );
    let files = [
        ("_rels/.rels", rels),
        ("3d/main.model", main.as_str()),
        ("3D/objects/One.model", other.as_str()),
    ];
    assert_eq!(
        told(&read(&packed(&files))),
        [("one".to_owned(), 0, [0.0, 0.0, 0.0, 254.0, 254.0, 254.0])]
    );
    assert_eq!(
        refusal(&packed(&files[..2])),
        ThreeMfError::Missing("3D/Objects/one.model".to_owned())
    );
}

#[test]
fn an_object_without_content_does_not_hide_what_follows() {
    let resources = format!("<object id=\"1\"/><object id=\"2\">{}</object>", cube());
    assert_eq!(
        read(&single(
            "millimeter",
            &resources,
            "<item objectid=\"1\"/><item objectid=\"2\"/>"
        ))
        .len(),
        1
    );
}

#[test]
fn a_3mf_file_that_means_nothing_is_refused_with_the_reason() {
    let good = format!("<object id=\"1\">{}</object>", cube());
    let item = "<item objectid=\"1\"/>";
    let whole = single("millimeter", &good, item);
    assert_eq!(read(&whole).len(), 1);
    assert_eq!(refusal(&whole[..200]), ThreeMfError::NoArchive);
    assert_eq!(refusal(b""), ThreeMfError::NoArchive);
    assert_eq!(
        refusal(&packed(&[("a", "")])),
        ThreeMfError::Missing("3D/3dmodel.model".to_owned())
    );
    let raw = |text: &str| refusal(&packed(&[("3D/3dmodel.model", text)]));
    assert_eq!(
        raw(""),
        ThreeMfError::EmptyModel("3D/3dmodel.model".to_owned())
    );
    assert_eq!(
        raw("<html/>"),
        ThreeMfError::NoModel("3D/3dmodel.model".to_owned())
    );
    assert_eq!(raw("<model><resources>"), ThreeMfError::CutXml);
    assert_eq!(raw("<model></resources>"), ThreeMfError::BrokenXml);
    assert_eq!(
        raw(&"<a>".repeat(3)),
        ThreeMfError::NoModel("3D/3dmodel.model".to_owned())
    );
    assert_eq!(
        raw(&format!("<model>{}", "<a>".repeat(400))),
        ThreeMfError::TooNested(256)
    );

    let with = |resources: &str, build: &str| refusal(&single("millimeter", resources, build));
    assert_eq!(
        refusal(&single("mile", &good, item)),
        ThreeMfError::Unit("mile".to_owned())
    );
    assert_eq!(with(&good, ""), ThreeMfError::NoMesh);
    assert_eq!(
        with(&good, "<item objectid=\"7\"/>"),
        ThreeMfError::NoObject(7)
    );
    assert_eq!(
        with(&good, "<item/>"),
        ThreeMfError::NoAttribute {
            element: "item".to_owned(),
            attribute: "objectid"
        }
    );
    assert_eq!(
        with(&good, "<item objectid=\"1.5\"/>"),
        ThreeMfError::NotWhole("1.5".to_owned())
    );
    assert_eq!(
        with(&good, "<item objectid=\"-1\"/>"),
        ThreeMfError::NotWhole("-1".to_owned())
    );
    assert_eq!(
        with(&good, "<item objectid=\"1\" transform=\"1 0 0\"/>"),
        ThreeMfError::Transform
    );
    let huge = "<item objectid=\"1\" transform=\"1e38 0 0 0 1 0 0 0 1 0 0 0\"/>";
    assert_eq!(with(&good, huge), ThreeMfError::NotFinite);
    assert_eq!(
        with(&good.replace("x=\"10\"", "x=\"ten\""), item),
        ThreeMfError::NoNumber("ten".to_owned())
    );
    assert_eq!(
        with(&good.replace("x=\"10\"", "x=\"inf\""), item),
        ThreeMfError::NotFinite
    );
    assert_eq!(
        with(&good.replace("x=\"10\"", "x=\"1e39\""), item),
        ThreeMfError::NotFinite
    );
    assert_eq!(
        with(&good.replace("v1=\"0\"", "v1=\"36\""), item),
        ThreeMfError::NoCorner
    );
    assert_eq!(with(&format!("{good}{good}"), item), ThreeMfError::Twice(1));
    let circle = "<object id=\"1\"><components><component objectid=\"1\"/></components></object>";
    assert_eq!(with(circle, item), ThreeMfError::Circle);

    let volumes = model("millimeter", &good, item).replace(
        "<model ",
        "<model xmlns:v=\"http://example.com/volumes\" requiredextensions=\"v\" ",
    );
    assert_eq!(
        raw(&volumes),
        ThreeMfError::Extension("http://example.com/volumes".to_owned())
    );
}

#[test]
fn a_small_file_cannot_ask_for_endless_work() {
    let start = Instant::now();
    // each object places the one before it twice, so the last one places 2^30 cubes
    let doubled = |mesh: &str| {
        let mut out = format!("<object id=\"1\">{mesh}</object>");
        for id in 2..=31 {
            let inner = format!("<component objectid=\"{}\"/>", id - 1).repeat(2);
            out += &format!("<object id=\"{id}\"><components>{inner}</components></object>");
        }
        refusal(&single("millimeter", &out, "<item objectid=\"31\"/>"))
    };
    assert_eq!(doubled(&cube()), ThreeMfError::TooManyObjects);
    assert_eq!(doubled(""), ThreeMfError::TooManyObjects);

    let limits = Limits {
        triangles: 100,
        bytes: 50_000,
        ..Limits::USUAL
    };
    let why = |data: &[u8], name: &str| read_bytes(data, name, &limits).unwrap_err().to_string();
    let nine = "<item objectid=\"1\"/>".repeat(9);
    let many = single(
        "millimeter",
        &format!("<object id=\"1\">{}</object>", cube()),
        &nine,
    );
    assert_eq!(
        why(&many, "a.3mf"),
        "the 3MF file has more than 100 triangles, the most that is read"
    );
    // much more comes out than the file has
    let bomb = packed(&[("3D/3dmodel.model", &" ".repeat(10_000_000))]);
    assert!(bomb.len() < 50_000);
    assert_eq!(
        why(&bomb, "a.3mf"),
        "the 3MF file unpacks to more than 50000 bytes, the most that is read"
    );
    let nine: Shape = (0..9).flat_map(|_| block([1.0; 3], [0.0; 3])).collect();
    assert_eq!(
        why(&file(&nine), "a.stl"),
        "a.stl has more than 100 triangles, the most that is read"
    );
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.stl"), vec![0; 50_001]).unwrap();
    assert!(matches!(
        read_file(&folder.path().join("a.stl"), &limits),
        Err(ReadError::TooLarge { limit: 50_000, .. })
    ));
    // an element with a great many attributes
    let wide: String = (0..100_000).map(|i| format!(" a{i}=\"\"")).collect();
    assert_eq!(
        refusal(&packed(&[("3D/3dmodel.model", &format!("<model{wide}/>"))])),
        ThreeMfError::BrokenXml
    );
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

fn text_of(shape: &Shape) -> String {
    let facet = |t: &[[f64; 3]; 3]| {
        let corners: String = t
            .iter()
            .map(|[x, y, z]| format!("vertex {x:e} {y} {z:.3}\n"))
            .collect();
        format!("facet normal 0 0 0\nouter loop\n{corners}endloop\nendfacet\n")
    };
    format!(
        "solid of any name\n{}endsolid\n",
        shape.iter().map(facet).collect::<String>()
    )
}

#[test]
fn an_stl_file_in_text_form_holds_the_same_as_a_binary_one() {
    let read = |data: &[u8]| read_bytes(data, "a.STL", &Limits::USUAL);
    let shape = wedge(1.5, 6.0);
    let (text, binary) = (
        read(text_of(&shape).as_bytes()).unwrap(),
        read(&file(&shape)).unwrap(),
    );
    assert_eq!(text[0].name, "a");
    assert_eq!(
        text[0].mesh.faces().collect::<Vec<_>>(),
        binary[0].mesh.faces().collect::<Vec<_>>()
    );
    // a binary file may begin with the word of the text form
    let mut named = file(&shape);
    named[..5].copy_from_slice(b"solid");
    assert_eq!(read(&named).unwrap()[0].mesh.count(), 4);

    let why = |text: &str| match read(text.as_bytes()) {
        Err(ReadError::Stl { why, .. }) => why,
        other => panic!("{other:?}"),
    };
    let text = text_of(&shape);
    assert_eq!(why(&text.replace("endsolid", "")), StlError::WrongLength);
    assert_eq!(why("solid a\nendsolid a"), StlError::WrongLength);
    assert_eq!(
        why(&text.replacen("vertex", "corner", 1)),
        StlError::WrongLength
    );
    assert_eq!(
        why(&text.replacen("6.000", "six", 1)),
        StlError::NoNumber("six".to_owned())
    );
    assert_eq!(why(&text.replacen("6.000", "nan", 1)), StlError::NotFinite);
    assert_eq!(
        why(&text.replacen("6.000", "1e300", 1)),
        StlError::NotFinite
    );
}

#[test]
fn items_that_share_material_are_found_and_bodies_of_one_may_touch() {
    let pair = |z: f64, build: &str| {
        let resources = format!(
            "<object id=\"1\" name=\"low\">{}</object><object id=\"2\" name=\"high\">{}</object>\
             <object id=\"3\"><components><component objectid=\"1\"/><component objectid=\"2\"/></components></object>",
            cube(),
            mesh_xml(&block([4.0; 3], [2.0, 2.0, z]))
        );
        overlapping(&read(&single("millimeter", &resources, build)))
    };
    let (one, two) = (
        "<item objectid=\"3\"/>",
        "<item objectid=\"1\"/><item objectid=\"2\"/>",
    );
    assert_eq!((pair(10.0, one), pair(10.0, two)), (vec![], vec![]));
    assert_eq!(
        (pair(9.9995, one), pair(9.9995, two)),
        (vec![], vec![(0, 1)])
    );
    assert_eq!(
        (pair(9.0, one), pair(9.0, two)),
        (vec![(0, 1)], vec![(0, 1)])
    );
}

/// Numbers that look random and are the same each time
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        // the steps of splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) % sides.max(1) as u64) as usize
    }
}

/// A few small changes: other bytes, a piece that is lost, repeated or moved, and words that mean something
fn garbled(data: &[u8], dice: &mut Dice) -> Vec<u8> {
    const WORDS: [&[u8]; 14] = [
        b"nan",
        b"inf",
        b"1e39",
        b"-0",
        b"4294967295",
        b"99999999999999999999",
        b"<object id=\"1\">",
        b"</mesh>",
        b"\"/>",
        b"&#0;",
        b"&lt;",
        b"<![CDATA[",
        b"\xff\xfe",
        b"\0\0\0\0",
    ];
    let mut out = data.to_vec();
    for _ in 0..=dice.roll(4) {
        let at = dice.roll(out.len());
        let end = (at + dice.roll(40)).min(out.len());
        match dice.roll(6) {
            0 if at < out.len() => out[at] = dice.roll(256) as u8,
            1 if at < out.len() => out[at] ^= 1 << dice.roll(8),
            2 => drop(out.drain(at..end)),
            3 => {
                let piece = out[at..end].to_vec();
                let to = dice.roll(out.len());
                out.splice(to..to, piece);
            }
            4 => drop(out.splice(at..end, WORDS[dice.roll(WORDS.len())].iter().copied())),
            _ => out.truncate(out.len() - dice.roll(out.len()).min(60)),
        }
    }
    out
}

/// Reads and judges a file that may be anything. Any answer is right that comes soon and without a panic
fn try_file(name: &str, data: &[u8], limits: &Limits, seen: &mut [usize; 3]) {
    let start = Instant::now();
    let outcome = catch_unwind(|| {
        let Ok(all) = read_bytes(data, name, limits) else {
            return 0;
        };
        assert!(!all.is_empty());
        let mut is_clean = true;
        for m in &all {
            assert!(m.mesh.count() > 0 && m.mesh.count() <= limits.triangles);
            let b = m.mesh.bounds();
            assert!(
                [b.low, b.high]
                    .iter()
                    .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
            );
            let r = m.mesh.report_within(1_000_000);
            match r.verdict() {
                Verdict::Clean(sound) => assert!(sound.volume() > 0.0 && sound.pieces() > 0),
                Verdict::Faulty(all) => assert!(!all.is_empty()),
                Verdict::NotChecked(_) => {}
            }
            is_clean &= r.is_clean();
        }
        overlapping(&all);
        if is_clean { 2 } else { 1 }
    });
    match outcome {
        Ok(kind) if start.elapsed() < Duration::from_secs(5) => seen[kind] += 1,
        other => {
            let kept = std::env::temp_dir().join(format!(
                "bloodcad-check-garbled-{}-{name}",
                std::process::id()
            ));
            std::fs::write(&kept, data).unwrap();
            panic!(
                "{} took {:?} and gave {other:?}",
                kept.display(),
                start.elapsed()
            );
        }
    }
}

/// How many garbled files of each kind are tried. `GARBLED=1000000` tries more
fn rounds() -> u64 {
    std::env::var("GARBLED").map_or(4000, |n| n.parse().expect("GARBLED is a number"))
}

#[test]
fn garbled_files_get_an_answer_and_never_a_panic() {
    let limits = Limits {
        bytes: 1_000_000,
        triangles: 2000,
        ..Limits::USUAL
    };
    let resources = format!(
        "<object id=\"1\" name=\"a\">{}</object><object id=\"2\"><components><component objectid=\"1\"/>\
         <component objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 20 0 0\"/></components></object>",
        mesh_xml(&wedge(0.0, 6.0))
    );
    let text = model("millimeter", &resources, "<item objectid=\"2\"/>");
    let settings = "<config><object id=\"2\"><part id=\"1\" subtype=\"normal_part\"><metadata key=\"name\" value=\"b\"/></part></object></config>";
    let files = |model: &str, settings: &str| {
        packed(&[
            ("3D/3dmodel.model", model),
            ("Metadata/model_settings.config", settings),
        ])
    };
    let (zip, stl, lines) = (
        files(&text, settings),
        file(&block([5.0; 3], [0.0; 3])),
        text_of(&wedge(0.0, 6.0)),
    );

    let mut seen = [[0; 3]; 4];
    for round in 0..rounds() {
        let mut dice = Dice(round);
        try_file("a.3mf", &garbled(&zip, &mut dice), &limits, &mut seen[0]);
        let garbled_text = garbled(text.as_bytes(), &mut dice);
        let garbled_settings = if round % 4 == 0 {
            garbled(settings.as_bytes(), &mut dice)
        } else {
            settings.into()
        };
        // the archive itself is sound here, so the damage reaches the XML
        let inner = files(
            &String::from_utf8_lossy(&garbled_text),
            &String::from_utf8_lossy(&garbled_settings),
        );
        try_file("a.3mf", &inner, &limits, &mut seen[1]);
        try_file("a.stl", &garbled(&stl, &mut dice), &limits, &mut seen[2]);
        try_file(
            "a.stl",
            &garbled(lines.as_bytes(), &mut dice),
            &limits,
            &mut seen[3],
        );
    }
    println!("refused, faulty and clean: {seen:?}");
    // each reader has to be reached far enough to matter
    for (kind, [refused, faulty, clean]) in seen.iter().enumerate() {
        assert!(*refused > 0 && *clean > 0, "kind {kind}: {seen:?}");
        assert!(kind == 0 || *faulty > 0, "kind {kind}: {seen:?}");
    }
}
