//! Lists of facts that cannot be read, and files of all kinds

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use std::time::Instant;

use bloodcad_check::{BadFacts, Model, kinds};
use rayon::prelude::*;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::asking::{ask, cup, expect_told, shifted, told, wrongs};
use crate::dice::{Dice, rounds};
use crate::shapes::{P, block, file};

/// Why the lines about these parts cannot be read
#[track_caller]
fn refused(parts: &[&str], lines: &str) -> BadFacts {
    let parts = parts.iter().enumerate();
    let parts = parts.map(|(i, name)| {
        (
            (*name).to_owned(),
            points(&block([1.0; 3], [2.0 * i as f64, 0.0, 0.0])),
        )
    });
    let model = Model::from_corners(parts.collect()).expect("every block has an area");
    model.measure(lines).expect_err("the lines cannot be read")
}

fn points(shape: &[[P; 3]]) -> Vec<[bloodcad_check::Point; 3]> {
    shape
        .iter()
        .map(|t| t.map(|[x, y, z]| bloodcad_check::Point::new(x, y, z)))
        .collect()
}

#[test]
fn a_line_that_cannot_be_read_stops_everything_with_its_place_and_a_right_one() {
    let got = told(
        &[("cup", cup())],
        "bodies 1\nhole 8 at 0 0 # by its width\n\n  size 20 20",
    );
    let whole = "line 2 of the facts: here comes the outline: `d` with a diameter, `r` with a radius, `rect`, `slot`, `hex` or `ellipse`, but there is `8`
    hole 8 at 0 0 # by its width
         ^
right is, for example:
    hole d 4.4 at +-26 -51.5, +-26 26 from 5.4 to 26.6 through

line 4 of the facts: here comes z of the size, a number, but the line ends
      size 20 20
                ^
right is, for example:
    size 64 90 16";
    assert_eq!(got, whole);
    let list = [
        ("", "there are no facts here"),
        ("# nothing yet", "there are no facts here"),
        ("within 0.05", "there are no facts here"),
        (
            "holes 3",
            "there is no fact `holes`. There is part, body, within, bounds",
        ),
        ("part lid\nbodies 1", "there is no part `lid`. There is cup"),
        ("part cup", "no fact follows this heading"),
        ("size 20 20 12mm", "`12mm` is no number"),
        (
            "within 1%",
            "A share stands only behind `within` at the end of a `volume` or `cut` line",
        ),
        (
            "size 20 20 12 13",
            "`size` does not take `13` here. After it may come: within",
        ),
        (
            "bodies 1.5",
            "the number of bodies is a whole number from 0 up",
        ),
        ("bounds 10 10 12 to 0 0 0", "the lowest corner comes first"),
        ("volume 10 to 5", "the smaller number comes first"),
        ("volume min 5 within 1%", "so `within` cannot follow"),
        (
            "volume 1 within inf%",
            "a tolerance lies above 0% and below 100%",
        ),
        (
            "volume 1 within 100%",
            "a tolerance lies above 0% and below 100%",
        ),
        (
            "size 1 2 3 within 1%",
            "a length has its tolerance in mm, not in %",
        ),
        (
            "hole d 8 at 0 0 6",
            "has two numbers, x and y, and here are 3",
        ),
        ("hole d 8 at 0 0 from 3", "here comes `to`"),
        ("hole d 8 at 0 0 at 1 1", "`at` stands here twice"),
        ("hole d 8 at 0 0 flat", "this needs `from` and `to`"),
        ("hole d 8", "here comes `at` with a place"),
        ("hole d 8 at 0 0 deep 9", "`hole` does not take `deep` here"),
        (
            "hole rect 8 4 at 0 0 0 along 1 0 1",
            "`wide X Y Z` has to say",
        ),
        (
            "hole rect 8 4 corner 3 at 0 0",
            "more than half of the shorter side",
        ),
        (
            "hole d 8 at 0 0 grown -4",
            "nothing is left of this outline",
        ),
        (
            "post d 8 at 0 0 through",
            "`post` does not take `through` here",
        ),
        ("solid at 0 0 from 0 to out", "`out` is only for `air`"),
        ("solid at 0 0", "here comes `from`"),
        ("solid at 0 0 1 within 1", "a single place has no tolerance"),
        ("face at 0 0 3 facing 0 0 0", "a direction cannot be 0 0 0"),
        (
            "face at 0 0 3 facing +-1 0 0",
            "`+-` in a direction follows that of the place",
        ),
        ("edge 2 at 10 0 12", "here comes `round` with a radius"),
        ("cut 6 area 5", "here comes `x`, `y` or `z`"),
        ("cut z 6", "at least one of `area`"),
        ("wall 3", "here comes `at` with a place in the wall"),
        ("hole d 8 at 5 0 times 3", "after `times 3` comes `step`"),
        (
            "hole d 8 at 5 0 times 3 step 1",
            "a step has as many numbers as the place",
        ),
        ("hole d 8 at 5 0 times 3 step +-15 0", "a step goes one way"),
        (
            "hole d 8 at 0 0 through ring",
            "a `ring` has something in its middle",
        ),
        (
            "hole d 8 at 0 0 from 3 to 3",
            "the start and the end are the same height",
        ),
        (
            "hole d 8 at 0 0 0 along 1 0 1 from 3 to 3",
            "the start and the end are the same height",
        ),
        ("thread d 8 at 0 0 from 1 to 5", "a thread has `rise`"),
        (
            "thread r 10 rise 10 wide 3 at 0 0 from 0 to 6",
            "a ridge cannot be told from a flat ring on so short a way. From start to end it takes at least 8.833 mm",
        ),
        (
            "thread r 10 rise 10 wide 3 at 0 0 from 0 to 50 turns 0.1",
            "so few turns cannot be told from a flat ring. It takes at least 0.25",
        ),
        ("teeth 9 d 8 at 0 0 from 1 to 5 left", "`left` needs `lean`"),
        ("gap cup pin 1", "`gap` needs two parts"),
        ("free cup turn 90 around z 0 0", "`free` needs two parts"),
        ("body cup at 7 0 6", "there is a part `cup` already"),
        ("part \"cup", "this quote has no end"),
    ];
    for (line, said) in list {
        let got = refused(&["cup"], line).to_string();
        assert!(
            got.starts_with("line ") && got.contains(said),
            "{line}\n  {got}"
        );
    }
}

