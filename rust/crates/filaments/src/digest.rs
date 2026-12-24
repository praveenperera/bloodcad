//! Digests, so that a changed byte shows

use std::fmt::Write;

use sha2::{Digest, Sha256};

/// The SHA-256 of these bytes, in small hexadecimal digits
pub fn sha256(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        // writing to a string cannot fail
        let _ = write!(text, "{byte:02x}");
    }
    text
}
