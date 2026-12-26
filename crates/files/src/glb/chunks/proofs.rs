//! Proofs that Kani checks about taking a GLB file apart

use std::str::Utf8Error;

use super::split;

/// Bytes of the longest file here, which has room for three chunks
const N: usize = 40;

/// Whether the text is one is not looked at
fn any_text(_: &[u8]) -> Result<&str, Utf8Error> {
    Ok("")
}

fn word(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize
}

/// No bytes make it look behind the end of the file, and the binary part is the second chunk
#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(std::str::from_utf8, any_text)]
fn chunks_lie_in_the_file_whatever_it_says() {
    let bytes: [u8; N] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= N);
    let data = &bytes[..length];
    let Ok(parts) = split(data) else {
        kani::cover!(length == N);
        return;
    };
    let second = 20 + word(data, 12);
    assert_eq!(word(data, 8), length);
    assert!(second <= length);
    if parts.body.is_empty() {
        kani::cover!(second < length);
    } else {
        let size = word(data, second);
        assert_eq!(data[second + 4..second + 8], *b"BIN\0");
        assert_eq!(parts.body.len(), size);
        assert_eq!(parts.body.as_ptr(), data[second + 8..].as_ptr());
        kani::cover!(second + 8 + size < length);
    }
}
