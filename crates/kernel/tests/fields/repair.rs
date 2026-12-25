//! Broken meshes that a grid turns into solids

use std::f64::consts::TAU;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{
    FieldErrorKind, Id, Mesh, ORIGIN, RingOptions, Solid, ThinParts, V3, sphere, v3,
};

use super::{assert_near, assert_sound, assert_too_thin, boxed, cells, centered, kind_of, miss};

fn mesh(places: impl IntoIterator<Item = [V3; 3]>) -> Mesh {
    Mesh::from_places(&places.into_iter().collect::<Vec<_>>()).unwrap()
}

fn turned([a, b, c]: [V3; 3]) -> [V3; 3] {
    [a, c, b]
}

fn repaired(m: &Mesh, cell: f64) -> Solid {
    let s = m.voxel_repair(cells(cell), ThinParts::Refuse).unwrap();
    assert_sound(&s);
    s
}

#[test]
fn winding_numbers_tell_inside_from_outside_and_stay_useful_with_holes() {
    let s = sphere(10.0, RingOptions::default())
        .unwrap()
        .cut(&centered(4.0, 4.0, 40.0))
        .unwrap();
    let places: Vec<V3> = (0..400)
        .map(|k| {
            let (i, j) = (k / 10, k % 10);
            v3(
                f64::from(i) * 0.61 - 12.0,
                f64::from(j) * 2.3 - 11.0,
                f64::from(i * j % 7) * 3.1 - 10.0,
            )
        })
        .collect();
    let turns = s.to_mesh().winding_numbers(&places).unwrap();
    let inside = s.to_mesh().surrounds(&places).unwrap();
    for (k, &p) in places.iter().enumerate() {
        assert_near(turns[k], if s.contains(p) { 1.0 } else { 0.0 }, 1e-9);
        assert_eq!(inside[k], s.contains(p));
    }
    let count = inside.iter().filter(|&&is| is).count();
    assert!((51..350).contains(&count));
    // the cube without its top. The center sees five sixths of a full turn
    let c = centered(10.0, 10.0, 10.0);
    let open = mesh(c.places().filter(|t| !t.iter().all(|p| p.z > 4.0)));
    assert_eq!(open.triangles().len(), 10);
    assert_near(open.winding_numbers(&[ORIGIN]).unwrap()[0], 5.0 / 6.0, 1e-9);
    assert_eq!(
        kind_of(open.winding_numbers(&[v3(f64::NAN, 0.0, 0.0)])),
        FieldErrorKind::BadSize
    );
}

#[test]
fn a_mesh_without_triangles_is_refused() {
    let none = Mesh::new(vec![ORIGIN], Vec::new()).unwrap();
    let sampling = cells(1.0);
    assert_eq!(
        kind_of(none.voxel_repair(sampling, ThinParts::Refuse)),
        FieldErrorKind::EmptyMesh
    );
    assert_eq!(kind_of(none.to_field(sampling)), FieldErrorKind::EmptyMesh);
    assert_eq!(
        kind_of(none.surrounds(&[ORIGIN])),
        FieldErrorKind::EmptyMesh
    );
}

#[test]
fn repair_closes_holes_turns_meshes_around_and_joins_crossing_shells() {
    let c = centered(10.0, 10.0, 10.0);
    // one triangle is missing
    let open = mesh(c.places().skip(1));
    assert!(open.clone().to_solid().is_err());
    assert!(miss(&repaired(&open, 0.25), 1000.0) < 0.06);
    assert!(miss(&repaired(&mesh(c.places().map(turned)), 0.25), 1000.0) < 0.01);
    // two boxes through each other as one bag of triangles
    let by = v3(5.0, 3.0, 2.0);
    let both = c.places().chain(c.places().map(|t| t.map(|p| p + by)));
    let joined = repaired(&mesh(both), 0.25);
    assert!(miss(&joined, 2000.0 - 5.0 * 7.0 * 8.0) < 0.01);
}

#[test]
fn repair_goes_on_without_thin_parts_when_told_to() {
    // a block with a fin and a separate grain, both thinner than the cells
    let fin = boxed(v3(0.1, 6.0, 6.0), v3(5.05, 0.0, 0.0));
    let grain = boxed(v3(0.2, 0.2, 0.2), v3(20.0, 0.0, 0.0));
    let block = centered(10.0, 10.0, 10.0).union(&fin).unwrap();
    // a closed mesh and one with a hole take different ways
    for skip in [0, 1] {
        let m = mesh(block.places().skip(skip).chain(grain.places()));
        assert_too_thin(m.voxel_repair(cells(0.5), ThinParts::Refuse), 0.5);
        let s = m.voxel_repair(cells(0.5), ThinParts::LeaveOut).unwrap();
        assert_sound(&s);
        assert_eq!(s.shell_count(), 1);
        assert!(miss(&s, 1000.0) < 0.02);
    }
}

