//! Pieces of outlines that meet at their ends

use std::collections::HashMap;

use feruscad_kernel::{Chain, Path, ShapeError, V2, V3, v2, v3};

use super::{DxfOutline, JOIN};

/// Curves that hang together, seen from above. They run at one height
#[derive(Debug)]
pub(super) struct Piece {
    /// The number of its entity
    pub(super) order: usize,
    pub(super) layer: String,
    pub(super) height: f64,
    pub(super) path: Path,
}

/// One end of a piece. The start of piece i is 2i, and its end is 2i + 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct End(usize);

impl End {
    fn piece(self) -> usize {
        self.0 / 2
    }

    /// Whether the piece runs backward when it is entered here
    fn is_last(self) -> bool {
        self.0 % 2 == 1
    }

    fn other(self) -> Self {
        Self(self.0 ^ 1)
    }

    fn at(self, pieces: &[Piece]) -> V3 {
        let piece = &pieces[self.piece()];
        let curves = piece.path.curves();
        let at = match (self.is_last(), curves) {
            (false, [first, ..]) => first.from_point(),
            (true, [.., last]) => last.to_point(),
            (_, []) => V2::default(),
        };
        v3(at.x, at.y, piece.height)
    }
}

/// The end that each end meets, for ends that have each other and nothing else
fn mates(pieces: &[Piece]) -> Vec<Option<End>> {
    let count = 2 * pieces.len();
    let mut near: Vec<Vec<End>> = vec![Vec::new(); count];
    let mut cells: HashMap<[i64; 3], Vec<End>> = HashMap::new();
    for h in (0..count).map(End) {
        let at = h.at(pieces);
        // everything in one cell is close enough to meet
        let cell = [2.0 * at.x, 2.0 * at.y, at.z].map(|x| (x / JOIN).floor() as i64);
        let around = |i: usize, reach: i64| cell[i] - reach..=cell[i] + reach;
        for i in around(0, 2) {
            for j in around(1, 2) {
                for k in around(2, 1) {
                    for &g in cells.get(&[i, j, k]).into_iter().flatten() {
                        let way = g.at(pieces) - at;
                        let is_near = way.z.abs() <= JOIN && v2(way.x, way.y).len() <= JOIN;
                        if is_near {
                            near[g.0].push(h);
                            near[h.0].push(g);
                        }
                    }
                }
            }
        }
        let here = cells.entry(cell).or_default();
        // three ends already make a place where nothing joins, and a file with all ends at one
        // place would take forever
        if here.len() < 3 {
            here.push(h);
        }
    }
    let only = |h: usize| match near[h][..] {
        [mate] if near[mate.0].len() == 1 => Some(mate),
        _ => None,
    };
    (0..count).map(only).collect()
}

/// Puts pieces together where exactly two of their ends meet at one height. Each outline has the
/// number of its first entity
pub(super) fn join(pieces: &[Piece]) -> Result<Vec<(usize, DxfOutline)>, ShapeError> {
    let mates = mates(pieces);
    let mut is_used = vec![false; pieces.len()];
    let mut out = Vec::new();
    // chains with loose ends begin at one, and what is left afterwards runs in circles
    let loose = (0..mates.len()).filter(|&h| mates[h].is_none());
    for first in loose.chain(0..mates.len()).map(End) {
        if is_used[first.piece()] {
            continue;
        }
        let mut row = vec![first];
        is_used[first.piece()] = true;
        let mut end = first.other();
        while let Some(next) = mates[end.0]
            && !is_used[next.piece()]
        {
            is_used[next.piece()] = true;
            row.push(next);
            end = next.other();
        }
        let is_ring = mates[end.0] == Some(first);
        let paths = row.iter().map(|h| (&pieces[h.piece()].path, h.is_last()));
        let chain = Chain::of_paths(paths, is_ring)?;
        let orders = row.iter().map(|h| pieces[h.piece()].order);
        let piece = &pieces[first.piece()];
        let outline = DxfOutline {
            layer: piece.layer.clone(),
            height: piece.height,
            chain,
        };
        out.push((orders.min().unwrap_or(piece.order), outline));
    }
    Ok(out)
}
