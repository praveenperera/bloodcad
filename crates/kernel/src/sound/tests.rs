use feruscad_trig::exp;

use crate::affine::Affine;
use crate::error::ShapeErrorKind::Tangled;
use crate::plane::Direction;
use crate::primitive::{RoundOptions, cylinder};
use crate::solid::Solid;
use crate::test_support::{Beside, both_of, cube, flat_box, stood};
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, v3};

fn passes(s: Solid) -> bool {
    match s.proven_made() {
        Ok(_) => true,
        Err(e) => {
            assert_eq!(e.kind, Tangled);
            false
        }
    }
}

#[test]
fn a_second_layer_of_material_is_not_sound() {
    let block = cube(4.0, 0.0, 0.0, 0.0);
    assert!(passes(block.clone()));
    let shared = both_of(&block, &cube(2.0, 1.5, 0.2, 0.3), Beside::AsItIs);
    assert!(!passes(shared));
    let hollow = both_of(&block, &cube(2.0, 0.1, 0.2, 0.3), Beside::InsideOut);
    assert!(passes(hollow));
    let apart = both_of(&block, &cube(2.0, 9.0, 0.2, 0.3), Beside::AsItIs);
    assert!(passes(apart));
}

#[test]
fn a_wall_that_a_file_folds_is_not_sound() {
    // around its middle, a file has room for a wall of 1e-7 mm
    assert!(passes(flat_box(20.0, 1e-3)));
    let thin = both_of(
        &flat_box(20.0, 1.0),
        &flat_box(20.0, 1e-7)
            .moved(Affine::shift(v3(0.0, 0.0, 200.0)))
            .unwrap(),
        Beside::AsItIs,
    );
    assert!(!passes(thin));
}

/// Numbers from 0 to 1 that look random and are the same on every run
struct Rolls(u64);

impl Rolls {
    #[expect(clippy::cast_precision_loss, reason = "53 bits fit")]
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        let x = (self.0 ^ self.0 >> 33).wrapping_mul(0xff51_afd7_ed55_8ccd);
        ((x ^ x >> 33) >> 11) as f64 / 9_007_199_254_740_992.0
    }

    fn is_heads(&mut self) -> bool {
        self.next() < 0.5
    }

    /// A gap from 1 mm down to a ten millionth of one
    fn gap(&mut self) -> f64 {
        exp(-16.0 * self.next())
    }
}

/// Drills slanted plates close to their sides, and compares the proof of each hole alone with one of
/// the whole part. Returns how many parts had a fold in a file, and how many had none
fn compared_proofs(size: f64) -> [usize; 2] {
    let mut d = Rolls(1);
    let mut counts = [0; 2];
    for _ in 0..25 {
        let far = if d.is_heads() { 0.0 } else { 1000.0 * d.next() };
        let tilt = if d.is_heads() { 0.0 } else { 90.0 * d.next() };
        let place = Affine::turn_x(tilt).then(Affine::shift(v3(far, 0.0, far)));
        let plate = stood(30.0 * size, 20.0 * size, 5.0 * size, ORIGIN);
        let mut part = plate.moved(place).unwrap();
        for _ in 0..4 {
            let r = 0.5 + 3.0 * d.next();
            let x = r + (30.0 - 2.0 * r) * d.next();
            // half of the walls beside the hole, and of the floors under it, go down to nothing
            let y = if d.is_heads() {
                size * r + d.gap()
            } else {
                size * (r + (20.0 - 2.0 * r) * d.next())
            };
            let deep = if d.is_heads() {
                5.0 * size - d.gap()
            } else {
                7.0 * size
            };
            let options = RoundOptions {
                at: v3(size * x, y, 5.0 * size - deep),
                axis: Direction::Z,
                ..RoundOptions::default()
            };
            let tool = cylinder(size * r, deep + 1.0, options).unwrap();
            let tool = tool.moved(place).unwrap();
            let Ok(made) = part.cut(&tool) else {
                continue;
            };
            let is_folded = made.fold_place().unwrap().is_some();
            assert_eq!(made.fold_since(&part).unwrap().is_some(), is_folded);
            let near = made.unlayered_in(tool.bounds().grown(SPECK)).unwrap();
            let whole = made.unlayered_in(made.bounds()).unwrap();
            assert_eq!(near.is_some(), whole.is_some());
            if is_folded {
                counts[0] += 1;
            } else {
                counts[1] += 1;
                part = made;
            }
        }
    }
    counts
}

#[test]
fn a_proof_of_what_a_tool_changed_finds_the_same_as_one_of_the_whole_part() {
    let [folds, sound] = compared_proofs(1.0);
    assert!(
        folds >= 1 && sound >= 60,
        "{folds} folds and {sound} without"
    );
    // a cut opens walls that are too thin for the file of a small part, but a file rounds a large
    // part so coarsely that thicker ones fold
    let [folds, sound] = compared_proofs(40.0);
    assert!(
        folds >= 3 && sound >= 60,
        "{folds} folds and {sound} without"
    );
}

#[test]
fn a_triangle_is_known_again_by_its_places() {
    let s = cube(4.0, 0.0, 0.0, 0.0);
    let more = s.union(&cube(1.0, 10.0, 0.0, 0.0)).unwrap();
    let fresh = |a: &Solid, b: &Solid| a.fresh_since(b).iter().filter(|&&f| f).count();
    assert_eq!((fresh(&more, &s), fresh(&s, &more)), (12, 0));
}
