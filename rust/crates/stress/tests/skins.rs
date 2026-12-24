//! Details on round walls take up what integrals over the exact surface say

use bloodcad_stress::skins::{Host, SkinRun, SkinVerdict};

/// Judges cases of one kind, and tells how many gave a solid
#[track_caller]
fn solids(run: SkinRun, seeds: impl IntoIterator<Item = u64>) -> usize {
    let judged = |seed: u64| {
        let v = run.judge(seed);
        assert_eq!(v.faults, [""; 0], "{} {seed}", run.name());
        v
    };
    let is_built = |v: &SkinVerdict| v.is_built;
    seeds.into_iter().map(judged).filter(is_built).count()
}

#[test]
fn drawings_on_tubes_and_funnels() {
    // the drawing of seed 7 touches itself, so there is none
    assert_eq!(solids(SkinRun::Wall(Host::Tube), 1..13), 11);
    assert_eq!(solids(SkinRun::Wall(Host::Funnel), 1..13), 11);
}

#[test]
fn drawings_on_hollow_balls_barrels_waists_and_rings() {
    // the drawing of seed 7 touches itself here too
    assert_eq!(solids(SkinRun::Wall(Host::Shell), 1..13), 11);
    assert_eq!(solids(SkinRun::Wall(Host::Bulge), 1..13), 11);
}

#[test]
fn grips_on_barrels_waists_and_rings() {
    assert_eq!(solids(SkinRun::Grip, 1..21), 20);
}

#[test]
fn drawings_whose_walls_once_crossed_because_neighbors_bent_to_different_sides() {
    let thin = [1025, 1031, 1041, 1153, 1650, 1658];
    assert_eq!(solids(SkinRun::Wall(Host::Tube), thin), thin.len());
}

#[test]
fn narrow_notches_whose_deep_sides_twist_alike() {
    // cut into rows of their own, the two sides of each notch would run into each other
    let tubes = [334, 1056, 1327];
    assert_eq!(solids(SkinRun::Wall(Host::Tube), tubes), tubes.len());
    let funnels = [223, 653, 3473];
    assert_eq!(solids(SkinRun::Wall(Host::Funnel), funnels), funnels.len());
}

#[test]
fn drawings_that_fall_onto_balls_far_from_the_origin() {
    // 1392 once gave a triangle that no file holds, and the others were refused for a speck of volume
    let hard = [256, 295, 967, 1020, 1392, 1853];
    assert_eq!(solids(SkinRun::Fall, hard), hard.len());
    // the shapes of two drawings only touch, so there are none
    assert_eq!(solids(SkinRun::Fall, 1..41), 38);
}

#[test]
fn inlays_with_and_without_a_lip() {
    assert_eq!(solids(SkinRun::Inlay, 1..41), 40);
}

#[test]
fn lines_that_follow_a_face() {
    // four kinds of wall in turn. The paths that leave a ball or a barrel are refused
    assert_eq!(solids(SkinRun::Wire, 1..19), 11);
    // these go past the end of a barrel, where it goes on straight
    assert_eq!(solids(SkinRun::Wire, [19, 63, 71, 163, 247]), 5);
    // a Boolean moved an end of an arc in the first four outlines by up to 0.00006 mm. The other
    // paths double back in sharp bends
    for seed in [3249, 5748, 6102, 10689, 495, 3069, 7821] {
        assert_eq!(SkinRun::Wire.judge(seed).faults, [""; 0], "{seed}");
    }
}