#[test]
fn the_skin_over_a_hole_ends_at_the_outermost_points() {
    // two cups without a bottom, one inside the other. Just below them both count, which makes more
    // than one half
    let cups = [20.0, 16.0].map(|wide| {
        boxed(v3(wide, wide, 6.0), v3(0.0, 0.0, wide / 20.0 - 1.0))
            .places()
            .filter(|t| !t.iter().all(|p| p.z < 0.0))
            .map(|t| t.map(|p| v3(p.x, p.y, p.z.max(-3.0))))
            .collect::<Vec<_>>()
    });
    let s = repaired(&mesh(cups.concat()), 0.5);
    // between the two rims only one counts, so the skin bends up there
    assert!((2200.0..2400.0).contains(&s.volume()));
    assert_near(s.bounds().low.z, -3.0, 1e-2);
}

#[test]
fn repair_joins_shells_that_overlap_by_a_thin_film() {
    let a = centered(10.0, 10.0, 10.0);
    let both = |x: f64| {
        let next = a.places().map(move |t| t.map(|p| p + v3(x, 0.0, 0.0)));
        mesh(a.places().chain(next))
    };
    // the film is 0.2 mm thick and lies between two samples
    let whole = repaired(&both(9.8), 0.62);
    assert_eq!(whole.shell_count(), 1);
    assert!(miss(&whole, 1980.0) < 0.02);
    // with a gap in place of the film, it is refused
    let gap = both(10.2).voxel_repair(cells(0.65), ThinParts::Refuse);
    assert_near(assert_too_thin(gap, 0.65).unwrap().x, 5.1, 0.11);
}

#[test]
fn a_mesh_with_a_split_seam_is_repaired_and_its_patches_are_no_lost_bodies() {
    let ball = sphere(10.0, RingOptions::default()).unwrap();
    for torn in [0, 40, 90] {
        // the triangles around one point get their own points, a hair off
        let torn = Id::new(torn);
        let places = ball.triangles().map(|t| {
            let is_torn = t.sides().iter().any(|&h| ball.corners()[h] == torn);
            let hair = if is_torn { 1.000001 } else { 1.0 };
            ball.triangle(t).map(|p| p * hair)
        });
        let made = repaired(&mesh(places), 0.5);
        assert_eq!(made.shell_count(), 1);
        assert!(miss(&made, ball.volume()) < 0.01);
    }
}

#[test]
fn a_grid_repair_turns_surfaces_that_face_the_wrong_way() {
    let one = boxed(v3(10.0, 10.0, 10.0), v3(0.0, 0.0, 5.0));
    let two = boxed(v3(10.0, 10.0, 10.0), v3(5.0, 5.0, 2.0));
    let ball = sphere(10.0, RingOptions::default()).unwrap();
    let hollow = one
        .cut(&boxed(v3(6.0, 6.0, 6.0), v3(0.0, 0.0, 5.0)))
        .unwrap();
    let small = boxed(v3(6.0, 6.0, 6.0), v3(12.0, 0.0, 5.0));
    let by = v3(20.0, 0.0, 0.0);
    let away = hollow.places().map(|t| turned(t.map(|p| p + by)));
    let capped = ball
        .places()
        .map(|t| if t[0].z > 4.0 { turned(t) } else { t });
    let cases = [
        // two that overlap
        (
            mesh(one.places().chain(two.places().map(turned))),
            1825.0,
            1,
        ),
        // a ball whose cap is turned
        (mesh(capped), ball.volume(), 1),
        // a hollow box that is inside out beside a good one
        (mesh(one.places().chain(away)), 1784.0, 3),
        // two apart
        (
            mesh(one.places().chain(small.places().map(turned))),
            1216.0,
            2,
        ),
    ];
    for (m, volume, shells) in &cases {
        for thin in [ThinParts::Refuse, ThinParts::LeaveOut] {
            let s = m.voxel_repair(cells(0.5), thin).unwrap();
            assert_sound(&s);
            assert_eq!(s.shell_count(), *shells);
            assert_near(s.volume(), *volume, 0.02 * volume);
        }
    }
}

#[test]
fn a_skin_far_from_all_triangles_is_where_the_true_distances_put_it() {
    // in the middle of a tube of this length the winding number is one half and hardly changes, so
    // only the distance to the wall, many cells away, tells where the skin goes
    for n in [24, 32] {
        let corner = |k: usize, z: f64| {
            let turn = TAU * k as f64 / n as f64;
            v3(6.0 * cos(turn), 6.0 * sin(turn), z)
        };
        let open = mesh((0..n).flat_map(|k| {
            let [a, b, c, d] =
                [(k, -3.5), (k + 1, -3.5), (k + 1, 3.5), (k, 3.5)].map(|(k, z)| corner(k % n, z));
            [[a, b, c], [a, c, d]]
        }));
        let measured = open.to_field(cells(0.8)).unwrap().to_solid().unwrap();
        let s = repaired(&open, 0.8);
        assert_eq!(s.triangle_count(), 2232);
        assert!(s.is_same_as(&measured));
    }
}
