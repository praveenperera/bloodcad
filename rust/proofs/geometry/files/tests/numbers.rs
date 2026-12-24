//! Whether the text of a coordinate in a 3MF file is that coordinate, for every one there is

use bloodcad::{Direction, Move, degrees, mm};
use bloodcad_kernel::{V3, point_in_file, v3};
use bloodcad_proofs_files::{block, rod, stl_of};

/// The farthest that a file may hold, in mm
const FAR: f32 = 100_000.0;

/// The numbers that did not come back as themselves
#[derive(Debug, Default, PartialEq)]
struct Changed {
    /// For a reader that takes the text as 32 bits
    straight: Vec<f32>,
    /// For one that takes it as 64 bits and rounds that to 32
    by_64_bits: Vec<f32>,
}

/// Looks at every `step`th number from the one with the bits `from` up, and says how many that were
fn changed(from: u32, step: u32) -> (u64, Changed) {
    let (mut looked, mut out) = (0, Changed::default());
    let mut bits = from;
    while bits <= FAR.to_bits() {
        let x = f32::from_bits(bits);
        // as `push_mesh` in print/threemf.rs writes it
        let text = format!("{x:?}");
        if text.parse::<f32>().unwrap().to_bits() != bits {
            out.straight.push(x);
        }
        if (text.parse::<f64>().unwrap() as f32).to_bits() != bits {
            out.by_64_bits.push(x);
        }
        looked += 1;
        bits += step;
    }
    (looked, out)
}

#[test]
fn a_number_in_a_3mf_file_reads_back_as_itself() {
    let (looked, found) = changed(0, 1009);
    assert_eq!(found, Changed::default());
    assert_eq!(looked, u64::from(FAR.to_bits() / 1009 + 1));
}

/// The sign is one character more, so numbers below zero need no look of their own
#[test]
#[ignore = "takes minutes: all 1.2 billion numbers. Run it with --release"]
fn every_number_in_a_3mf_file_but_one_reads_back_as_itself() {
    let half = |from| std::thread::spawn(move || changed(from, 2));
    let both = [half(0), half(1)].map(|h| h.join().unwrap());
    let [(some, even), (more, odd)] = both;
    // the text of this one number lies so close to the middle of two that rounding twice goes the
    // wrong way. It is off by 1e-32 mm
    let one = Changed {
        by_64_bits: vec![7.038_531e-26],
        ..Changed::default()
    };
    assert_eq!((even, odd), (Changed::default(), one));
    assert_eq!(some + more, u64::from(FAR.to_bits()) + 1);
}

/// What `rounding` proves with Kani, on random corners for those who have no Kani: no number of the
/// coarsest grid is closer than the one that the file holds, and a corner moves by at most `off`
#[test]
fn rounding_is_as_the_proof_about_walls_says() {
    let mut seed = 7_u64;
    let mut next = |far: f64| {
        // a step of splitmix64
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 52) as f64 * far - far
    };
    // how far out, the grid there, and `off` in the proof
    for (far, grid, off) in [
        (256.0, 65536.0, 0.000_013_3),
        (2048.0, 8192.0, 0.000_106),
        (f64::from(FAR), 128.0, 0.006_77),
    ] {
        let mut most = 0.0_f64;
        for _ in 0..200_000 {
            let p = [next(far), next(far), next(far)];
            let q = point_in_file(v3(p[0], p[1], p[2]));
            let moved = [q.x - p[0], q.y - p[1], q.z - p[2]];
            for (x, by) in p.into_iter().zip(moved) {
                assert!(
                    by.abs() <= ((x * grid).round() / grid - x).abs(),
                    "not the nearest: {x}"
                );
            }
            most = most.max(moved.iter().map(|d| d * d).sum::<f64>().sqrt());
        }
        // close to the limit too, or the limit says nothing about this function
        assert!(most <= off && most > 0.9 * off, "{most} of {off}");
    }
}

/// The triangles of a binary STL file, as its bytes have them
fn triangles_of(stl: &[u8]) -> Vec<[V3; 3]> {
    let number = |b: &[u8]| f64::from(f32::from_le_bytes(b.try_into().unwrap()));
    let point = |b: &[u8]| v3(number(&b[..4]), number(&b[4..8]), number(&b[8..12]));
    let (all, rest) = stl[84..].as_chunks::<50>();
    assert!(rest.is_empty());
    all.iter()
        .map(|t| [12, 24, 36].map(|at| point(&t[at..])))
        .collect()
}

/// The proof is about `point_in_file` of the kernel, and the export has a function of its own
#[test]
fn a_file_holds_the_points_that_the_proof_is_about() {
    for far in [0.0, 200.0, 2000.0, 90_000.0] {
        let turn = Move::turn(degrees(28.0), Direction::Z);
        let place = turn.then(Move::shift((mm(far), mm(-far / 7.0), mm(0.0))));
        let bore = rod(3.3, 30.0, [7.1, 6.3, -5.0], Direction::Z);
        let solid = block([20.0, 15.0, 8.0], [0.0; 3]).cut(&bore).unwrap();
        let solid = solid.moved(place).unwrap();
        // a triangle whose corners become one is in no file
        let modeled: Vec<[V3; 3]> = solid
            .kernel()
            .places()
            .map(|t| t.map(point_in_file))
            .filter(|&[a, b, c]| a != b && b != c && c != a)
            .collect();
        assert!(modeled.len() > 50);
        assert_eq!(triangles_of(&stl_of(&solid)), modeled, "at {far} mm");
    }
}
