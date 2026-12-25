//! Textures on round walls, on whole turned faces and on free surfaces take up what integrals over the
//! exact surface say

use feruscad_kernel::DetailErrorKind;
use feruscad_stress::skins::{FreeWall, Host, TextureRun, Turning};

/// Judges textures that all have to come out
#[track_caller]
fn assert_right(run: TextureRun, seeds: impl IntoIterator<Item = u64>) {
    for seed in seeds {
        let v = run.judge(seed);
        assert_eq!(v.faults, [""; 0], "{} {seed}", run.name());
        assert!(v.is_built, "{} {seed} has no solid", run.name());
    }
}

/// Judges a texture that is refused for a good reason
#[track_caller]
fn assert_refused(run: TextureRun, seed: u64, why: DetailErrorKind) {
    let v = run.judge(seed);
    assert_eq!(v.faults, [""; 0]);
    assert_eq!(v.refused.map(|e| e.kind), Some(why));
}

#[test]
fn pieces_of_texture_on_walls() {
    for host in Host::ALL {
        assert_right(TextureRun::Patch(host), 1..4);
    }
}

#[test]
fn bands_of_texture_around_walls() {
    for host in Host::ALL {
        assert_right(TextureRun::Band(host), 1..4);
    }
}

#[test]
fn textures_over_all_of_a_turned_face() {
    assert_right(TextureRun::Whole(Turning::Vase), 1..4);
    // these are as high as their face
    assert_right(TextureRun::Whole(Turning::Flush), 6..10);
    assert_right(TextureRun::Whole(Turning::Pod), [2, 7]);
    assert_right(TextureRun::Whole(Turning::Ring), [3]);
}

#[test]
fn bowls_and_funnels_keep_their_height_under_a_texture() {
    // the second bowl has a flat lower side, and the third a sliver along its sharp rim
    assert_right(TextureRun::Whole(Turning::Bowl), [1, 172, 559]);
    assert_right(TextureRun::Whole(Turning::Funnel), [2, 4]);
}

#[test]
fn a_texture_deeper_than_its_wall_or_the_round_of_its_part_is_refused() {
    assert_refused(
        TextureRun::Whole(Turning::Bowl),
        208,
        DetailErrorKind::OffFace,
    );
    assert_refused(
        TextureRun::Whole(Turning::Funnel),
        6,
        DetailErrorKind::OffFace,
    );
    assert_refused(
        TextureRun::Whole(Turning::Pod),
        14,
        DetailErrorKind::TooDeep,
    );
    // this one came out over the rim without a hole, and the funnel lost 0.19 mm of its height
    let thin = TextureRun::Whole(Turning::Funnel);
    assert_refused(thin, 81070, DetailErrorKind::OffFace);
}

#[test]
fn textures_on_free_walls_and_pipes() {
    assert_right(TextureRun::Free(FreeWall::Shade), 1..3);
    // the last one runs out on facets as coarse as its own cells
    assert_right(TextureRun::Free(FreeWall::Sheet), [1, 2, 31009]);
    assert_right(TextureRun::Free(FreeWall::Pipe), 1..3);
}

#[test]
fn a_texture_with_coarse_cells_follows_a_surface_pulled_by_uneven_points() {
    // in the first one the two sides of the tool lie close at the edge, and the second had a single
    // cell
    assert_right(TextureRun::Free(FreeWall::Pulled), [7184, 172]);
    let pulled = TextureRun::Free(FreeWall::Pulled);
    assert_refused(pulled, 33, DetailErrorKind::TooDeep);
    // this one folds in a bend that is narrower than the net of the judge
    assert_refused(pulled, 982, DetailErrorKind::TooDeep);
}
