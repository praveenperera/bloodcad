//! What the program prints and how it ends, which scripts rely on

use std::fs::write;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::shapes::{block, file};

/// The exit status, what was printed and what was complained about
fn run(folder: &Path, args: &[&str], input: &[u8]) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bloodcad-check"))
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
    let cases: [(&[&str], i32, &str, &str); 19] = [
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
            "usage: bloodcad-check facts ",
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