#[test]
fn a_list_that_asks_too_much_is_refused_and_not_begun() {
    for (line, said) in [
        (
            "solid at 0 0 0 times 1000000 step 0 0 1 times 1000000 step 0 1 0",
            "a line repeats from 1 to 10000 times",
        ),
        ("post rect 100000 1 at 0 0", "an outline is at most"),
        ("post d 1000000000 at 0 0", "an outline is at most"),
        (
            "bodies 99999999999999999999",
            "the number of bodies is a whole number from 0 up",
        ),
    ] {
        let got = refused(&["cup"], line).to_string();
        assert!(got.contains(said), "{line}\n  {got}");
    }
    // brackets in brackets take room on the stack
    let deep = format!("volume {}1{}", "(".repeat(100_000), ")".repeat(100_000));
    assert_eq!(refused(&["cup"], &deep).all().count(), 1);
    // all bad lines come at once, with their numbers
    let many = refused(&["cup"], &"volume\n".repeat(1000));
    assert_eq!(
        many.all().map(|b| b.line).collect::<Vec<_>>(),
        (1..=1000).collect::<Vec<_>>()
    );
}

#[test]
fn a_movement_takes_each_limit_once() {
    let parts = [
        ("a", block([1.0; 3], [0.0; 3])),
        ("b", block([1.0; 3], [11.0, 0.0, 0.0])),
    ];
    for line in [
        "free a slide 1 0 0 min 20 min 0",
        "gap a b 10 within 0.1 within 9",
        "stopped a slide 20 0 0 after 5 after 10",
    ] {
        expect_told(&parts, line, &["stands here twice"]);
    }
}

