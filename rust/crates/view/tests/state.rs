//! The state of the page of the 3D viewer, which `state.test.mjs` looks at in Node

use std::process::Command;

#[test]
fn the_state_of_the_page_is_right() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/state.test.mjs");
    let Ok(out) = Command::new("node").args(["--test", file]).output() else {
        println!("there is no Node here, so nobody looked at the state of the page");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("pass 11") && said.contains("fail 0"),
        "{said}"
    );
}
