//! A small archive made here goes the whole way to a snapshot, and changes to it are told

use feruscad_filaments::Catalog;
use feruscad_filaments_update::{Changes, Made, make};
use flate2::{Compression, write::GzEncoder};
use tar::{Builder, EntryType, Header};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const QUOTE: &str = "Tensile strength (X-Y) 49.8 ± 0.4 MPa";

/// The files of a database with one product, with `edit` done to each of them
fn archive(edit: impl Fn(&str, String) -> Option<(String, String)>) -> Vec<u8> {
    let value = format!(
        r#"{{"property":"tensile_strength","direction":"XY","value":49.8,"plus_minus":0.4,"unit":"MPa","standard":null,"specimen":{{"process":"printed"}},"source_type":"primary","source_url":"https://example.com/sheet.pdf","source_quote":"{QUOTE}","retrieved":"2026-12-18"}}"#
    );
    let files = [
        ("LICENSE", "the licence".to_string()),
        ("ofd/run.py", "raise SystemExit('never run')".into()),
        ("data/lite/brand.json", r#"{"id":"lite","name":"Lite","uuid":"b","parent_brand":"big"}"#.into()),
        ("data/big/brand.json", r#"{"id":"big","name":"Big","uuid":"c"}"#.into()),
        ("data/lite/PLA/material.json", r#"{"material":"PLA"}"#.into()),
        (
            "data/lite/PLA/pro/filament.json",
            format!(
                r#"{{"uuid":"p1","id":"pro","name":"PLA Pro","density":1.23,"diameter_tolerance":0.02,"min_print_temperature":190,"mechanical":[{value}]}}"#
            ),
        ),
        (
            "data/lite/PLA/pro/black/variant.json",
            r##"{"uuid":"v1","id":"black","name":"Black","color_hex":"#000000","traits":{"glow":false,"matte":true}}"##.into(),
        ),
        (
            "data/lite/PLA/pro/black/sizes.json",
            r#"[{"uuid":"s1","filament_weight":1000,"diameter":1.75,"gtin":"0012"},{"uuid":"s2","filament_weight":3000,"diameter":1.75}]"#.into(),
        ),
    ];
    let mut tar = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let comment = format!("52 comment={COMMIT}\n");
    append(
        &mut tar,
        "pax_global_header",
        comment.as_bytes(),
        EntryType::XGlobalHeader,
    );
    for (path, text) in files {
        if let Some((path, text)) = edit(path, text) {
            append(
                &mut tar,
                &format!("database-{COMMIT}/{path}"),
                text.as_bytes(),
                EntryType::Regular,
            );
        }
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn append(tar: &mut Builder<GzEncoder<Vec<u8>>>, path: &str, bytes: &[u8], kind: EntryType) {
    let mut header = Header::new_ustar();
    header.set_entry_type(kind);
    header.set_size(bytes.len() as u64);
    header.set_mode(0o644);
    tar.append_data(&mut header, path, bytes).unwrap();
}

fn plain() -> Made {
    make(&archive(|path, text| Some((path.into(), text)))).unwrap()
}

/// The archive with a text of its files replaced
fn edited(from: &str, to: &str) -> Vec<u8> {
    archive(|path, text| Some((path.replace(from, to), text.replace(from, to))))
}

#[test]
fn an_archive_becomes_the_same_bytes_each_time() {
    let (one, two) = (plain(), plain());
    assert_eq!(one.snapshot, two.snapshot);
    assert_eq!(one.pin, two.pin);
    assert_eq!(
        (one.pin.commit.as_str(), one.licence.as_str()),
        (COMMIT, "the licence")
    );
    let line = one.snapshot.lines().nth(1).unwrap();
    assert_eq!(
        line,
        format!(
            r#"{{"path":"lite/PLA/pro","uuid":"p1","maker":{{"id":"lite","name":"Lite","parent":"Big"}},"line":"PLA Pro","material":"PLA","density":1.23,"nozzle":{{"min":190}},"variants":[{{"id":"black","uuid":"v1","name":"Black","traits":["matte"],"skus":[{{"grams":1000.0,"diameter":1.75,"gtin":"0012"}}]}}],"mechanical":[{{"property":"tensile_strength","direction":"XY","value":49.8,"plus_minus":0.4,"unit":"MPa","specimen":{{"process":"printed"}},"source_type":"primary","source_url":"https://example.com/sheet.pdf","source_quote":"{QUOTE}","retrieved":"2026-12-18"}}]}}"#
        )
    );
}

#[test]
fn a_strange_archive_is_refused_with_the_file() {
    let refused = |from: &str, to: &str| format!("{:#}", make(&edited(from, to)).err().expect(to));
    // a value for one color, which this program would otherwise lose without a word
    let of_color = refused(r#""color_hex""#, r#""mechanical":[],"color_hex""#);
    assert!(
        of_color.contains("black/variant.json") && of_color.contains("mechanical"),
        "{of_color}"
    );
    let not_quoted = refused(r#""value":49.8"#, r#""value":59.8"#);
    assert!(
        not_quoted.contains("59.8 ± 0.4 MPa does not stand in its quote"),
        "{not_quoted}"
    );
    let spread = refused(r#""plus_minus":0.4"#, r#""plus_minus":0.5"#);
    assert!(spread.contains("does not stand in its quote"), "{spread}");
    let unit = refused(r#""unit":"MPa""#, r#""unit":"bar""#);
    assert!(
        unit.contains("pro/filament.json") && unit.contains("unknown variant `bar`"),
        "{unit}"
    );
    let lost =
        archive(|path, text| (!path.ends_with("pro/filament.json")).then(|| (path.into(), text)));
    let lost = format!("{:#}", make(&lost).err().unwrap());
    assert!(lost.contains("has variants and no filament.json"), "{lost}");
    assert!(make(&archive(|_, _| None)).is_err());
    let mut cut = archive(|path, text| Some((path.into(), text)));
    cut.truncate(cut.len() / 2);
    assert!(make(&cut).is_err());
}

fn changes(from: &str, to: &str) -> Changes {
    let new = make(&edited(from, to)).unwrap();
    let [old, new] = [plain(), new].map(|made| Catalog::read(&made.snapshot).unwrap());
    Changes::between(&old, &new)
}

#[test]
fn a_changed_number_is_told_apart_from_the_rest() {
    assert_eq!(changes("nothing", "nothing"), Changes::default());

    let value = changes("49.8", "52.1");
    assert_eq!(
        value.changed_values,
        ["lite/PLA/pro: strength in a pull, along the layers, 49.8 ± 0.4 MPa -> 52.1 ± 0.4 MPa"]
    );
    let source = changes("sheet.pdf", "sheet-2.pdf");
    assert_eq!(source.changed_values.len(), 1);
    assert!(
        source.changed_values[0].ends_with("same number, other source or bars"),
        "{source}"
    );
    // the other direction is another test: the old one is gone, and the new one is new
    let turned = changes(r#""direction":"XY""#, r#""direction":"Z""#);
    assert!(turned.changed_values[0].contains("along the layers, was 49.8 ± 0.4 MPa and is gone"));
    assert_eq!(
        turned.new_values,
        ["lite/PLA/pro: strength in a pull, across the layers, 49.8 ± 0.4 MPa"]
    );

    // the folder has another id than the file in it
    let apart = make(&edited("PLA/pro", "PLA/pro+")).err().unwrap();
    assert!(apart.to_string().contains("calls itself pro"), "{apart:#}");
}

#[test]
fn moved_and_lost_products_are_told() {
    let ids = changes(r#""p1""#, r#""p2""#);
    assert_eq!(ids.moved, ["lite/PLA/pro p1 -> lite/PLA/pro p2"]);
    assert!(
        ids.changed_values.is_empty() && ids.gone.is_empty(),
        "{ids}"
    );
    let merged = changes(r#""uuid":"p1""#, r#""uuid":"p2","moved_from":["p1"]"#);
    assert_eq!(merged.moved.len(), 1);
    let tags = changes(r#""matte":true"#, r#""glow":true"#);
    assert_eq!(tags.described, ["lite/PLA/pro: variants"]);

    let old = plain();
    let empty = Catalog::write(COMMIT, "", Vec::new());
    let gone = Changes::between(
        &Catalog::read(&old.snapshot).unwrap(),
        &Catalog::read(&empty).unwrap(),
    );
    assert_eq!(gone.gone, ["lite/PLA/pro"]);
    assert_eq!(gone.changed_values.len(), 1);
}

#[test]
fn coverage_cli_accepts_edition_flag_and_refuses_unknown_edition() {
    let bin = env!("CARGO_BIN_EXE_filaments-update");
    let ok = std::process::Command::new(bin)
        .args([
            "coverage",
            "overture/PETG/petg",
            "black",
            "--edition",
            "Version 5.2",
        ])
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let out = String::from_utf8(ok.stdout).unwrap();
    assert!(
        out.contains("Version 5.2")
            && out.contains("15.7 MPa at the careful end")
            && out.contains("not of the chosen edition")
            && !out.contains("Values that do not go together"),
        "{out}"
    );

    let bad = std::process::Command::new(bin)
        .args([
            "coverage",
            "overture/PETG/petg",
            "black",
            "--edition",
            "Version 5.1",
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(err.contains("has no edition \"Version 5.1\""), "{err}");
}
