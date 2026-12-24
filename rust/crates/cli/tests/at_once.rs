//! Several commands on the same model file, some of which are killed. The model
//! `proofs/models/replace` has the same steps

use std::fmt::Write as _;
use std::fs;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

/// A long model, whose first lines are not laid out as `fmt` does
fn untidy() -> String {
    let mut text = String::from("//! A block\n\nfn build() -> Result<Design> {\n");
    text.push_str(
        "  let block   = box(width: 20mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?\n",
    );
    for i in 0..4000 {
        writeln!(text, "    // line {i}").unwrap();
    }
    text.push_str("    design(parts: [part(\"block\", block)?], requirements: [])\n}\n");
    text
}

#[test]
fn a_model_that_several_commands_lay_out_is_whole_at_every_moment() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("block.bcad");
    let start = || -> Child {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bloodcad"));
        command
            .args(["fmt", "block.bcad"])
            .current_dir(folder.path());
        command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let untidy = untidy();
    fs::write(&path, &untidy).unwrap();
    assert!(start().wait().unwrap().success());
    let tidy = fs::read_to_string(&path).unwrap();
    assert_ne!(tidy, untidy);

    let (mut left, mut old) = (0, 0);
    for round in 0..30 {
        fs::write(&path, &untidy).unwrap();
        let mut all = [start(), start(), start()];
        thread::sleep(Duration::from_micros(200 * round));
        all[0].kill().unwrap();
        while all.iter_mut().any(|own| own.try_wait().unwrap().is_none()) {
            let now = fs::read_to_string(&path).unwrap();
            assert!(now == tidy || now == untidy, "it is half");
            old += usize::from(now == untidy);
        }
        // the one that was killed may leave its own file, and keeps nobody else from the model
        assert!(all[1..].iter_mut().all(|own| own.wait().unwrap().success()));
        assert_eq!(fs::read_to_string(&path).unwrap(), tidy);
        for file in fs::read_dir(folder.path()).unwrap() {
            let file = file.unwrap();
            if file.file_name() != "block.bcad" {
                assert!(
                    file.file_name()
                        .to_string_lossy()
                        .contains(&all[0].id().to_string())
                );
                fs::remove_file(file.path()).unwrap();
                left += 1;
            }
        }
    }
    println!("{left} of 30 killed commands left a file, and {old} looks came before the end");
    assert!(old > 0);
}
