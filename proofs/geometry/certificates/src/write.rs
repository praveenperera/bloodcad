//! Writes the bytes of a certificate

use crate::checker::Certificate;
use crate::checker::read::{MARK, More, Step};

fn count(out: &mut Vec<u8>, n: usize) {
    // a longer list cannot be read either
    out.extend(u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes());
}

fn more(out: &mut Vec<u8>, m: &More) {
    count(out, m.corners.len());
    out.extend(m.corners.iter().flatten().flat_map(|x| x.to_le_bytes()));
    count(out, m.facets.len());
    out.extend(m.facets.iter().flatten().flat_map(|x| x.to_le_bytes()));
    for list in [&m.order, &m.row] {
        count(out, list.len());
        out.extend(list.iter().flat_map(|x| x.to_le_bytes()));
    }
}

/// The bytes that `checker::read` takes, in its order
///
/// # Panics
///
/// When a direction has more than 32 bits, which no certificate can say
#[must_use]
pub fn bytes(c: &Certificate) -> Vec<u8> {
    let mut out = MARK.to_vec();
    out.extend(c.by.iter().flat_map(|x| x.to_le_bytes()));
    more(&mut out, &c.first);
    more(&mut out, &c.second);
    for &step in &c.steps {
        match step {
            Step::HalveFirst => out.push(0),
            Step::HalveSecond => out.push(1),
            Step::Parted { way, long } => {
                let short = way.map(i16::try_from);
                if let ([Ok(x), Ok(y), Ok(z)], Ok(long)) = (short, u16::try_from(long)) {
                    out.push(2);
                    out.extend([x, y, z].iter().flat_map(|n| n.to_le_bytes()));
                    out.extend(long.to_le_bytes());
                } else {
                    let wide = |x: i64| i32::try_from(x).expect("a direction has 32 bits");
                    out.push(3);
                    out.extend(way.iter().flat_map(|&n| wide(n).to_le_bytes()));
                    let long = u32::try_from(long).expect("a length has 32 bits");
                    out.extend(long.to_le_bytes());
                }
            }
        }
    }
    out
}
