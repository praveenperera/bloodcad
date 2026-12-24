//! Elimination in full matrices, and the innermost loops, four numbers at a time

/// Columns that are eliminated together before the rest of a front hears of them
#[cfg(not(feature = "faer"))]
const PANEL: usize = 48;
/// The rows and columns that the innermost loop updates at once. They fill the 16 registers of a processor with AVX2
const TILE_ROWS: usize = 12;
const TILE_COLUMNS: usize = 4;

/// Four numbers that a processor with AVX2 holds in one register
#[derive(Debug, Clone, Copy)]
struct Four([f64; 4]);

impl Four {
    #[inline(always)]
    fn splat(x: f64) -> Four {
        Four([x; 4])
    }
    #[inline(always)]
    fn load(s: &[f64], at: usize) -> Four {
        let s = &s[at..at + 4];
        Four([s[0], s[1], s[2], s[3]])
    }
    #[inline(always)]
    fn store(self, s: &mut [f64], at: usize) {
        s[at..at + 4].copy_from_slice(&self.0);
    }
    /// `self * a + b`, rounded once
    #[inline(always)]
    fn times_plus(self, a: Four, b: Four) -> Four {
        Four(std::array::from_fn(|k| self.0[k].mul_add(a.0[k], b.0[k])))
    }
    #[inline(always)]
    fn minus(self, a: Four) -> Four {
        Four(std::array::from_fn(|k| self.0[k] - a.0[k]))
    }
    #[inline(always)]
    fn plus(self, a: Four) -> Four {
        Four(std::array::from_fn(|k| self.0[k] + a.0[k]))
    }
    #[inline(always)]
    fn sum(self) -> f64 {
        self.0[0] + self.0[1] + self.0[2] + self.0[3]
    }
}

/// Room that the elimination of one front needs for a moment, kept from one front to the next
#[derive(Debug, Default)]
pub struct Bench {
    rows: Vec<f64>,
    columns: Vec<f64>,
}

/// Subtracts from a tile of `c` the product of 12 packed rows and 4 packed columns, `deep` long
fn tile(deep: usize, a: &[f64], b: &[f64], c: &mut [f64], at: usize, wide: usize) {
    let zero = Four::splat(0.0);
    let (mut r00, mut r01, mut r02) = (zero, zero, zero);
    let (mut r10, mut r11, mut r12) = (zero, zero, zero);
    let (mut r20, mut r21, mut r22) = (zero, zero, zero);
    let (mut r30, mut r31, mut r32) = (zero, zero, zero);
    for k in 0..deep {
        let x = Four::load(a, 12 * k);
        let y = Four::load(a, 12 * k + 4);
        let z = Four::load(a, 12 * k + 8);
        let p = Four::splat(b[4 * k]);
        r00 = x.times_plus(p, r00);
        r01 = y.times_plus(p, r01);
        r02 = z.times_plus(p, r02);
        let p = Four::splat(b[4 * k + 1]);
        r10 = x.times_plus(p, r10);
        r11 = y.times_plus(p, r11);
        r12 = z.times_plus(p, r12);
        let p = Four::splat(b[4 * k + 2]);
        r20 = x.times_plus(p, r20);
        r21 = y.times_plus(p, r21);
        r22 = z.times_plus(p, r22);
        let p = Four::splat(b[4 * k + 3]);
        r30 = x.times_plus(p, r30);
        r31 = y.times_plus(p, r31);
        r32 = z.times_plus(p, r32);
    }
    take(c, at, [r00, r01, r02]);
    take(c, at + wide, [r10, r11, r12]);
    take(c, at + 2 * wide, [r20, r21, r22]);
    take(c, at + 3 * wide, [r30, r31, r32]);
}

#[inline(always)]
fn take(c: &mut [f64], at: usize, by: [Four; 3]) {
    for (k, x) in by.into_iter().enumerate() {
        Four::load(c, at + 4 * k).minus(x).store(c, at + 4 * k);
    }
}

/// Subtracts `x` times one stretch of a column from another one, both in `c`
#[cfg(not(feature = "faer"))]
#[inline]
fn shed(c: &mut [f64], to: usize, from: usize, count: usize, x: f64) {
    let v = Four::splat(-x);
    let mut i = 0;
    while i + 4 <= count {
        Four::load(c, from + i).times_plus(v, Four::load(c, to + i)).store(c, to + i);
        i += 4;
    }
    while i < count {
        c[to + i] -= x * c[from + i];
        i += 1;
    }
}

