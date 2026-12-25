//! Damaged triangles of known parts, which a repair mends, refuses or tells its doubt about

use feruscad_stress::broken::{BrokenVerdict, Damage, broken_judge};

/// Judges the first seeds. No result may be another part without a word
#[track_caller]
fn none_wrong(damage: Damage, seeds: u64) {
    let mut mended = 0;
    for seed in 1..=seeds {
        match broken_judge(damage, seed) {
            Ok(BrokenVerdict::Wrong(why)) => panic!("{} {seed}: {why}", damage.name()),
            Ok(BrokenVerdict::Right | BrokenVerdict::Doubted) => mended += 1,
            // nothing in the triangles tells of a boss that is gone as a whole
            Ok(BrokenVerdict::Untold) => assert_ne!(damage, Damage::Hollow, "{seed}"),
            Ok(BrokenVerdict::Refused(_)) | Err(_) => {}
        }
    }
    assert!(mended > seeds / 4, "{} mended {mended}", damage.name());
}

#[test]
fn a_hollow_is_never_filled_without_a_word() {
    none_wrong(Damage::Hollow, 60);
}

#[test]
fn damaged_parts_come_out_whole_or_say_why_not() {
    for damage in Damage::ALL {
        none_wrong(damage, 8);
    }
}
