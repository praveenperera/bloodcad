//! The same equations, eliminated by the library `faer`

use crate::cubes::Cubes;
use crate::fronts::{Plan, cube};
use crate::lines::add_up;
use crate::stiff::{Grip, MOVES, Resist};
use faer::dyn_stack::{MemBuffer, MemStack};
use faer::perm::Perm;
use faer::sparse::linalg::cholesky::{LltRef, SymbolicCholesky, SymmetricOrdering, factorize_symbolic_cholesky};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par, Side};

/// Threads of the library, from the environment
fn threads() -> Par {
    match std::env::var("BEND_THREADS").ok().and_then(|x| x.parse().ok()) {
        Some(n) if n > 1 => Par::rayon(n),
        _ => Par::Seq,
    }
}

/// A part that is ready to answer how it moves under any load
#[derive(Debug)]
pub struct Factor {
    symbolic: SymbolicCholesky<usize>,
    values: Vec<f64>,
}

/// The lower half of the equations, column after column
struct Lower {
    start: Vec<usize>,
    rows: Vec<usize>,
    values: Vec<f64>,
}

impl Lower {
    fn new(c: &Cubes, grips: &[Grip]) -> Lower {
        let near = neighbors(c);
        let mut start = vec![0];
        let mut rows = Vec::new();
        for (q, near) in near.iter().enumerate() {
            for y in 0..3 {
                rows.extend(3 * q + y..3 * q + 3);
                rows.extend(near[1..].iter().flat_map(|p| 3 * p..3 * p + 3));
                start.push(rows.len());
            }
        }
        let mut values = vec![0.0; rows.len()];
        let mut held: Vec<Vec<Grip>> = vec![Vec::new(); c.bits.len()];
        for &g in grips {
            held[g.bit].push(g);
        }
        let mut r = Resist::default();
        let full = r.full();
        let grains = if c.solid.is_empty() { Vec::new() } else { r.grains() };
        for (b, points) in c.points.as_chunks::<27>().0.iter().enumerate() {
            let own = cube(c, b, &held[b], &full, &grains, &mut r);
            for j in 0..27 {
                for i in j..27 {
                    let (p, q) = (points[i], points[j]);
                    let turned = p < q;
                    let (low, high) = (p.min(q), p.max(q));
                    let block = near[low].partition_point(|&x| x < high);
                    for x in 0..3 {
                        for y in 0..3 {
                            let v = own[(3 * j + y) * MOVES + 3 * i + x];
                            let (row, column) = if turned { (y, x) } else { (x, y) };
                            // a column starts at its own row, so those of its own point are fewer
                            if block > 0 || row >= column {
                                values[start[3 * low + column] + 3 * block + row - column] += v;
                            }
                        }
                    }
                }
            }
        }
        Lower { start, rows, values }
    }
}

/// The points from its own number on that each point shares a cube with, in order
fn neighbors(c: &Cubes) -> Vec<Vec<usize>> {
    let mut start = vec![0; c.places.len() + 1];
    for &q in &c.points {
        start[q + 1] += 1;
    }
    add_up(&mut start);
    let mut next = start.clone();
    let mut of = vec![0; c.points.len()];
    for (i, &q) in c.points.iter().enumerate() {
        of[next[q]] = i / 27;
        next[q] += 1;
    }
    (0..c.places.len())
        .map(|q| {
            let mut near: Vec<usize> = of[start[q]..start[q + 1]]
                .iter()
                .flat_map(|b| &c.points[27 * b..27 * b + 27])
                .copied()
                .filter(|&p| p >= q)
                .collect();
            near.sort_unstable();
            near.dedup();
            near
        })
        .collect()
}

impl Factor {
    /// Eliminates all points. `None` if something in it can move freely
    pub fn new(c: &Cubes, plan: Plan, grips: &[Grip]) -> Option<Factor> {
        let par = threads();
        let m = Lower::new(c, grips);
        let n = m.start.len() - 1;
        let pattern = SymbolicSparseColMatRef::new_checked(n, n, &m.start, None, &m.rows);
        let forward: Vec<usize> = plan.order().into_iter().flat_map(|q| 3 * q..3 * q + 3).collect();
        let mut back = vec![0; n];
        for (i, &q) in forward.iter().enumerate() {
            back[q] = i;
        }
        let order = Perm::new_checked(forward.into(), back.into(), n);
        let order =
            if cfg!(feature = "faer-amd") { SymmetricOrdering::Amd } else { SymmetricOrdering::Custom(order.as_ref()) };
        let symbolic = factorize_symbolic_cholesky(pattern, Side::Lower, order, Default::default()).ok()?;
        let mut values = vec![0.0; symbolic.len_val()];
        let need = symbolic.factorize_numeric_llt_scratch::<f64>(par, Default::default());
        symbolic
            .factorize_numeric_llt(
                &mut values,
                SparseColMatRef::new(pattern, &m.values),
                Side::Lower,
                Default::default(),
                par,
                MemStack::new(&mut MemBuffer::new(need)),
                Default::default(),
            )
            .ok()?;
        Some(Factor { symbolic, values })
    }

    /// How far each point moves under some loads at once, three numbers for each
    pub fn solve(&self, loads: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let par = threads();
        let n = loads[0].len();
        let mut all = loads.concat();
        let need = self.symbolic.solve_in_place_scratch::<f64>(loads.len(), par);
        LltRef::<'_, usize, f64>::new(&self.symbolic, &self.values).solve_in_place_with_conj(
            Conj::No,
            MatMut::from_column_major_slice_mut(&mut all, n, loads.len()),
            par,
            MemStack::new(&mut MemBuffer::new(need)),
        );
        all.chunks(n).map(<[f64]>::to_vec).collect()
    }
}