/// Eliminates the first `gone` unknowns of a full matrix with `n` columns (Cholesky). The lower half counts, column after column
///
/// The first columns then hold the factor, and the rest what the other unknowns still have to do with each other.
/// `None` if the matrix does not resist some movement
#[cfg(not(feature = "faer"))]
pub fn eliminate(c: &mut [f64], n: usize, gone: usize, bench: &mut Bench) -> Option<()> {
    let mut from = 0;
    while from < gone {
        let to = (from + PANEL).min(gone);
        for j in from..to {
            for k in from..j {
                let x = c[k * n + j];
                if x != 0.0 {
                    shed(c, j * n + j, k * n + j, n - j, x);
                }
            }
            let own = c[j * n + j];
            if !(own > 0.0) {
                return None;
            }
            let by = 1.0 / own.sqrt();
            for x in &mut c[j * n + j..j * n + n] {
                *x *= by;
            }
        }
        if to < n {
            trail(c, n, from, to, bench);
        }
        from = to;
    }
    Some(())
}

/// Subtracts from all columns behind `to` what the columns `from..to` say about them
pub fn trail(c: &mut [f64], n: usize, from: usize, to: usize, bench: &mut Bench) {
    let (deep, left) = (to - from, n - to);
    let slivers = left.div_ceil(TILE_ROWS);
    let need = slivers * TILE_ROWS * deep;
    if bench.rows.len() < need {
        bench.rows = vec![0.0; need];
        bench.columns = vec![0.0; need];
    }
    for k in 0..deep {
        let column = (from + k) * n + to;
        for s in 0..slivers {
            let at = (s * deep + k) * TILE_ROWS;
            let first = s * TILE_ROWS;
            for i in 0..TILE_ROWS {
                bench.rows[at + i] = if first + i < left { c[column + first + i] } else { 0.0 };
            }
        }
    }
    // the same rows again, four at a time
    for s in 0..slivers {
        for q in 0..3 {
            for k in 0..deep {
                for i in 0..4 {
                    bench.columns[((3 * s + q) * deep + k) * 4 + i] =
                        bench.rows[(s * deep + k) * TILE_ROWS + 4 * q + i];
                }
            }
        }
    }
    let mut edge = [0.0; 48];
    let mut j = 0;
    while j < left {
        let b = &bench.columns[j * deep..(j + 4) * deep];
        for s in j / TILE_ROWS..slivers {
            let a = &bench.rows[s * TILE_ROWS * deep..(s + 1) * TILE_ROWS * deep];
            let i = s * TILE_ROWS;
            if i + TILE_ROWS <= left && j + TILE_COLUMNS <= left {
                tile(deep, a, b, c, (to + j) * n + to + i, n);
            } else {
                // a tile that reaches past the end goes through a small copy
                edge.fill(0.0);
                tile(deep, a, b, &mut edge, 0, TILE_ROWS);
                for q in 0..TILE_COLUMNS.min(left - j) {
                    for p in 0..TILE_ROWS.min(left - i) {
                        c[(to + j + q) * n + to + i + p] += edge[q * TILE_ROWS + p];
                    }
                }
            }
        }
        j += TILE_COLUMNS;
    }
}

/// Takes `v` times a column from some numbers, from place `from` up to `to`
pub fn less(x: &mut [f64], column: &[f64], start: usize, from: usize, to: usize, v: f64) {
    let w = Four::splat(-v);
    let mut i = from;
    while i + 4 <= to {
        Four::load(column, start + i).times_plus(w, Four::load(x, i)).store(x, i);
        i += 4;
    }
    while i < to {
        x[i] -= v * column[start + i];
        i += 1;
    }
}

/// The sum of the products of some numbers with a column
pub fn product(x: &[f64], column: &[f64], start: usize, from: usize, to: usize) -> f64 {
    let (mut a, mut b) = (Four::splat(0.0), Four::splat(0.0));
    let mut i = from;
    while i + 8 <= to {
        a = Four::load(column, start + i).times_plus(Four::load(x, i), a);
        b = Four::load(column, start + i + 4).times_plus(Four::load(x, i + 4), b);
        i += 8;
    }
    let mut sum = a.plus(b).sum();
    while i < to {
        sum += x[i] * column[start + i];
        i += 1;
    }
    sum
}
