//! Parts whose holes, slots and steps are known from how they were made

use feruscad_stress::known::{Known, known_judge};

#[test]
fn every_known_feature_is_found_with_its_size_and_place() {
    for (family, least) in [
        (Known::Plates, 15),
        (Known::Shafts, 1),
        (Known::PlatesFromFile, 15),
        (Known::ShaftsFromFile, 1),
        (Known::Bars, 15),
    ] {
        for seed in 1..=60 {
            let v = known_judge(family, seed).unwrap();
            assert!(v.features >= least, "{} {seed}", family.name());
            assert_eq!(v.faults, [""; 0], "{} {seed}", family.name());
        }
    }
}
