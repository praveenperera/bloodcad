//! Inner corners, which the cells have to follow before any number can be trusted
//!
//! The stress of a coarse cell with the end of a slit in it looks calm, as the cell cannot open the
//! slit. Nothing in the numbers tells that, so the shape has to

use crate::bend::cut::Bits;
use crate::bend::lattice::{Frame, Lattice};
use crate::bend::space::place;
use crate::bend::stress::{FLAT, LONGEST, Near};

/// Cells at an inner corner are at most this share of the material behind it
const SHARE: f64 = 0.2;

/// Asks for finer cells where a bit has an inner corner in it. False if there is nothing to do
pub(crate) fn ask_at_inner_corners(near: &Near, l: &mut Lattice, bits: &Bits) -> bool {
    let mut is_any = false;
    for cell in 0..l.cells.len() {
        let own = bits.pieces_of[cell] as usize..bits.pieces_of[cell + 1] as usize;
        let own = &bits.pieces[own];
        if own.len() < 2 {
            continue;
        }
        let corners = l.places(&l.cells[cell]);
        let size = bloodcad_trig::cbrt(6.0 * Frame::new(corners).volume);
        let sides: Vec<_> = own
            .iter()
            .map(|p| {
                let mut at = [0.0; 4];
                for shares in &p.outline {
                    for (to, x) in at.iter_mut().zip(shares) {
                        *to += x / p.outline.len() as f64;
                    }
                }
                let normal = near.skin.normal(p.triangle).unit();
                (p.bit, place(&corners, at), normal)
            })
            .collect();
        let mut least = f64::INFINITY;
        for (n, a) in sides.iter().enumerate() {
            let sees = |b: &&(u32, _, bloodcad_kernel::V3)| {
                let way = b.1 - a.1;
                let slack = 1e-6 * size;
                a.0 == b.0 && a.2.dot(b.2) < FLAT && a.2.dot(way) > slack && b.2.dot(way) < -slack
            };
            if sides[..n].iter().any(|b| sees(&b)) {
                for side in [Some(a), sides[..n].iter().find(sees)]
                    .into_iter()
                    .flatten()
                {
                    least = least.min(near.depth(side.1 - side.2 * 1e-6, -side.2, LONGEST));
                }
            }
        }
        if size > SHARE * least {
            // three halvings make a cell half as wide
            let times =
                (3.0 * bloodcad_trig::ln(size / (SHARE * least)) / std::f64::consts::LN_2).ceil();
            l.cells[cell].wanted = times.clamp(1.0, 3.0) as u8;
            is_any = true;
        }
    }
    is_any
}
