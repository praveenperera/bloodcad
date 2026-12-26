use super::borders::Borders;
use super::outline::{Corner, Outline, Piece, Spot, Strand, reconnect};
use super::rings::Rings;
use crate::clip::Seam;
use crate::faces::{END_FACE, START_FACE};
use crate::ids::{Id, PointId};
use crate::tolerance::{JOIN, SPECK};
use crate::vector::{V2, v2};

#[test]
fn a_border_corner_on_two_rim_sides_stays_when_the_border_goes() {
    let at = [
        v2(-2.0, -2.0),
        v2(2.0, 2.0),
        v2(-2.0, 2.0),
        v2(2.0, -2.0),
        v2(0.0, 0.0),
        v2(0.0, 2.0),
    ];
    let rim = [1, 2, 3, 0];
    let outline = Outline::new(&at, &rim, &[[4, 5]], SPECK).unwrap();
    let crossing = outline.spot[4];
    let sides: Vec<_> = outline
        .notches
        .iter()
        .filter(|n| n.spot == crossing)
        .map(|n| n.side)
        .collect();
    assert_eq!(sides, [0, 2]);
    let kept = outline.spots_of_rim();
    assert!(kept[crossing]);
    assert!(!kept[outline.spot[5]]);

    let plain = Outline::new(&at[..4], &rim, &[], SPECK).unwrap();
    assert_eq!(plain.notches.len(), 2);
    assert_eq!(plain.notches[0].spot, plain.notches[1].spot);
    assert!(plain.spots_of_rim()[plain.notches[0].spot]);
}

/// A rim and borders already cut at all their meetings
fn drawing(at: &[V2], next: &[usize], lines: &[[usize; 2]], speck: f64) -> (Vec<Piece>, Borders) {
    let outline = Outline::new(at, next, lines, SPECK).unwrap();
    let pieces: Vec<_> = next
        .iter()
        .enumerate()
        .map(|(i, &next)| Piece {
            at: at[i],
            vertex: PointId::new(i),
            spot: Spot::new(i),
            next,
            across: Seam::edge(i, false),
            strand: Strand::Rim,
        })
        .collect();
    let lines: Vec<_> = lines
        .iter()
        .map(|ends| {
            ends.map(|i| Corner {
                at: at[i],
                vertex: PointId::new(i),
                spot: Spot::new(i),
            })
            .to_vec()
        })
        .collect();
    let borders = Borders::inside(&pieces, &lines, &outline, speck).unwrap();
    (pieces, borders)
}

#[test]
fn a_closed_island_leaves_a_hole_even_beside_a_narrow_margin() {
    for next in [[1, 2, 3, 0], [3, 0, 1, 2]] {
        let at = [
            v2(0.0, 0.0),
            v2(10.0, 0.0),
            v2(10.0, 10.0),
            v2(0.0, 10.0),
            v2(2.0, 0.01),
            v2(8.0, 0.01),
            v2(8.0, 4.0),
            v2(2.0, 4.0),
        ];
        let (mut pieces, borders) = drawing(&at, &next, &[[4, 5], [5, 6], [6, 7], [7, 4]], 0.1);
        borders.add_to(&mut pieces);
        reconnect(at.len(), &mut pieces);
        let parts = Rings::new(&pieces).unwrap().by_part().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].pieces.len(), 8);
        assert_eq!(parts[1].pieces.len(), 4);
        assert!(parts.iter().all(|part| part.is_up == (next[0] == 1)));
    }
}

#[test]
fn a_bridge_to_a_hole_is_not_a_neighbor_of_a_narrow_strip() {
    let at = [
        v2(0.0, 0.0),
        v2(10.0, 0.0),
        v2(20.0, 0.0),
        v2(20.0, 10.0),
        v2(10.0, 10.0),
        v2(10.0, 1.0),
        v2(0.0, 1.0),
        v2(0.0, 0.5),
        v2(7.0, 0.5),
        v2(8.0, 0.75),
        v2(8.0, 0.25),
    ];
    let next = [1, 2, 3, 4, 5, 6, 7, 0, 9, 10, 8];
    let (mut pieces, mut borders) = drawing(&at, &next, &[[1, 5], [7, 8]], SPECK);
    borders.add_to(&mut pieces);
    reconnect(at.len(), &mut pieces);
    let parts = Rings::new(&pieces).unwrap().by_part().unwrap();
    assert_eq!(parts.len(), 2);
    assert!(borders.drop_needless(&pieces, &parts, &[Some(START_FACE), Some(END_FACE)], 0.7));
    assert!(borders.is_empty());
}

