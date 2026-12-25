use feruscad_kernel::{BoxPosition, Id, Mesh, ORIGIN, Solid, V3, block, v3};

use super::{Answer, Case, Fault, Made, Verdict, has_film, surrounds};

fn cube(position: BoxPosition) -> Solid {
    block(v3(4.0, 4.0, 4.0), position).unwrap()
}

#[test]
fn the_judge_notices_a_wrong_side() {
    let a = cube(BoxPosition::Center(v3(0.0, 0.0, 2.0)));
    // the block stands on the ground
    assert!((surrounds(&a, v3(0.5, 0.25, 1.0)) - 1.0).abs() < 1e-9);
    assert!(surrounds(&a, v3(0.5, 0.25, 4.5)).abs() < 1e-9);
    let mut v = Verdict::default();
    let there = Answer::Solid(a);
    v.expect(Made::Union, &there, v3(0.0, 0.0, 5.0), true);
    v.expect(Made::Union, &there, v3(0.0, 0.0, 1.0), true);
    v.expect(Made::Intersect, &Answer::Nothing, v3(0.0, 0.0, 1.0), true);
    let wanted = [
        (Made::Union, Fault::Membership),
        (Made::Intersect, Fault::Membership),
    ];
    assert_eq!(v.faults, wanted);
}

#[test]
fn the_judge_notices_a_film() {
    // two blocks in one mesh, as a Boolean would leave them if it kept what lies between
    for (gap, films) in [(0.0, true), (0.001, false)] {
        let mut points: Vec<V3> = Vec::new();
        let mut triangles: Vec<[u32; 3]> = Vec::new();
        for at in [ORIGIN, v3(4.0 + gap, 1.0, 1.0)] {
            let b = cube(BoxPosition::Center(at));
            let before = points.len();
            points.extend(b.points().iter());
            triangles.extend(
                b.to_mesh()
                    .triangles()
                    .iter()
                    .map(|t| t.map(|p| u32::try_from(p.row() + before).expect("sixteen points"))),
            );
        }
        let both = Mesh::new(points, triangles).unwrap().to_solid().unwrap();
        let c = Case {
            p: both.clone(),
            q: block(v3(1.0, 1.0, 1.0), BoxPosition::Corner(ORIGIN)).unwrap(),
        };
        assert_eq!(has_film(&both, &c), films, "{gap}");
    }
}

#[test]
fn the_judge_notices_a_triangle_under_the_wrong_face_number() {
    let c = Case {
        p: cube(BoxPosition::Corner(ORIGIN)),
        q: cube(BoxPosition::Corner(v3(1.0, 1.0, 1.0))),
    };
    let mut v = Verdict::default();
    v.trace(&c.p.cut(&c.q).unwrap(), &c, true, 1);
    assert_eq!((v.named, v.misnamed), (24, 0));
    assert!(v.astray < 1e-9);
    // the same solid with its two inputs exchanged
    v.trace(&c.q.cut(&c.p).unwrap(), &c, true, 1);
    assert_eq!(v.named, 48);
    assert!(v.misnamed > 12, "{}", v.misnamed);
}
