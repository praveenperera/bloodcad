//! Every modeled production function matches its recorded stamp in `proofs/strength/stamps.txt`

use std::path::Path;

use feruscad_strength_ties::stamps;

#[test]
fn modeled_functions_match_their_stamps() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let changed = stamps::check(&root).expect("stamps should compute cleanly");
    assert!(
        changed.is_empty(),
        "modeled functions changed since stamps were recorded:\n{}",
        changed.join("\n")
    );
}
