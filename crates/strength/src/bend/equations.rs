//! Forces and movements of all nodes, solved by elimination

use std::sync::Arc;

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::sparse::linalg::cholesky::{
    LltRef, SymbolicCholesky, SymmetricOrdering, factorize_symbolic_cholesky,
};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par, Side};

use feruscad_kernel::{V3, in_parallel};

use crate::bend::space::Space;
use crate::bend::stiff::Table;

/// The lower half of a symmetric table with a block of 3 by 3 for each pair of nodes, column after
/// column
pub(crate) struct Lower {
    start: Vec<usize>,
    rows: Vec<usize>,
    values: Vec<f64>,
}

impl Lower {
    /// Adds up what all bits do
    pub(crate) fn new(s: &Space, bits: usize, table: impl Fn(usize) -> Table + Sync) -> Self {
        let count = s.places.len();
        let free: Vec<Vec<u32>> = (0..bits)
            .map(|b| {
                let nodes = (0..10).flat_map(|n| s.terms(b, n));
                let mut nodes: Vec<u32> = nodes.map(|&(node, _)| node).collect();
                nodes.sort_unstable();
                nodes.dedup();
                nodes
            })
            .collect();
        let mut near: Vec<Vec<u32>> = vec![Vec::new(); count];
        for nodes in &free {
            for (i, &p) in nodes.iter().enumerate() {
                near[p as usize].extend(&nodes[i..]);
            }
        }
        for own in &mut near {
            own.sort_unstable();
            own.dedup();
        }
        let mut start = Vec::with_capacity(3 * count + 1);
        start.push(0);
        let mut rows = Vec::new();
        for (p, near) in near.iter().enumerate() {
            for axis in 0..3 {
                rows.extend(3 * p + axis..3 * p + 3);
                rows.extend(near[1..].iter().flat_map(|&q| {
                    let q = 3 * q as usize;
                    q..q + 3
                }));
                start.push(rows.len());
            }
        }
        let mut values = vec![0.0; rows.len()];
        let numbers: Vec<usize> = (0..bits).collect();
        for chunk in numbers.chunks(4096) {
            let parts: Vec<&[usize]> = chunk.chunks(128).collect();
            let tables = in_parallel(&parts, |part| {
                part.iter().map(|&b| table(b)).collect::<Vec<Table>>()
            });
            for (&b, table) in chunk.iter().zip(tables.iter().flatten()) {
                for i in 0..10 {
                    for j in 0..10 {
                        for &(row, x) in s.terms(b, i) {
                            for &(column, y) in s.terms(b, j) {
                                if row < column {
                                    continue;
                                }
                                let (row, column, much) = (row as usize, column as usize, x * y);
                                let block = near[column].partition_point(|&q| (q as usize) < row);
                                for q in 0..3 {
                                    let from = start[3 * column + q] + 3 * block;
                                    for p in 0..3 {
                                        // the first block of a column starts at its own row
                                        if block > 0 || p >= q {
                                            values[from + p - q] +=
                                                much * table[3 * i + p][3 * j + q];
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Self {
            start,
            rows,
            values,
        }
    }

    fn pattern(&self) -> SymbolicSparseColMatRef<'_, usize> {
        let n = self.start.len() - 1;
        SymbolicSparseColMatRef::new_checked(n, n, &self.start, None, &self.rows)
    }

    /// The largest entry on the diagonal
    pub(crate) fn max_diagonal(&self) -> f64 {
        let n = self.start.len().saturating_sub(1);
        (0..n)
            .map(|c| self.values[self.start[c]])
            .fold(0.0, f64::max)
    }

    /// Adds a spring of stiffness `hard` along unit vector `axis` at one free node
    pub(crate) fn pin(&mut self, node: usize, axis: V3, hard: f64) {
        let v = [axis.x, axis.y, axis.z];
        for q in 0..3 {
            let from = self.start[3 * node + q];
            for p in q..3 {
                self.values[from + p - q] += hard * v[p] * v[q];
            }
        }
    }
}

// on one thread, as several ones wait for each other in a loop that takes minutes when the machine is
// busy, and seconds at most are won here

/// In what order to take the nodes, so that few numbers are needed
#[derive(Clone)]
pub(crate) struct Order(Arc<SymbolicCholesky<usize>>);

impl Order {
    /// Nothing if there is no room for it
    pub(crate) fn new(m: &Lower) -> Option<Self> {
        let how = SymmetricOrdering::Amd;
        let found = factorize_symbolic_cholesky(m.pattern(), Side::Lower, how, Default::default());
        Some(Self(Arc::new(found.ok()?)))
    }
}

/// A part that is ready to tell how it moves under any load
pub(crate) struct Factor {
    symbolic: Order,
    values: Vec<f64>,
}

impl Factor {
    /// Nothing if something in the part can move freely
    pub(crate) fn new(m: &Lower, order: Order) -> Option<Self> {
        let par = Par::Seq;
        let symbolic = &order.0;
        let mut values = vec![0.0; symbolic.len_val()];
        let need = symbolic.factorize_numeric_llt_scratch::<f64>(par, Default::default());
        symbolic
            .factorize_numeric_llt(
                &mut values,
                SparseColMatRef::new(m.pattern(), &m.values),
                Side::Lower,
                Default::default(),
                par,
                MemStack::new(&mut MemBuffer::new(need)),
                Default::default(),
            )
            .ok()?;
        Some(Self {
            symbolic: order,
            values,
        })
    }

    /// Turns loads, one after the other in one list, into the movements that they cause
    pub(crate) fn solve(&self, loads: &mut [f64], count: usize) {
        if count == 0 {
            return;
        }
        let n = loads.len() / count;
        let par = Par::Seq;
        let need = self.symbolic.0.solve_in_place_scratch::<f64>(count, par);
        LltRef::<'_, usize, f64>::new(&self.symbolic.0, &self.values).solve_in_place_with_conj(
            Conj::No,
            MatMut::from_column_major_slice_mut(loads, n, count),
            par,
            MemStack::new(&mut MemBuffer::new(need)),
        );
    }
}
