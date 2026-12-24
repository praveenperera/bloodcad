//! Proofs that Kani checks about reads from the bytes of a font

use super::{Data, Entries, KeySize};

/// Bytes of the longest file here
const N: usize = 14;

/// A part of a part lies where both places say, or is refused. So no table leads out of its file
#[kani::proof]
#[kani::unwind(4)]
fn a_part_of_a_part_lies_in_the_file_or_is_refused() {
    let bytes: [u8; N] = kani::any();
    let size: usize = kani::any();
    kani::assume(size <= N);
    let file = Data(&bytes[..size]);
    let [at, length, inner, short]: [u64; 4] = kani::any();
    let is_inside = |at: u64, length: u64, all: u64| at <= all && length <= all - at;
    let Ok(span) = file.span(at, length) else {
        assert!(!is_inside(at, length, file.len()));
        return;
    };
    assert!(is_inside(at, length, file.len()));
    let Ok(part) = span.part(inner, short) else {
        assert!(!is_inside(inner, short, length));
        return;
    };
    assert!(is_inside(inner, short, length));
    let own = part.of(file);
    assert_eq!(own.len(), short);
    let k: u64 = kani::any();
    match own.u16(k) {
        Ok(found) => {
            assert!(short >= 2 && k <= short - 2);
            let there = (at + inner + k) as usize;
            assert_eq!(
                found,
                u64::from(bytes[there]) << 8 | u64::from(bytes[there + 1])
            );
        }
        Err(_) => assert!(short < 2 || k > short - 2),
    }
    kani::cover!(at > 0 && inner > 0 && own.u16(k).is_ok() && k > 0);
}

/// The most entries in a list here
const M: usize = 5;

/// A search in a sorted list finds the last entry that is not behind the wanted one
#[kani::proof]
#[kani::unwind(7)]
fn a_search_finds_the_last_entry_up_to_the_wanted_one() {
    let bytes: [u8; 3 * M] = kani::any();
    let count: usize = kani::any();
    kani::assume(count <= M);
    let key = |i: usize| u64::from(bytes[3 * i]) << 8 | u64::from(bytes[3 * i + 1]);
    kani::assume((1..count).all(|i| key(i - 1) <= key(i)));
    let list = Entries {
        at: 0,
        count: count as u64,
        step: 3,
        key: KeySize::Short,
    };
    let wanted: u64 = kani::any();
    let found = Data(&bytes).search(list, wanted).ok().flatten();
    let last = (0..count).rfind(|&i| key(i) <= wanted);
    assert_eq!(found, last.map(|i| 3 * i as u64));
    kani::cover!(last == Some(3) && count == M);
    kani::cover!(last.is_none() && count > 0);
}
