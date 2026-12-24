//! Beams with known answers, from the files that the Blood program reads as well

use bend::Known;
use std::path::Path;

/// The formula lies in the range that the solver tells, for the strain and for how far the beam gives
#[test]
fn beams_give_as_their_formulas_say() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("cases");
    for (file, strain, gives) in
        [("000", 7.5, 4008.1), ("003", 7.5, 4008.1), ("007", 0.625, 17.341_666_666_666_67), ("011", 2.25, 220.86)]
    {
        let text = std::fs::read_to_string(folder.join(file).with_extension("case")).unwrap();
        let k = Known::parse(&text).unwrap();
        assert!((k.strain.unwrap() - strain).abs() < 1e-9 && (k.gives - gives).abs() < 1e-9, "{k:?}");
        let told = k.skin.bends(&k.case, 1e8).unwrap().told(&k.case);
        assert!(told.uses.has(strain) && told.uses.high < 2.5 * told.uses.low, "{file} {told:?}");
        assert!(told.moves.has(gives) && told.moves.high < 1.8 * told.moves.low, "{file} {told:?}");
    }
}

/// An arm on a stop bends less than the same arm lifted off it
#[test]
fn a_stop_only_pushes() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("cases");
    let [on, off] = ["159", "163"].map(|f| {
        let k = Known::parse(&std::fs::read_to_string(folder.join(f).with_extension("case")).unwrap()).unwrap();
        let told = k.skin.bends(&k.case, 1e8).unwrap().told(&k.case);
        assert!(told.moves.has(k.gives), "{told:?}");
        told.moves
    });
    assert!(on.high < off.low, "{on:?} {off:?}");
}
