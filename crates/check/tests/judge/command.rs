//! What the program prints and how it ends, which scripts rely on

use std::fs::write;
use std::io::{Write as _, pipe};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::shapes::{Shape, all, block, cavity, file, moved};

/// The exit status, what was printed and what was complained about
fn run(folder: &Path, args: &[&str], input: &[u8]) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_feruscad-check"))
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    // a program that ends before it reads its input closes it, which is fine
    let _ = child
        .stdin
        .take()
        .expect("the input is open")
        .write_all(input);
    let out = child.wait_with_output().expect("the program ends");
    let text = |b: Vec<u8>| String::from_utf8(b).expect("the program prints text");
    (
        out.status.code().expect("the program ends by itself"),
        text(out.stdout),
        text(out.stderr),
    )
}

#[test]
fn a_reader_that_leaves_early_gets_the_status_of_the_answer() {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    let at = folder.path();
    write(at.join("cube.stl"), file(&block([10.0; 3], [0.0; 3]))).expect("it can be written");
    write(at.join("right.txt"), "bodies 1").expect("it can be written");
    write(at.join("wrong.txt"), "bodies 2").expect("it can be written");
    let cases: [(&[&str], i32); 7] = [
        (&["--help"], 0),
        (&["facts", "--help"], 0),
        (&["facts", "--kinds"], 0),
        (&["cube.stl"], 0),
        (&["cube.stl", "cube.stl", "0.1"], 0),
        (&["facts", "cube.stl", "right.txt"], 0),
        (&["facts", "cube.stl", "wrong.txt"], 1),
    ];
    for (args, status) in cases {
        // the other end is closed before the program begins
        let (reader, writer) = pipe().expect("a pipe can be made");
        drop(reader);
        let out = Command::new(env!("CARGO_BIN_EXE_feruscad-check"))
            .args(args)
            .current_dir(at)
            .stdout(writer)
            .output()
            .expect("the program starts");
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!((out.status.code(), &*said), (Some(status), ""), "{args:?}");
    }
}

#[test]
fn the_exit_status_tells_sound_from_wrong_and_from_not_measured() {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    let at = folder.path();
    let cube = block([10.0; 3], [0.0; 3]);
    for (name, data) in [
        ("cube.stl", file(&cube)),
        ("open.stl", file(&cube[1..])),
        ("wide.stl", file(&block([10.5, 10.0, 10.0], [0.0; 3]))),
        ("right.txt", b"bodies 1".to_vec()),
        ("wrong.txt", b"bodies 2".to_vec()),
        ("bad.txt", b"bodies".to_vec()),
        ("bytes.txt", b"\xff\xfe".to_vec()),
    ] {
        write(at.join(name), data).expect("the folder can be written");
    }
    let cases: [(&[&str], i32, &str, &str); 21] = [
        (&["cube.stl"], 0, "12 triangles, 1 parts, euler 2, ", ""),
        (&["open.stl"], 1, " 3 bad edges, ", ""),
        (&["none.stl"], 1, "", "check: cannot read none.stl\n"),
        (&["cube.stl", "wide.stl", "0.6"], 0, "second to first: ", ""),
        (
            &["cube.stl", "wide.stl", "0.4"],
            1,
            "largest 0.50000 mm",
            "",
        ),
        (&["cube.stl", "wide.stl", "near"], 2, "", "usage: "),
        (&["cube.stl", "wide.stl", "nan"], 2, "", "usage: "),
        (&["cube.stl", "wide.stl", "inf"], 2, "", "usage: "),
        (&["cube.stl", "wide.stl", "0.6", "1e999"], 2, "", "usage: "),
        (&["parts", "."], 1, "", "check: cannot read "),
        (&[], 2, "", "usage: "),
        (&["--help"], 0, "usage: ", ""),
        (
            &["facts", "cube.stl", "right.txt"],
            0,
            "all 2 facts hold\n",
            "",
        ),
        (
            &["facts", "cube.stl", "wrong.txt"],
            1,
            "1 of 2 facts do not hold\n",
            "",
        ),
        (
            &["facts", "cube.stl", "bad.txt"],
            2,
            "",
            "\n\nnothing was measured\n",
        ),
        (
            &["facts", "cube.stl", "bytes.txt"],
            2,
            "",
            "check: bytes.txt is not a text file\n",
        ),
        (
            &["facts", "cube.stl", "none.txt"],
            2,
            "",
            "check: cannot read none.txt\n",
        ),
        (
            &["facts", "none.stl", "right.txt"],
            2,
            "",
            "check: cannot read none.stl\n",
        ),
        (
            &["facts", "cube.stl", "-"],
            0,
            "\nok      1 volume 1000\n",
            "",
        ),
        (&["facts", "--kinds"], 0, "| `bodies N` |", ""),
        (
            &["facts", "cube.stl"],
            2,
            "",
            "usage: feruscad-check facts ",
        ),
    ];
    for (args, status, said, complaint) in cases {
        let (got, out, err) = run(at, args, b"volume 1000");
        assert_eq!(got, status, "{args:?}\n{out}{err}");
        assert!(
            out.contains(said) && err.contains(complaint),
            "{args:?}\n{out}{err}"
        );
        // nothing is printed where nothing was looked at, and nothing is complained about where something was
        assert_eq!(
            (out.is_empty(), err.is_empty()),
            (said.is_empty(), complaint.is_empty()),
            "{args:?}\n{out}{err}"
        );
    }
}

