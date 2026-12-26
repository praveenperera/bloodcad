//! Whole numbers of any length, times a power of two

use std::cmp::Ordering;

/// `±digits · 2^power`. The digits have 32 bits each, the lowest first
#[derive(Clone, Debug)]
pub(super) struct Whole {
    is_below_zero: bool,
    digits: Vec<u32>,
    power: i32,
}

fn trimmed(mut digits: Vec<u32>) -> Vec<u32> {
    while digits.last() == Some(&0) {
        digits.pop();
    }
    digits
}

/// Compares two rows of digits without zeros at their ends
fn compared(a: &[u32], b: &[u32]) -> Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn added(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut carry = 0;
    let mut sum: Vec<u32> = (0..a.len().max(b.len()))
        .map(|i| {
            let digit = |x: &[u32]| u64::from(x.get(i).copied().unwrap_or(0));
            carry += digit(a) + digit(b);
            let low = carry as u32;
            carry >>= 32;
            low
        })
        .collect();
    sum.push(carry as u32);
    trimmed(sum)
}

/// `a - b` for an `a` that is no smaller
fn taken(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut borrow = 0;
    trimmed(
        a.iter()
            .enumerate()
            .map(|(i, &x)| {
                let less = i64::from(b.get(i).copied().unwrap_or(0));
                let left = i64::from(x) - less - borrow;
                borrow = i64::from(left < 0);
                left as u32
            })
            .collect(),
    )
}

fn shifted(digits: &[u32], by: u32) -> Vec<u32> {
    let mut out = vec![0; (by / 32) as usize];
    let bits = by % 32;
    let mut carry = 0u64;
    for &d in digits {
        carry |= u64::from(d) << bits;
        out.push(carry as u32);
        carry >>= 32;
    }
    out.push(carry as u32);
    trimmed(out)
}

impl Whole {
    /// Exactly the number that a float stands for
    pub(super) fn of(x: f64) -> Self {
        assert!(x.is_finite(), "only finite numbers are fractions");
        let bits = x.to_bits();
        let field = (bits >> 52 & 0x7ff) as i32;
        let low = bits & ((1 << 52) - 1);
        let (whole, power) = if field == 0 {
            (low, -1074)
        } else {
            (low | 1 << 52, field - 1075)
        };
        Self {
            is_below_zero: x < 0.0,
            digits: trimmed(vec![whole as u32, (whole >> 32) as u32]),
            power,
        }
    }

    pub(super) fn plus(&self, b: &Self) -> Self {
        // zero has no power of its own
        if self.digits.is_empty() {
            return b.clone();
        }
        if b.digits.is_empty() {
            return self.clone();
        }
        let power = self.power.min(b.power);
        let level = |x: &Self| shifted(&x.digits, (x.power - power).unsigned_abs());
        let (one, two) = (level(self), level(b));
        let (is_below_zero, digits) = if self.is_below_zero == b.is_below_zero {
            (self.is_below_zero, added(&one, &two))
        } else if compared(&one, &two) == Ordering::Less {
            (b.is_below_zero, taken(&two, &one))
        } else {
            (self.is_below_zero, taken(&one, &two))
        };
        Self {
            is_below_zero,
            digits,
            power,
        }
    }

    pub(super) fn minus(&self, b: &Self) -> Self {
        self.plus(&Self {
            is_below_zero: !b.is_below_zero,
            ..b.clone()
        })
    }

    pub(super) fn times(&self, b: &Self) -> Self {
        let mut out = vec![0u32; self.digits.len() + b.digits.len()];
        for (i, &x) in self.digits.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &y) in b.digits.iter().enumerate() {
                carry += u64::from(x) * u64::from(y) + u64::from(out[i + j]);
                out[i + j] = carry as u32;
                carry >>= 32;
            }
            out[i + b.digits.len()] = carry as u32;
        }
        Self {
            is_below_zero: self.is_below_zero != b.is_below_zero,
            digits: trimmed(out),
            power: self.power + b.power,
        }
    }

    /// How it compares with zero
    pub(super) fn sign(&self) -> Ordering {
        if self.digits.is_empty() {
            Ordering::Equal
        } else if self.is_below_zero {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    }
}
