use super::{Edge, Rings, Source, Sources};
use crate::clip::{Clipper, Weave};
use crate::error::{Place, ShapeErrorKind};
use crate::ids::{Id, PointId, Table};
use crate::vector::{V3, v3};

#[test]
fn sides_that_do_not_close_are_refused_with_the_place_and_not_with_a_panic() {
    let points: Table<PointId, V3> = [v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 0.0), v3(0.0, 4.0, 0.0)]
        .into_iter()
        .collect();
    let sources = Sources {
        first: 1,
        second: 0,
    };
    let side = |from, to| Edge {
        from: PointId::new(from),
        to: PointId::new(to),
        left: Source::new(0),
        right: sources.outside(),
    };
    let fill = |edges: &[Edge]| {
        let mut clipper = Clipper::new();
        clipper.next_edge = edges.len();
        let mut weave = Weave::default();
        let up = v3(0.0, 0.0, 1.0);
        Rings::new(edges, sources)
            .fill(Source::new(0), &points, up, &mut clipper, &mut weave)
            .map(|()| weave.corners.len())
    };
    let closed = [side(0, 1), side(1, 2), side(2, 0)];
    assert_eq!(fill(&closed), Ok(1));
    let refused = fill(&closed[..2]).unwrap_err();
    assert_eq!(refused.kind, ShapeErrorKind::Tangled);
    assert_eq!(refused.place, Some(Place::Space(points[PointId::new(2)])));
}