#[test]
fn material_on_the_wrong_side_and_sealed_hollows_are_told() {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    let block = |size: f64, at: f64| block([size; 3], [at; 3]);
    let cavity = |size: f64, at: f64| cavity([size; 3], [at; 3]);
    let upset = |n: u64| {
        format!("inside out: {n} of the closed surfaces face inward with no material around them")
    };
    let whole = "inside out: the triangles face inward, so the material is outside".to_owned();
    let note = |n: u64| format!("note: sealed hollows inside: {n}");
    let cases: [(&str, Shape, i32, Option<String>); 9] = [
        ("sound", block(10.0, 0.0), 0, None),
        ("whole", cavity(10.0, 0.0), 1, Some(whole)),
        (
            "hollow",
            all(&[block(10.0, 0.0), cavity(2.0, 3.0)]),
            0,
            Some(note(1)),
        ),
        (
            "two hollows",
            all(&[block(10.0, 0.0), cavity(2.0, 1.0), cavity(2.0, 6.0)]),
            0,
            Some(note(2)),
        ),
        // the volume of both together is still above zero, so only a look beside the small one tells
        (
            "beside",
            all(&[block(10.0, 0.0), cavity(2.0, 20.0)]),
            1,
            Some(upset(1)),
        ),
        (
            "loose in a hollow",
            all(&[block(10.0, 0.0), cavity(8.0, 1.0), block(3.0, 3.0)]),
            0,
            Some(note(1)),
        ),
        (
            "upset in a hollow",
            all(&[block(10.0, 0.0), cavity(8.0, 1.0), cavity(3.0, 3.0)]),
            1,
            Some(upset(1)),
        ),
        (
            "hollow in a loose one",
            all(&[
                block(10.0, 0.0),
                cavity(8.0, 1.0),
                block(6.0, 2.0),
                cavity(2.0, 4.0),
            ]),
            0,
            Some(note(2)),
        ),
        (
            "far away and turned",
            moved(
                &all(&[block(10.0, 0.0), cavity(2.0, 3.0), cavity(2.0, 20.0)]),
                |[x, y, z]| [0.6 * x - 0.8 * y + 900.0, 0.8 * x + 0.6 * y - 700.0, z],
            ),
            1,
            Some(upset(1)),
        ),
    ];
    for (name, shape, status, line) in cases {
        write(folder.path().join("part.stl"), file(&shape)).expect("the folder can be written");
        let (ended, out, _) = run(folder.path(), &["part.stl"], b"");
        let told: Vec<&str> = out.lines().skip(1).collect();
        assert_eq!(ended, status, "{name}: {out}");
        assert_eq!(told, line.as_slice(), "{name}");
    }
}

#[test]
fn a_triangle_with_two_corners_at_one_place_is_flat_and_no_hollow() {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    let needle = vec![[[20.0; 3], [20.0; 3], [20.0, 20.0, 30.0]]];
    let shape = all(&[block([10.0; 3], [0.0; 3]), needle]);
    write(folder.path().join("part.stl"), file(&shape)).expect("the folder can be written");
    let (ended, out, _) = run(folder.path(), &["part.stl"], b"");
    assert_eq!(ended, 1, "{out}");
    assert!(out.contains(" 1 flat") && !out.contains("hollows"), "{out}");
}

#[test]
fn bodies_of_one_file_that_share_material_without_a_crossing_are_told() {
    let folder = tempfile::tempdir().expect("there is room for a folder");
    let base = || block([10.0; 3], [0.0; 3]);
    let shared = |at: &str| format!("overlapping: two of its bodies share material, as at {at}");
    // the sides of the second block stay in line with those of the first
    let on_top = |z: f64| all(&[base(), block([10.0; 3], [0.0, 0.0, z])]);
    let within = all(&[base(), block([2.0; 3], [4.0; 3])]);
    let cases = [
        ("within", within, 1, Some(shared("4.000, 4.660, 5.320"))),
        (
            "beside",
            all(&[base(), block([2.0; 3], [14.0; 3])]),
            0,
            None,
        ),
        // up to 0.0004 mm nobody can tell it from rounding
        ("hardly sunk in", on_top(9.9998), 0, None),
    ];
    for (name, shape, status, line) in cases {
        write(folder.path().join("part.stl"), file(&shape)).expect("the folder can be written");
        let (ended, out, _) = run(folder.path(), &["part.stl"], b"");
        let told: Vec<&str> = out.lines().skip(1).collect();
        assert_eq!(ended, status, "{name}: {out}");
        assert_eq!(told, line.as_slice(), "{name}");
    }
    write(folder.path().join("part.stl"), file(&on_top(9.9995)))
        .expect("the folder can be written");
    let (ended, out, _) = run(folder.path(), &["part.stl"], b"");
    assert_eq!(ended, 1, "{out}");
    assert!(
        out.contains(" 0 crossing") && out.contains(&shared("")),
        "{out}"
    );
}
