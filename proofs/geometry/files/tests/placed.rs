//! Whether a part that passed is still sound in `assembled/`, where its points are rounded once more

use feruscad::{
    Answer, Design, Direction, Exceptions, File, Move, Printer, Result, Solid, Subject, Verdict,
    degrees, mm,
};
use feruscad_check::{Limits as Reads, Verdict as Told, read_bytes};
use feruscad_proofs_files::{answers, block, part};

/// Repeatable random numbers from 0 to 1 (SplitMix64)
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ z >> 31) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll()
    }

    fn turn(&mut self) -> Move {
        let way = Direction::toward((
            mm(self.between(-1.0, 1.0)),
            mm(self.between(-1.0, 1.0)),
            mm(self.between(0.1, 1.0)),
        ))
        .unwrap();
        Move::turn(degrees(self.between(0.0, 360.0)), way)
    }
}

/// A block with two bores at any angle and a slot of `slot` mm
fn shape(d: &mut Dice, slot: f64) -> Result<Solid> {
    let mut s = block([30.0, 20.0, 12.0], [-15.0, -10.0, 0.0]);
    for _ in 0..2 {
        let from = (
            mm(d.between(-14.0, 14.0)),
            mm(d.between(-9.0, 9.0)),
            mm(-9.0),
        );
        let to = (
            mm(d.between(-14.0, 14.0)),
            mm(d.between(-9.0, 9.0)),
            mm(21.0),
        );
        s = s.cut(&Solid::cylinder_along(mm(d.between(0.8, 3.0)), from, to)?)?;
    }
    s.cut(&block(
        [slot, 30.0, 30.0],
        [d.between(-10.0, 10.0), d.between(-14.0, 0.0), 4.0],
    ))
}

fn is_clean(files: &[File], folder: &str) -> bool {
    let file = files.iter().find(|f| f.path().starts_with(folder)).unwrap();
    let meshes = read_bytes(file.bytes(), "a.stl", &Reads::USUAL).unwrap();
    matches!(meshes[0].mesh.report().verdict(), Told::Clean(_))
}

/// How the export of one part ends
#[derive(Debug, PartialEq)]
enum End {
    Refused,
    /// It passed, and then its points in the finished object make no surface
    TooLate,
    Files,
}

/// Verifies and exports a part that lies up to `far` mm from the origin in the finished object
fn end_of(seed: u64, slot: f64, far: f64) -> End {
    let mut d = Dice(seed);
    let s = shape(&mut d, slot).unwrap();
    let turn = d.turn();
    let shift = Move::shift((mm(far * d.roll()), mm(far * d.roll()), mm(0.0)));
    let p = part(&s).with_place(turn.then(shift)).unwrap();
    // only the surface matters here, and not whether the part prints well
    let is_other = |a: &&Answer| !matches!(a.subject, Subject::Closed | Subject::Crossing);
    let all = answers(p.clone());
    let open = all.iter().filter(|a| a.verdict != Verdict::Holds);
    let ids: Vec<String> = open.filter(is_other).map(Answer::id).collect();
    let design = Design::new(&Printer::unmeasured(), vec![p], vec![], vec![]).unwrap();
    let Ok(verified) = design.verify(&Exceptions::named(ids)) else {
        return End::Refused;
    };
    let Ok(files) = verified.files() else {
        return End::TooLate;
    };
    let clean = ["parts/", "assembled/"].map(|folder| is_clean(&files, folder));
    assert_eq!(
        clean, [true; 2],
        "seed {seed}, slot {slot}, within {far} mm"
    );
    End::Files
}

/// Exports 40 parts for each width of the slot, each up to `far` mm from the origin
fn exports_within(far: f64) {
    for slot in [1.0, 1e-2, 1e-3, 1e-4, 3e-5] {
        let ends: Vec<End> = (0..40).map(|seed| end_of(seed, slot, far)).collect();
        let count = |end| ends.iter().filter(|&e| *e == end).count();
        // a slot much wider than a step of the numbers there is never lost
        if slot > 1e-6 * far && slot >= 1e-4 {
            assert_eq!(count(End::Files), 40, "slot {slot}, within {far} mm");
        }
        let (late, refused) = (count(End::TooLate), count(End::Refused));
        println!("within {far} mm, slot {slot}: {late} refused by the export, {refused} before");
    }
}

// one test for each distance, so they run at the same time

#[test]
fn what_is_exported_at_the_origin_is_sound_in_the_finished_object_too() {
    exports_within(0.0);
}

#[test]
fn what_is_exported_within_200_mm_is_sound_in_the_finished_object_too() {
    exports_within(200.0);
}

#[test]
fn what_is_exported_within_2_m_is_sound_in_the_finished_object_too() {
    exports_within(2000.0);
}

#[test]
fn what_is_exported_within_20_m_is_sound_in_the_finished_object_too() {
    exports_within(20_000.0);
}