/// The answer about one file with this name
fn measured(name: &str, data: &[u8], lines: &str) -> String {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    let path = folder.path().join(name);
    std::fs::write(&path, data).expect("the folder can be written");
    ask(&path, lines)
}

fn mesh_text(shape: &[[P; 3]]) -> String {
    let mut out = "<mesh><vertices>".to_owned();
    for [x, y, z] in shape.iter().flatten() {
        let _ = write!(out, r#"<vertex x="{x}" y="{y}" z="{z}"/>"#);
    }
    out.push_str("</vertices><triangles>");
    for k in 0..shape.len() {
        let _ = write!(
            out,
            r#"<triangle v1="{}" v2="{}" v3="{}"/>"#,
            3 * k,
            3 * k + 1,
            3 * k + 2
        );
    }
    out + "</triangles></mesh>"
}

fn packed(model: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("3D/3dmodel.model", SimpleFileOptions::default())
        .expect("the archive is new");
    zip.write_all(model.as_bytes())
        .expect("there is room in memory");
    zip.finish().expect("the archive is whole").into_inner()
}

#[test]
fn files_of_all_kinds_are_read_and_what_cannot_be_read_is_refused() {
    let cube = block([10.0; 3], [0.0; 3]);
    let mut text = "solid a\n".to_owned();
    for t in &cube {
        text.push_str("facet normal 0 0 0\nouter loop\n");
        for [x, y, z] in t {
            let _ = writeln!(text, "vertex {x} {y} {z}");
        }
        text.push_str("endloop\nendfacet\n");
    }
    text.push_str("endsolid a\n");
    let mesh = mesh_text(&cube);
    // two copies of one mesh in inches, the second one mirrored and moved, and a support that is no part
    let model = format!(
        r#"<model unit="inch" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" name="left">{mesh}</object><object id="2" name="right">{mesh}</object><object id="3" type="support">{mesh}</object></resources><build><item objectid="1"/><item objectid="2" transform="-1 0 0 0 1 0 0 0 1 30 0 0"/><item objectid="3"/></build></model>"#
    );
    let archive = packed(&model);
    let lines = "part left
bounds 0 0 0 to 254 254 254
part right
bounds 508 0 0 to 762 254 254
volume 254*254*254
gap left right 254";
    let open = &cube[..11];
    let cases: [(&str, &[u8], &str, &str); 7] = [
        (
            "a.stl",
            text.as_bytes(),
            "bounds 0 0 0 to 10 10 10\nvolume 1000",
            "\nall 3 facts hold\n",
        ),
        ("a.3mf", &archive, lines, "\nall 6 facts hold\n"),
        (
            "a.3mf",
            &archive[..200],
            "bodies 1",
            "this is no 3MF file, or it is cut short",
        ),
        (
            "a.stl",
            &text.as_bytes()[..300],
            "bodies 1",
            "a.stl is not an STL file, or it is cut short",
        ),
        (
            "a.stl",
            b"hello",
            "bodies 1",
            "a.stl is not an STL file, or it is cut short",
        ),
        (
            "a.stl",
            &file(open),
            "bodies 1",
            "FAIL      a: closed and clean",
        ),
        (
            "a.stl",
            &file(&[[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]]),
            "bodies 1",
            "without any area",
        ),
    ];
    for (name, data, lines, said) in cases {
        let got = measured(name, data, lines);
        assert!(got.contains(said), "there is no `{said}` in\n{got}");
    }
    assert_eq!(
        wrongs(&[("a", open.to_vec())], "bodies 1"),
        "it is not closed, with 3 edges that do not join two triangles|a has open edges, so nothing can be measured on it"
    );
}

/// Every kind of line with its example, out of the table
fn examples() -> Vec<(String, String)> {
    kinds()
        .lines()
        .filter(|l| l.starts_with("| `") && l.matches(" | ").count() == 2)
        .filter_map(|l| {
            let cells: Vec<&str> = l
                .trim_matches('|')
                .split(" | ")
                .map(|c| c.trim().trim_matches('`'))
                .collect();
            Some((cells[0].split(' ').next()?.to_owned(), cells[2].to_owned()))
        })
        .collect()
}

#[test]
fn the_table_of_kinds_shows_lines_that_can_be_read() {
    let names = [
        "bottom",
        "top",
        "worm",
        "wheel",
        "lid",
        "a",
        "b",
        "lever-frame",
        "c",
    ];
    let far = |i: usize| shifted(&block([1.0; 3], [0.0; 3]), [5.0 * i as f64, 0.0, 0.0]);
    let rows = examples();
    assert_eq!(rows.len(), 25);
    for (name, example) in &rows {
        // an example may be a heading, or need one
        let lines = match name.as_str() {
            "part" => format!("{example}\nvolume 1"),
            "within" => format!("part a\n{example}\nbodies 1"),
            _ => format!("part a\nbodies 1\n{example}"),
        };
        let parts = names
            .iter()
            .enumerate()
            .map(|(i, n)| ((*n).to_owned(), points(&far(i))))
            .collect();
        let model = Model::from_corners(parts).expect("every block has an area");
        let judged = model.measure(&lines).unwrap_or_else(|bad| panic!("{bad}"));
        assert!(judged.count > names.len(), "{example}");
        assert!(example.starts_with(name), "{example}");
    }
}

/// A line with some of its words or letters replaced, left out or doubled
fn garbled(line: &str, dice: &mut Dice) -> String {
    const STRAY: [&str; 30] = [
        "at",
        "from",
        "to",
        "within",
        "1%",
        "+-3",
        "times",
        "9999",
        "step",
        "around",
        "z",
        "out",
        "-",
        "0",
        "along",
        "1000",
        "2*",
        "(1",
        "min",
        "arc",
        "up",
        "\"",
        "0.5",
        "turned",
        "999999999",
        "-0",
        "0.0000001",
        "1/0",
        "\u{fffd}",
        ",",
    ];
    let mut words: Vec<String> = line.split(' ').map(str::to_owned).collect();
    for _ in 0..=dice.roll(4) {
        let (i, j) = (dice.roll(words.len()), dice.roll(words.len()));
        match dice.roll(6) {
            0 if words.len() > 1 => drop(words.remove(i)),
            1 => words.insert(i, words[j].clone()),
            2 => words.swap(i, j),
            3 => words[i] = STRAY[dice.roll(STRAY.len())].to_owned(),
            4 => words.insert(i, STRAY[dice.roll(STRAY.len())].to_owned()),
            _ => words[i] = words[i].chars().filter(|_| dice.roll(3) > 0).collect(),
        }
    }
    words.join(" ")
}

#[test]
fn garbled_lines_get_an_answer_and_never_a_panic() {
    let names = ["a", "b", "lid", "worm", "wheel"];
    let parts = || {
        let at = |i: usize| [7.0 * i as f64 - 14.0, -3.0, 0.0];
        names
            .iter()
            .enumerate()
            .map(|(i, n)| ((*n).to_owned(), points(&block([6.0; 3], at(i)))))
            .collect()
    };
    let rows = examples();
    let read: u64 = (0..rounds())
        .into_par_iter()
        .map(|round| {
            let mut dice = Dice(round);
            let line = garbled(&rows[dice.roll(rows.len())].1, &mut dice);
            let model = Model::from_corners(parts()).expect("every block has an area");
            let start = Instant::now();
            let judged = model.measure(&format!("part a\nbodies 1\n{line}\nbodies 1"));
            let took = start.elapsed();
            assert!(took.as_secs() < 20, "this takes {took:?}: {line}");
            match judged {
                Ok(judged) => {
                    assert!(
                        judged.count > names.len() && judged.missed.len() <= judged.count,
                        "{line}"
                    );
                    1
                }
                Err(bad) => {
                    assert!(bad.all().all(|b| b.at <= b.text.len()), "{line}");
                    0
                }
            }
        })
        .sum();
    // both happen, so the lines are neither all sound nor all nonsense
    let refused = rounds() - read;
    assert!(
        read > rounds() / 50 && refused > rounds() / 10,
        "{read} were read and {refused} refused"
    );
}
