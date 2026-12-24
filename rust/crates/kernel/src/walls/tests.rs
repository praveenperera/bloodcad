//! The quick look for the faces across against the definition of a span

use super::*;
use crate::test_support::ringed_plate;

/// The triangles that a way through the material shorter than `most` leads to from triangle `t`,
/// from a look at all
fn ends_of_ways(looks: &Looks<'_>, t: Triangle, most: f64) -> Vec<Triangle> {
    let Looks {
        solid: s,
        sides,
        search,
    } = looks;
    let normal = sides.units[t];
    let floor = Floor::new(s.triangle(t), normal, normal * -1.0);
    let is_end = |u: &Triangle| {
        if sides.units[*u].dot(normal) > -search.steep {
            return false;
        }
        let far = Ceiling::of(s, *u);
        let shared = floor.shared(&far);
        let is_below = |least| shared.iter().any(|&p| floor.height(&far, p) < least);
        convex_area(&shared) > LEAST_AREA && !is_below(-LEVEL) && is_below(most - GAIN)
    };
    s.triangles().filter(is_end).collect()
}

#[test]
fn a_run_of_triangles_finds_all_that_each_of_them_finds_across_from_it() {
    let s = ringed_plate();
    let looks = Looks {
        solid: &s,
        sides: &Sides::of(&s),
        search: &Search::new(Taper::STANDARD, Through::Material),
    };
    let (mut stack, mut across) = (Vec::new(), Vec::new());
    let (mut together, mut alone, mut spans) = (0, 0, 0);
    for from in (0..s.triangle_count()).step_by(RUN) {
        let run = (from..s.triangle_count().min(from + RUN)).map(Triangle::new);
        for most in [1.2, 20.0] {
            if !looks.collect_across(run.clone(), most, &mut stack, &mut across) {
                alone += 1;
                continue;
            }
            together += 1;
            for t in run.clone() {
                let ends = ends_of_ways(&looks, t, most);
                assert!(ends.iter().all(|u| across.contains(u)), "{t:?} {ends:?}");
                spans += ends.len();
            }
        }
    }
    let counts = (together, alone, spans);
    assert!(together > 20 && alone > 0 && spans > 50, "{counts:?}");
}
