//! What the bits of an `f64` stand for, and proofs about steps of 2^-40 mm

use vstd::arithmetic::power2::{
    lemma_pow2_strictly_increases, lemma_pow2_unfold, lemma2_to64, lemma2_to64_rest, pow2,
};
use vstd::bits::lemma_u64_shl_is_mul;
use vstd::prelude::*;

verus! {

/// A power of two, also below one
pub open spec fn two(e: int) -> real
    decreases if e < 0 { -e } else { e },
{
    if e == 0 {
        1real
    } else if e > 0 {
        2real * two(e - 1)
    } else {
        two(e + 1) / 2real
    }
}

/// Neither infinite nor NaN
pub open spec fn is_number(bits: u64) -> bool {
    (bits >> 52) & 0x7ff != 0x7ff
}

/// The number that an `f64` with these bits is, without any rounding
pub open spec fn value(bits: u64) -> real {
    let exponent = (bits >> 52) & 0x7ff;
    let tail = bits & 0xf_ffff_ffff_ffff;
    let size = if exponent == 0 {
        tail as real * two(-1074)
    } else {
        (tail + 0x10_0000_0000_0000) as real * two(exponent - 1075)
    };
    if bits >> 63 == 0 { size } else { -size }
}

/// So many steps of 2^-40 mm
pub open spec fn mm(steps: int) -> real {
    steps as real / 1099511627776real
}

/// The number is this step, or lies between it and the next
pub open spec fn is_step_below(x: int, v: real) -> bool {
    mm(x) <= v < mm(x + 1)
}

// ---- proofs ----

pub proof fn two_is_positive(e: int)
    ensures two(e) > 0real,
    decreases if e < 0 { -e } else { e },
{
    if e > 0 {
        two_is_positive(e - 1);
    } else if e < 0 {
        two_is_positive(e + 1);
    }
}

proof fn two_doubles(e: int)
    ensures two(e + 1) == 2real * two(e),
{
}

proof fn two_adds(e: int, n: nat)
    ensures two(e + n) == two(e) * two(n as int),
    decreases n,
{
    if n > 0 {
        two_adds(e, (n - 1) as nat);
        two_doubles(e + n - 1);
        two_doubles(n - 1);
        let (x, y) = (two(e), two(n - 1));
        assert(2real * (x * y) == x * (2real * y)) by (nonlinear_arith);
    } else {
        assert(two(e) * 1real == two(e)) by (nonlinear_arith);
    }
}

proof fn step_is_a_power()
    ensures two(-40) == mm(1),
{
    reveal_with_fuel(two, 42);
}

pub proof fn two_grows(e: int, f: int)
    requires 0 <= e <= f <= 7,
    ensures two(e) <= two(f), two(7) == 128real,
{
    reveal_with_fuel(two, 9);
}

proof fn whole_power(k: nat)
    ensures two(k as int) == pow2(k) as real,
    decreases k,
{
    if k > 0 {
        whole_power((k - 1) as nat);
        lemma_pow2_unfold(k);
    } else {
        lemma2_to64();
    }
}

pub proof fn power_is_shift(k: u64)
    requires k < 64,
    ensures (1u64 << k) as real == two(k as int), (1u64 << k) > 0,
{
    lemma2_to64();
    lemma2_to64_rest();
    if k < 63 {
        lemma_pow2_strictly_increases(k as nat, 63);
    }
    lemma_u64_shl_is_mul(1, k);
    whole_power(k as nat);
}

pub proof fn times_step(x: int)
    ensures mm(x) == x as real * mm(1),
{
    let a = x as real;
    assert(a / 1099511627776real == a * (1real / 1099511627776real)) by (nonlinear_arith);
}

/// digits * 2^(power - 1075), as steps
proof fn in_steps(digits: int, power: int)
    ensures digits as real * two(power - 1075) == (digits as real * two(power - 1035)) * mm(1),
{
    step_is_a_power();
    if power >= 1035 {
        two_adds(-40, (power - 1035) as nat);
        let (d, x, y) = (digits as real, two(power - 1035), two(-40));
        assert(d * (y * x) == (d * x) * y) by (nonlinear_arith);
    } else {
        two_adds(power - 1075, 40);
        two_adds(-40, 40);
        let (d, x, y, w) = (digits as real, two(power - 1075), two(-40), two(40));
        assert(power - 1075 + 40 == power - 1035);
        assert(two(0) == 1real);
        assert((d * (x * w)) * y == (d * x) * (y * w)) by (nonlinear_arith);
    }
}

pub proof fn steps_up(digits: int, power: int, times: int)
    requires power >= 1035, times as real == two(power - 1035), digits >= 0,
    ensures digits as real * two(power - 1075) == mm(digits * times),
{
    in_steps(digits, power);
    product_of_whole(digits, times);
    times_step(digits * times);
}

pub proof fn product_of_whole(a: int, b: int)
    ensures (a * b) as real == a as real * b as real,
    decreases if b < 0 { -b } else { b },
{
    let (x, y) = (a as real, b as real);
    if b > 0 {
        product_of_whole(a, b - 1);
        assert(a * b == a * (b - 1) + a) by (nonlinear_arith);
        assert(x * y == x * (y - 1real) + x) by (nonlinear_arith);
    } else if b < 0 {
        product_of_whole(a, b + 1);
        assert(a * b == a * (b + 1) - a) by (nonlinear_arith);
        assert(x * y == x * (y + 1real) - x) by (nonlinear_arith);
    } else {
        assert(x * y == 0real) by (nonlinear_arith) requires y == 0real;
    }
}

pub proof fn steps_down(digits: int, power: int, part: int)
    requires power < 1035, part as real == two(1035 - power), part > 0, digits >= 0,
    ensures
        is_step_below(digits / part, digits as real * two(power - 1075)),
        digits % part == 0 ==> digits as real * two(power - 1075) == mm(digits / part),
        digits % part != 0 ==> digits as real * two(power - 1075) > mm(digits / part),
{
    let e = (1035 - power) as nat;
    in_steps(digits, power);
    two_adds(-(e as int), e);
    let (d, t, p, s) = (digits as real, two(power - 1035), part as real, mm(1));
    let (q, r) = (digits / part, digits % part);
    assert(digits == q * part + r && 0 <= r < part) by (nonlinear_arith) requires q == digits / part, r == digits % part, part > 0;
    product_of_whole(q, part);
    two_is_positive(power - 1035);
    let (a, b) = (q as real, r as real);
    assert(d == a * p + b);
    assert(t * p == 1real);
    assert(d * t == a + b * t) by (nonlinear_arith) requires d == a * p + b, t * p == 1real;
    assert(0real <= b * t < 1real) by (nonlinear_arith) requires t * p == 1real, 0real <= b < p, t > 0real;
    if r == 0 {
        assert(b * t == 0real) by (nonlinear_arith) requires b == 0real;
    }
    let y = b * t;
    assert((a + y) * s == a * s + y * s) by (nonlinear_arith);
    assert(0real <= y * s < s) by (nonlinear_arith) requires 0real <= y < 1real, s > 0real;
    assert(y == 0real ==> y * s == 0real) by (nonlinear_arith);
    times_step(q);
    if r != 0 {
        assert(y > 0real) by (nonlinear_arith) requires y == b * t, b > 0real, t > 0real;
        assert(y * s > 0real) by (nonlinear_arith) requires y > 0real, s > 0real;
    }
}

pub proof fn steps_far_down(digits: int, power: int)
    requires power < 1035 - 63, 0 <= digits < 0x20_0000_0000_0000,
    ensures 0real <= digits as real * two(power - 1075) < mm(1),
        digits > 0 ==> 0real < digits as real * two(power - 1075),
        digits == 0 ==> digits as real * two(power - 1075) == 0real,
{
    let e = (1035 - power) as nat;
    in_steps(digits, power);
    two_adds(-(e as int), e);
    two_is_positive(power - 1035);
    two_is_positive(power - 1075);
    two_adds(53, (e - 53) as nat);
    at_least_one((e - 53) as nat);
    whole_power(53);
    lemma2_to64_rest();
    let (d, t, p, g) = (digits as real, two(power - 1035), two(e as int), two(e - 53));
    assert(p >= 9007199254740992real) by (nonlinear_arith) requires p == 9007199254740992real * g, g >= 1real;
    assert(t * p == 1real);
    assert(0real <= d * t < 1real) by (nonlinear_arith) requires t * p == 1real, 0real <= d < p, t > 0real;
    let (y, s) = (d * t, mm(1));
    assert(0real <= y * s < s) by (nonlinear_arith) requires 0real <= y < 1real, s > 0real;
    let u = two(power - 1075);
    if digits == 0 {
        assert(d * u == 0real) by (nonlinear_arith) requires d == 0real;
    }
    if digits > 0 {
        assert(d * u > 0real) by (nonlinear_arith) requires d > 0real, u > 0real;
    }
}

proof fn at_least_one(n: nat)
    ensures two(n as int) >= 1real,
    decreases n,
{
    if n > 0 {
        at_least_one((n - 1) as nat);
    }
}

} // verus!
