//! The state of the page of the 3D viewer, which `state.test.mjs` looks at in Node

use std::process::Command;

#[test]
fn the_state_of_the_page_is_right() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/state.test.mjs");
    let Ok(out) = Command::new("node")
        .args(["--test", "--test-reporter=tap", file])
        .output()
    else {
        println!("there is no Node here, so nobody looked at the state of the page");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    let count = |label| {
        said.lines()
            .find_map(|line| line.strip_prefix(label))
            .and_then(|number| number.parse::<usize>().ok())
            .unwrap_or_else(|| panic!("no {label} count in {said}"))
    };
    let total = count("# tests ");
    assert!(total > 0, "{said}");
    assert_eq!(count("# pass "), total, "{said}");
}
