//! Proofs that Kani checks about the sides of edges, which keep a mesh closed

use super::{BLOCKED, Clipper, EdgeSide, Node, Seam};
use crate::ids::{Id, PointId, Side};
use crate::vector::V2;

fn any_edge_side() -> EdgeSide {
    EdgeSide {
        edge: kani::any(),
        back: kani::any(),
    }
}

#[kani::proof]
fn each_side_of_an_edge_has_a_row_of_its_own() {
    let (a, b) = (any_edge_side(), any_edge_side());
    assert_eq!(a.across().across(), a);
    assert_ne!(a.across(), a);
    assert_eq!(a.across().edge(), a.edge());
    assert_eq!(a.row() == b.row(), a == b);
}

/// Two loops of corners, linked in any way, and a bridge between any corner of one and any of the
/// other
#[kani::proof]
#[kani::unwind(7)]
fn a_bridge_makes_one_loop_of_two_and_keeps_all_edges() {
    const N: usize = 4;
    let next: [usize; N] = kani::any();
    let mut clipper = Clipper::new();
    clipper.next_edge = kani::any();
    kani::assume(clipper.next_edge < 1000);
    for i in 0..N {
        kani::assume(next[i] < N);
        for j in 0..i {
            kani::assume(next[i] != next[j]);
        }
    }
    let mut prev = [0; N];
    for i in 0..N {
        prev[next[i]] = i;
    }
    for i in 0..N {
        clipper.nodes.push(Node {
            at: V2 { x: 0.0, y: 0.0 },
            vertex: PointId::new(i),
            opposite: Seam::Side(Side::new(i)),
            prev: prev[i],
            next: next[i],
            quality: BLOCKED,
        });
    }
    let (a, b): (usize, usize) = (kani::any(), kani::any());
    kani::assume(a < N && b < N && a != b);
    // the corners of both loops, which have none in common
    let (mut length, mut other_length) = (0, 0);
    let mut i = a;
    for _ in 0..N {
        kani::assume(i != b);
        i = next[i];
        length += 1;
        if i == a {
            break;
        }
    }
    let mut i = b;
    for _ in 0..N {
        i = next[i];
        other_length += 1;
        if i == b {
            break;
        }
    }
    let edge = clipper.next_edge;
    clipper.bridge(a, b);
    let nodes = &clipper.nodes;
    assert_eq!(nodes.len(), N + 2);
    for i in 0..N + 2 {
        assert_eq!(nodes[nodes[i].next].prev, i);
        assert_eq!(nodes[nodes[i].prev].next, i);
    }
    // each old edge is still there, between the same points and with the same side beyond it
    for i in 0..N {
        let now = &nodes[if i == a { N } else { i }];
        assert_eq!(now.vertex, PointId::new(i));
        assert_eq!(now.opposite, Seam::Side(Side::new(i)));
        assert_eq!(nodes[now.next].vertex, PointId::new(next[i]));
    }
    // the bridge has one side in each direction
    assert_eq!(nodes[a].next, b);
    assert_eq!(nodes[a].opposite, Seam::edge(edge, true));
    assert_eq!(nodes[N + 1].next, N);
    assert_eq!(nodes[N + 1].vertex, PointId::new(b));
    assert_eq!(nodes[N + 1].opposite, Seam::edge(edge, false));
    // one loop has all corners of both
    let mut i = a;
    let mut steps = 0;
    for _ in 0..N + 2 {
        i = nodes[i].next;
        steps += 1;
        if i == a {
            break;
        }
    }
    assert!(i == a && steps == length + other_length + 2);
    kani::cover!(length == 1 && other_length == 3);
    kani::cover!(length == 2 && other_length == 2);
}