#[test]
fn a_moved_border_must_not_cross_another_border() {
    let at = [
        v2(0.0, 0.0),
        v2(0.0, -1.0),
        v2(10.0, -1.0),
        v2(10.0, 0.0),
        v2(10.0, 10.0),
        v2(0.0, 10.0),
        v2(0.0, 0.1),
        v2(2.0, 0.03),
        v2(3.0, 1.0),
        v2(1.0, 1.0),
    ];
    let next = [1, 2, 3, 4, 5, 6, 0];
    let (pieces, mut borders) = drawing(&at, &next, &[[0, 3], [7, 8], [8, 9], [9, 7]], 0.1);
    let points = [PointId::new(0)].into();
    assert!(!borders.move_from(&points, &pieces).unwrap());
    let (pieces, mut clear) = drawing(&at[..7], &next, &[[0, 3]], 0.1);
    assert!(clear.move_from(&points, &pieces).unwrap());
}

#[test]
fn a_moved_border_cannot_bypass_a_corner_on_a_sloping_rim() {
    let at = [
        v2(0.0, 0.0),
        v2(5.0, 5.0 - JOIN * 0.5),
        v2(10.0, 10.0),
        v2(0.0, 10.0),
        v2(-1e-5, 0.0),
    ];
    let (pieces, mut borders) = drawing(&at, &[1, 2, 3, 4, 0], &[[4, 2]], SPECK);
    assert!(!borders.is_empty());
    assert!(
        !borders
            .move_from(&[PointId::new(4)].into(), &pieces)
            .unwrap()
    );
}

#[test]
fn a_moved_border_must_stay_inside_the_rim() {
    for next in [[1, 2, 3, 4, 5, 0], [5, 0, 1, 2, 3, 4]] {
        // the new midpoint is at (-5e-6, 5), on either side of the bend
        for (bend, inside) in [(-3e-6, false), (-7e-6, true)] {
            let at = [
                v2(0.0, 0.0),
                v2(10.0, 0.0),
                v2(10.0, 10.0),
                v2(0.0, 10.0),
                v2(bend, 5.0),
                v2(-1e-5, 0.0),
            ];
            let (mut pieces, mut borders) = drawing(&at, &next, &[[0, 3]], SPECK);
            assert!(!borders.is_empty());
            borders.add_to(&mut pieces);
            reconnect(at.len(), &mut pieces);
            let moved = borders
                .move_from(&[PointId::new(0)].into(), &pieces)
                .unwrap();
            assert_eq!(moved, inside);
        }
    }
}

#[test]
fn a_moved_border_cannot_restore_a_removed_notch() {
    let at = [
        v2(0.0, 0.0),
        v2(10.0, 0.0),
        v2(10.0, 10.0),
        v2(0.0, 10.0),
        v2(3e-6, 1e-5),
    ];
    let (mut pieces, mut borders) = drawing(&at, &[1, 2, 3, 4, 0], &[[0, 2]], SPECK);
    assert!(!borders.is_empty());
    // the left side runs straight again after the notch at 4 goes away
    pieces.pop();
    pieces[3].next = 0;
    assert!(
        !borders
            .move_from(&[PointId::new(0)].into(), &pieces)
            .unwrap()
    );
}

#[test]
fn a_collapsed_ring_inside_a_downward_face_stays_alone() {
    let at = [
        v2(0.0, 0.0),
        v2(0.0, 4.0),
        v2(4.0, 4.0),
        v2(4.0, 0.0),
        v2(1.0, 1.0),
        v2(1.0, 1.0),
    ];
    let (pieces, _) = drawing(&at, &[1, 2, 3, 0, 5, 4], &[], SPECK);
    let parts = Rings::new(&pieces).unwrap().by_part().unwrap();
    assert_eq!(parts.len(), 2);
    assert!(!parts[1].is_up);
    assert_eq!(parts[1].pieces, [4, 5]);
}
