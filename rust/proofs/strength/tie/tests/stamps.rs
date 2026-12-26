//! Every modeled production function matches its recorded stamp in `rust/proofs/strength/stamps.txt`

use std::path::Path;

use feruscad_strength_ties::stamps;

#[test]
fn modeled_functions_match_their_stamps() {
    let rust = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let changed = stamps::check(&rust).expect("stamps should compute cleanly");
    assert!(
        changed.is_empty(),
        "modeled functions changed since stamps were recorded:\n{}",
        changed.join("\n")
    );
}
