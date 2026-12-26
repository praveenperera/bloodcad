use super::depth_across;
use crate::tolerance::SPECK;
use crate::vector::v3;

#[test]
fn rounding_moves_a_triangle_across_its_plane_by_one_step_at_most() {
    // the steps at 524 m are 0.0625 mm
    let out = 524_288.0;
    let slanted = [
        v3(out, out, out),
        v3(out - 4.0, out + 4.0, out),
        v3(out - 4.0, out, out + 4.0),
    ];
    let normal = (slanted[1] - slanted[0]).cross(slanted[2] - slanted[0]);
    let depth = depth_across(slanted, normal * (1.0 / normal.len()));
    assert!((depth - 0.0625).abs() < 1e-6, "{depth}");
    // steps along x say nothing about a level triangle
    let level = [v3(out, 0.0, 5.0), v3(out, 4.0, 5.0), v3(0.0, 0.0, 5.0)];
    assert_eq!(depth_across(level, v3(0.0, 0.0, 1.0)), SPECK);
}
